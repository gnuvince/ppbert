use std::io;

use crate::pp::utils::*;
use crate::pp::PrettyPrinter;
use crate::prelude::*;

pub struct JsonPrettyPrinter {
    transform_proplists: bool,
}

impl PrettyPrinter for JsonPrettyPrinter {
    fn write(&self, term: &BertTerm, mut w: Box<dyn io::Write>) -> Result<()> {
        self.write_term(term, &mut w)?;
        writeln!(w, "")?;
        return Ok(());
    }
}

impl JsonPrettyPrinter {
    pub fn new(transform_proplists: bool) -> Self {
        JsonPrettyPrinter {
            transform_proplists,
        }
    }

    fn write_term<W: io::Write>(&self, term: &BertTerm, w: &mut W) -> io::Result<()> {
        match *term {
            BertTerm::Nil => w.write_all(b"[]"),
            BertTerm::Int(n) => itoa::write(w, n).map(|_| ()),
            BertTerm::BigInt(ref b) => write!(w, "\"{}\"", b),
            BertTerm::Float(x) => {
                let mut buf = ryu::Buffer::new();
                w.write_all(buf.format(x).as_bytes())
            }
            BertTerm::Atom(ref s) => {
                if s == "true" {
                    write!(w, "true")
                } else if s == "false" {
                    write!(w, "false")
                } else {
                    Self::write_string(s.as_bytes(), true, w)
                }
            }
            BertTerm::List(ref terms) => {
                if self.transform_proplists && term.is_proplist() {
                    w.write_all(b"{")?;
                    let mut comma = "";
                    for term in terms {
                        w.write_all(comma.as_bytes())?;
                        comma = ",";
                        self.write_as_kv_pair(term, w)?;
                    }
                    w.write_all(b"}")
                } else {
                    self.write_list(terms, w)
                }
            }
            BertTerm::Tuple(ref terms) => self.write_list(terms, w),
            BertTerm::Binary(ref bytes) | BertTerm::String(ref bytes) => {
                Self::write_string(bytes, false, w)
            }
            BertTerm::Map(ref keys, ref values) => {
                w.write_all(b"{")?;
                let mut comma = "";
                for (key, value) in keys.iter().zip(values) {
                    w.write_all(comma.as_bytes())?;
                    comma = ",";
                    self.write_key(key, w)?;
                    w.write_all(b":")?;
                    self.write_term(value, w)?;
                }
                w.write_all(b"}")
            }
        }
    }

    fn write_key<W: io::Write>(&self, key: &BertTerm, w: &mut W) -> io::Result<()> {
        match key {
            BertTerm::Atom(s) => Self::write_string(s.as_bytes(), true, w),
            _ => self.write_term(key, w),
        }
    }

    fn write_string<W: io::Write>(bytes: &[u8], utf8: bool, w: &mut W) -> io::Result<()> {
        w.write_all(b"\"")?;
        let mut start = 0;
        for (i, &b) in bytes.iter().enumerate() {
            if must_be_escaped(b) {
                w.write_all(&bytes[start..i])?;
                start = i + 1;
                write!(w, "\\{}", b as char)?;
            } else if !is_printable(b) && (!utf8 || b.is_ascii()) {
                // UTF-8 atoms already contain encoded characters, while strings
                // and binaries represent individual bytes.
                w.write_all(&bytes[start..i])?;
                start = i + 1;
                write!(w, "\\u{:04x}", b)?;
            }
        }
        w.write_all(&bytes[start..])?;
        w.write_all(b"\"")
    }

    fn write_as_kv_pair<W: io::Write>(&self, term: &BertTerm, w: &mut W) -> io::Result<()> {
        match *term {
            BertTerm::Tuple(ref kv) => {
                assert_eq!(2, kv.len());
                self.write_key(&kv[0], w)?;
                w.write_all(b":")?;
                self.write_term(&kv[1], w)
            }
            _ => {
                panic!("{:?} is not a proplist item", term)
            }
        }
    }

    fn write_list<W: io::Write>(&self, terms: &[BertTerm], w: &mut W) -> io::Result<()> {
        w.write_all(b"[")?;
        let mut comma = "";
        for term in terms {
            w.write_all(comma.as_bytes())?;
            comma = ",";
            self.write_term(term, w)?;
        }
        w.write_all(b"]")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(term: BertTerm) -> String {
        let mut out = Vec::new();
        JsonPrettyPrinter::new(true)
            .write_term(&term, &mut out)
            .unwrap();
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn atom_escapes_json_and_preserves_unicode() {
        assert_eq!(
            render(BertTerm::Atom("foo\"bar\nbaz\\é".into())),
            r#""foo\"bar\u000abaz\\é""#
        );
    }

    #[test]
    fn byte_strings_keep_their_latin1_escapes() {
        assert_eq!(render(BertTerm::String(vec![0xe9])), r#""\u00e9""#);
        assert_eq!(render(BertTerm::Binary(vec![0xff])), r#""\u00ff""#);
    }

    #[test]
    fn boolean_atoms_are_strings_only_in_key_position() {
        use BertTerm::*;
        let props = List(vec![
            Tuple(vec![Atom("true".into()), Atom("false".into())]),
            Tuple(vec![Atom("false".into()), Atom("true".into())]),
        ]);
        assert_eq!(render(props), r#"{"true":false,"false":true}"#);
        let map = Map(vec![Atom("true".into())], vec![Atom("true".into())]);
        assert_eq!(render(map), r#"{"true":true}"#);
    }
}
