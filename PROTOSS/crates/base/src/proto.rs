//! The one protocol, spoken on every link: JSON, one message per line.
//!
//! | Message | Looks like |
//! |---|---|
//! | Request | `{"id":7,"cmd":"tone.freq","args":{"hz":440}}` (`"timeout_ms"` optional) |
//! | Answer | `{"id":7,"ok":true,"result":...}` or `{"id":7,"ok":false,"error":{"code":"...","message":"..."}}` |
//! | Event | `{"sub":"tone.level","seq":12,"data":...}` after `core.sub` |

use crate::{obj, Value};
use std::fmt;

/// No line is longer than this. A file goes over in portions.
pub const LONGEST_LINE: usize = 4 << 20;
/// Bytes of a file in one message.
pub const PORTION: usize = 512 << 10;
/// How long a request may take if it does not say.
pub const TIMEOUT_MS: u64 = 10_000;
/// The port of the workbench.
pub const PORT: u16 = 7477;

/// What went wrong, for a program (`code`) and for a person (`message`).
#[derive(Clone, Debug, PartialEq)]
pub struct Fault {
    /// One of a fixed set of words; see docs/WORKBENCH.md.
    pub code: String,
    /// In plain words.
    pub message: String,
    /// More, if there is more.
    pub details: Value,
}

impl Fault {
    /// A fault.
    pub fn new(code: &str, message: impl fmt::Display) -> Fault {
        Fault { code: code.into(), message: message.to_string(), details: Value::Null }
    }
    /// With details.
    pub fn with(mut self, details: Value) -> Fault {
        self.details = details;
        self
    }
    /// Wrong arguments.
    pub fn args(message: impl fmt::Display) -> Fault {
        Fault::new("InvalidArgs", message)
    }
    /// As it stands in an answer.
    pub fn value(&self) -> Value {
        let v = obj! { "code" => &self.code, "message" => &self.message };
        if self.details.is_null() { v } else { v.with("details", &self.details) }
    }
    /// From an answer.
    pub fn read(v: &Value) -> Fault {
        Fault { code: v.at("code").str().unwrap_or("Unknown").into(), message: v.at("message").text().into(), details: v.at("details").clone() }
    }
}
impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}
impl std::error::Error for Fault {}
impl From<std::io::Error> for Fault {
    fn from(e: std::io::Error) -> Fault {
        Fault::new("Io", e)
    }
}

/// A request.
pub fn request(id: i64, cmd: &str, args: &Value) -> Value {
    obj! { "id" => id, "cmd" => cmd, "args" => args }
}

/// An answer.
pub fn answer(id: &Value, r: &Result<Value, Fault>) -> Value {
    match r {
        Ok(v) => obj! { "id" => id, "ok" => true, "result" => v },
        Err(f) => obj! { "id" => id, "ok" => false, "error" => f.value() },
    }
}

/// What an answer says.
pub fn result(v: &Value) -> Result<Value, Fault> {
    if v.at("ok").bool() == Some(true) { Ok(v.at("result").clone()) } else { Err(Fault::read(v.at("error"))) }
}

/// Cuts what arrives into lines.
#[derive(Clone, Debug, Default)]
pub struct Lines {
    buf: Vec<u8>,
    seen: usize,
}

impl Lines {
    /// Bytes that arrived. False: a line is too long, and the link is of no more use.
    pub fn add(&mut self, b: &[u8]) -> bool {
        self.buf.extend_from_slice(b);
        self.buf.len() <= LONGEST_LINE || self.buf[self.seen..].contains(&b'\n')
    }
    /// The next whole line.
    pub fn next_line(&mut self) -> Option<String> {
        let i = match self.buf[self.seen..].iter().position(|b| *b == b'\n') {
            Some(i) => self.seen + i,
            None => {
                self.seen = self.buf.len();
                return None;
            }
        };
        let line = String::from_utf8_lossy(&self.buf[..i]).trim_end_matches('\r').to_string();
        self.buf.drain(..=i);
        self.seen = 0;
        Some(line)
    }
    /// What has arrived of the next line.
    pub fn rest(&self) -> &[u8] {
        &self.buf
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lines_come_out_whole() {
        let mut l = Lines::default();
        l.add(b"ab");
        assert_eq!(l.next_line(), None);
        l.add(b"c\r\nd\n\ne");
        assert_eq!([l.next_line(), l.next_line(), l.next_line(), l.next_line()], [Some("abc".into()), Some("d".into()), Some("".into()), None]);
        assert_eq!(l.rest(), b"e");
        assert!(!Lines::default().add(&vec![b'x'; LONGEST_LINE + 1]));
    }
    #[test]
    fn answers_there_and_back() {
        let f = Fault::args("no").with(obj! { "a" => 1 });
        assert_eq!(result(&answer(&Value::Int(1), &Err(f.clone()))), Err(f));
        assert_eq!(result(&answer(&Value::Int(1), &Ok(Value::Null))), Ok(Value::Null));
    }
}
