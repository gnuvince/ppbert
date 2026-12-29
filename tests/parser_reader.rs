use std::io::{self, Read};

use ppbert::parser::BertParser;
use ppbert::prelude::*;

// Exercise partial reads and interruptions in the middle of a field.
struct Fragments<'a>(&'a [u8], bool);

impl Read for Fragments<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.1 = !self.1;
        if self.1 {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let n = buf.len().min(1);
        self.0.read(&mut buf[..n])
    }
}

struct Fault;

impl Read for Fault {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        Err(io::ErrorKind::Other.into())
    }
}

#[test]
fn returns_each_term_before_reading_more_input() {
    let data = &b"\x83\x61\x2a"[..];
    let mut p = BertParser::from_reader(data.chain(Fault));
    assert_eq!(p.bert1_next().unwrap().unwrap(), BertTerm::Int(42));
    assert!(matches!(p.bert1_next(), Some(Err(BertError::IoError(_)))));
}

#[test]
fn reads_across_buffer_boundaries() {
    let data = b"\x83\x68\x02\x62\x00\x00\x01\x00\x6d\x00\x00\x00\x03abc\x83\x6a";
    let mut p = BertParser::from_reader(Fragments(data, false));
    assert_eq!(
        p.bert1_next().unwrap().unwrap(),
        BertTerm::Tuple(vec![BertTerm::Int(256), BertTerm::Binary(b"abc".to_vec())])
    );
    assert_eq!(p.bert1_next().unwrap().unwrap(), BertTerm::Nil);
    assert!(p.bert1_next().is_none());
}

#[test]
fn old_float_stops_at_end_of_padding() {
    let mut bytes = b"\x83\x63-23.5".to_vec();
    bytes.resize(2 + 31, 0);
    let mut p = BertParser::from_reader(bytes.as_slice().chain(Fault));
    assert_eq!(p.bert1_next().unwrap().unwrap(), BertTerm::Float(-23.5));
}

#[test]
fn reads_bert2_and_disk_log() {
    let mut p = BertParser::from_reader(Fragments(b"\xac\x02\x83\x61\x2a", false));
    assert_eq!(p.bert2_next().unwrap().unwrap(), BertTerm::Int(42));
    assert!(p.bert2_next().is_none());

    let mut log = Vec::new();
    for n in &[DISK_LOG_MAGIC, DISK_LOG_CLOSED, 3, DISK_LOG_TERM_MAGIC] {
        log.extend_from_slice(&n.to_be_bytes());
    }
    log.extend_from_slice(b"\x83\x61\x2a");
    let mut p = BertParser::from_reader(Fragments(&log, false));
    assert_eq!(p.disk_log_next().unwrap().unwrap(), BertTerm::Int(42));
    assert!(p.disk_log_next().is_none());
}

#[test]
fn distinguishes_truncation_from_io_errors() {
    let data = b"\x83\x6a\x83\x6d\xff\xff\xff\xffab";
    let mut p = BertParser::from_reader(Fragments(data, false));
    assert_eq!(p.bert1_next().unwrap().unwrap(), BertTerm::Nil);
    assert!(matches!(
        p.bert1_next(),
        Some(Err(BertError::NotEnoughData {
            offset: 8,
            needed: 0xffff_ffff,
            available: 2,
        }))
    ));

    let mut p = BertParser::from_reader(&b"\x83\x62\x00"[..]);
    assert!(matches!(
        p.bert1_next(),
        Some(Err(BertError::NotEnoughData {
            offset: 2,
            needed: 4,
            available: 1,
        }))
    ));
    let mut p = BertParser::from_reader((&b"\x83\x62\x00"[..]).chain(Fault));
    assert!(matches!(p.bert1_next(), Some(Err(BertError::IoError(_)))));
}

#[test]
fn vector_helpers_stay_in_sync() {
    let mut p = BertParser::new(vec![131, 97, 42]);
    assert_eq!(p.peek().unwrap(), 131);
    assert!(p.can_read(3));
    assert_eq!(p.eat_slice(1).unwrap(), &[131]);
    assert_eq!(p.bert_term().unwrap(), BertTerm::Int(42));
    assert!(p.eof());
}
