//! JSON: reading, writing, and reaching into it. Whole numbers stay whole (`i64`), so sample counts and nanoseconds
//! survive the trip. Anything malformed is an error, never a panic.

use std::fmt;

/// How deep brackets may nest.
const DEEPEST: usize = 64;

/// A JSON value. Objects keep their order.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Value {
    /// `null`
    #[default]
    Null,
    /// `true`, `false`
    Bool(bool),
    /// A whole number.
    Int(i64),
    /// Any other number.
    Num(f64),
    /// Text.
    Str(String),
    /// A list.
    Arr(Vec<Value>),
    /// Names and values.
    Obj(Vec<(String, Value)>),
}

/// An object from names and anything that turns into a [`Value`]: `obj! { "hz" => 440, "on" => true }`.
#[macro_export]
macro_rules! obj {
    ($($k:expr => $v:expr),* $(,)?) => { $crate::json::Value::Obj(vec![$(($k.to_string(), $crate::json::Value::from($v))),*]) };
}

macro_rules! from {
    ($($t:ty => |$x:ident| $e:expr),* $(,)?) => { $(impl From<$t> for Value { fn from($x: $t) -> Value { $e } })* };
}
from! {
    bool => |x| Value::Bool(x), i64 => |x| Value::Int(x), i32 => |x| Value::Int(x as i64), u32 => |x| Value::Int(x as i64),
    u16 => |x| Value::Int(x as i64), u8 => |x| Value::Int(x as i64), usize => |x| Value::Int(x as i64),
    u64 => |x| i64::try_from(x).map_or(Value::Num(x as f64), Value::Int),
    f64 => |x| Value::Num(x), f32 => |x| Value::Num(x as f64), &str => |x| Value::Str(x.into()), String => |x| Value::Str(x), &String => |x| Value::Str(x.clone()),
    &Value => |x| x.clone(),
}
impl<T: Into<Value>> From<Vec<T>> for Value {
    fn from(v: Vec<T>) -> Value {
        Value::Arr(v.into_iter().map(Into::into).collect())
    }
}
impl<T: Into<Value>> From<Option<T>> for Value {
    fn from(v: Option<T>) -> Value {
        v.map_or(Value::Null, Into::into)
    }
}

const NOTHING: Value = Value::Null;

impl Value {
    /// An empty object.
    pub fn new() -> Value {
        Value::Obj(Vec::new())
    }
    /// A member of an object, or `None`.
    pub fn find(&self, k: &str) -> Option<&Value> {
        self.members().iter().find(|(n, _)| n == k).map(|(_, v)| v)
    }
    /// A member of an object; `Null` if there is none.
    pub fn at(&self, k: &str) -> &Value {
        self.find(k).unwrap_or(&NOTHING)
    }
    /// Along a path: `modules.0.name`. A member whose name has dots in it is found too.
    pub fn path(&self, p: &str) -> Option<&Value> {
        if p.is_empty() {
            return Some(self);
        }
        if let Some(v) = self.find(p) {
            return Some(v);
        }
        p.match_indices('.').map(|(i, _)| i).chain([p.len()]).find_map(|i| {
            let step = match self {
                Value::Arr(a) => a.get(p[..i].parse::<usize>().ok()?)?,
                _ => self.find(&p[..i])?,
            };
            step.path(p.get(i + 1..).unwrap_or(""))
        })
    }
    /// Set or replace a member. Something that is no object becomes one.
    pub fn set(&mut self, k: &str, v: impl Into<Value>) {
        if !matches!(self, Value::Obj(_)) {
            *self = Value::new();
        }
        let Value::Obj(m) = self else { return };
        match m.iter_mut().find(|(n, _)| n == k) {
            Some((_, old)) => *old = v.into(),
            None => m.push((k.into(), v.into())),
        }
    }
    /// The same with a member set.
    pub fn with(mut self, k: &str, v: impl Into<Value>) -> Value {
        self.set(k, v);
        self
    }
    /// Text.
    pub fn str(&self) -> Option<&str> {
        if let Value::Str(s) = self { Some(s) } else { None }
    }
    /// Text, or "".
    pub fn text(&self) -> &str {
        self.str().unwrap_or("")
    }
    /// A whole number.
    pub fn int(&self) -> Option<i64> {
        match *self {
            Value::Int(i) => Some(i),
            Value::Num(n) if n.fract() == 0.0 && n.abs() < 9e15 => Some(n as i64),
            _ => None,
        }
    }
    /// Any number.
    pub fn num(&self) -> Option<f64> {
        match *self {
            Value::Int(i) => Some(i as f64),
            Value::Num(n) => Some(n),
            _ => None,
        }
    }
    /// Yes or no.
    pub fn bool(&self) -> Option<bool> {
        if let Value::Bool(b) = self { Some(*b) } else { None }
    }
    /// The elements of a list; none if it is no list.
    pub fn list(&self) -> &[Value] {
        if let Value::Arr(a) = self { a } else { &[] }
    }
    /// The members of an object; none if it is no object.
    pub fn members(&self) -> &[(String, Value)] {
        if let Value::Obj(m) = self { m } else { &[] }
    }
    /// Whether it is `null`.
    pub fn is_null(&self) -> bool {
        *self == Value::Null
    }
    /// Laid out for a person.
    pub fn pretty(&self) -> String {
        let mut s = String::new();
        self.lay(&mut s, 0);
        s
    }

    fn lay(&self, s: &mut String, deep: usize) {
        let flat = self.to_string();
        let (open, close, n) = match self {
            Value::Arr(a) => ('[', ']', a.len()),
            Value::Obj(m) => ('{', '}', m.len()),
            _ => (' ', ' ', 0),
        };
        if n == 0 || flat.len() + 2 * deep <= 100 {
            return s.push_str(&flat);
        }
        let pad = "  ".repeat(deep + 1);
        s.push(open);
        for i in 0..n {
            s.push_str(if i == 0 { "\n" } else { ",\n" });
            s.push_str(&pad);
            match self {
                Value::Arr(a) => a[i].lay(s, deep + 1),
                Value::Obj(m) => {
                    quote(s, &m[i].0);
                    s.push_str(": ");
                    m[i].1.lay(s, deep + 1);
                }
                _ => {}
            }
        }
        s.push('\n');
        s.push_str(&"  ".repeat(deep));
        s.push(close);
    }
}

fn quote(s: &mut String, t: &str) {
    s.push('"');
    for c in t.chars() {
        match c {
            '"' => s.push_str("\\\""),
            '\\' => s.push_str("\\\\"),
            '\n' => s.push_str("\\n"),
            '\r' => s.push_str("\\r"),
            '\t' => s.push_str("\\t"),
            c if (c as u32) < 0x20 => s.push_str(&format!("\\u{:04x}", c as u32)),
            c => s.push(c),
        }
    }
    s.push('"');
}

fn put(v: &Value, s: &mut String) {
    match v {
        Value::Null => s.push_str("null"),
        Value::Bool(b) => s.push_str(if *b { "true" } else { "false" }),
        Value::Int(i) => s.push_str(&i.to_string()),
        // JSON has no word for infinity or for "not a number"
        Value::Num(n) if !n.is_finite() => s.push_str("null"),
        Value::Num(n) => {
            let t = n.to_string();
            s.push_str(&t);
            if !t.contains(['.', 'e']) {
                s.push_str(".0");
            }
        }
        Value::Str(t) => quote(s, t),
        Value::Arr(a) => {
            s.push('[');
            for (i, v) in a.iter().enumerate() {
                if i > 0 {
                    s.push(',');
                }
                put(v, s);
            }
            s.push(']');
        }
        Value::Obj(m) => {
            s.push('{');
            for (i, (k, v)) in m.iter().enumerate() {
                if i > 0 {
                    s.push(',');
                }
                quote(s, k);
                s.push(':');
                put(v, s);
            }
            s.push('}');
        }
    }
}

/// On one line, as the protocol needs it.
impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let mut s = String::new();
        put(self, &mut s);
        f.write_str(&s)
    }
}

/// What is wrong with a text that is no JSON, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bad {
    /// What.
    pub what: &'static str,
    /// Byte position.
    pub at: usize,
}
impl fmt::Display for Bad {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "not JSON: {} at byte {}", self.what, self.at)
    }
}
impl std::error::Error for Bad {}

/// Read a JSON text.
pub fn parse(text: &str) -> Result<Value, Bad> {
    let mut p = Reader { t: text, b: text.as_bytes(), i: 0 };
    let v = p.value(0)?;
    p.space();
    if p.i < p.b.len() { Err(p.bad("something after the end")) } else { Ok(v) }
}

struct Reader<'a> {
    t: &'a str,
    b: &'a [u8],
    i: usize,
}

impl Reader<'_> {
    fn bad(&self, what: &'static str) -> Bad {
        Bad { what, at: self.i }
    }
    fn space(&mut self) {
        while matches!(self.b.get(self.i), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.i += 1;
        }
    }
    fn eat(&mut self, c: u8) -> bool {
        self.space();
        let is = self.b.get(self.i) == Some(&c);
        self.i += is as usize;
        is
    }
    fn word(&mut self, w: &str, v: Value) -> Result<Value, Bad> {
        if self.b[self.i..].starts_with(w.as_bytes()) {
            self.i += w.len();
            Ok(v)
        } else {
            Err(self.bad("unknown word"))
        }
    }
    fn value(&mut self, deep: usize) -> Result<Value, Bad> {
        if deep > DEEPEST {
            return Err(self.bad("nested too deep"));
        }
        self.space();
        match self.b.get(self.i) {
            None => Err(self.bad("ends too soon")),
            Some(b'n') => self.word("null", Value::Null),
            Some(b't') => self.word("true", Value::Bool(true)),
            Some(b'f') => self.word("false", Value::Bool(false)),
            Some(b'"') => self.string().map(Value::Str),
            Some(b'[') => {
                self.i += 1;
                let mut a = Vec::new();
                if self.eat(b']') {
                    return Ok(Value::Arr(a));
                }
                loop {
                    a.push(self.value(deep + 1)?);
                    if self.eat(b']') {
                        return Ok(Value::Arr(a));
                    }
                    if !self.eat(b',') {
                        return Err(self.bad("expected , or ]"));
                    }
                }
            }
            Some(b'{') => {
                self.i += 1;
                let mut m = Vec::new();
                if self.eat(b'}') {
                    return Ok(Value::Obj(m));
                }
                loop {
                    self.space();
                    if self.b.get(self.i) != Some(&b'"') {
                        return Err(self.bad("expected a name"));
                    }
                    let k = self.string()?;
                    if !self.eat(b':') {
                        return Err(self.bad("expected :"));
                    }
                    m.push((k, self.value(deep + 1)?));
                    if self.eat(b'}') {
                        return Ok(Value::Obj(m));
                    }
                    if !self.eat(b',') {
                        return Err(self.bad("expected , or }"));
                    }
                }
            }
            Some(b'-' | b'0'..=b'9') => self.number(),
            Some(_) => Err(self.bad("unexpected character")),
        }
    }
    fn number(&mut self) -> Result<Value, Bad> {
        let from = self.i;
        while matches!(self.b.get(self.i), Some(b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')) {
            self.i += 1;
        }
        let t = &self.t[from..self.i];
        let digits = t.trim_start_matches('-');
        let odd = digits.is_empty() || !digits.as_bytes()[0].is_ascii_digit() || t.ends_with('.') || (digits.len() > 1 && digits.starts_with('0') && digits.as_bytes()[1].is_ascii_digit());
        if odd {
            return Err(self.bad("not a number"));
        }
        if let Ok(i) = t.parse::<i64>() {
            return Ok(Value::Int(i));
        }
        t.parse::<f64>().ok().filter(|n| n.is_finite()).map(Value::Num).ok_or(self.bad("not a number"))
    }
    fn hex4(&mut self) -> Result<u32, Bad> {
        let h = self.b.get(self.i..self.i + 4).filter(|h| h.iter().all(u8::is_ascii_hexdigit)).ok_or(self.bad("bad \\u"))?;
        let v = h.iter().fold(0, |v, c| v * 16 + (*c as char).to_digit(16).unwrap_or(0));
        self.i += 4;
        Ok(v)
    }
    fn string(&mut self) -> Result<String, Bad> {
        self.i += 1;
        let mut s = String::new();
        loop {
            let from = self.i;
            while self.b.get(self.i).is_some_and(|c| *c != b'"' && *c != b'\\' && *c >= 0x20) {
                self.i += 1;
            }
            // cut only at ASCII characters, so this is always on a boundary
            s.push_str(&self.t[from..self.i]);
            match self.b.get(self.i) {
                Some(b'"') => {
                    self.i += 1;
                    return Ok(s);
                }
                Some(b'\\') => {
                    let c = *self.b.get(self.i + 1).ok_or(self.bad("ends too soon"))?;
                    self.i += 2;
                    s.push(match c {
                        b'"' | b'\\' | b'/' => c as char,
                        b'n' => '\n',
                        b't' => '\t',
                        b'r' => '\r',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'u' => {
                            let mut u = self.hex4()?;
                            if (0xD800..0xDC00).contains(&u) {
                                if self.b.get(self.i..self.i + 2) != Some(b"\\u") {
                                    return Err(self.bad("half a character"));
                                }
                                self.i += 2;
                                let low = self.hex4()?;
                                if !(0xDC00..0xE000).contains(&low) {
                                    return Err(self.bad("half a character"));
                                }
                                u = 0x10000 + ((u - 0xD800) << 10) + (low - 0xDC00);
                            }
                            char::from_u32(u).ok_or(self.bad("half a character"))?
                        }
                        _ => return Err(self.bad("unknown escape")),
                    });
                }
                Some(_) => return Err(self.bad("control character in text")),
                None => return Err(self.bad("ends too soon")),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_and_back() {
        let t = r#"{"a":[1,-2,3.5,1e3,9007199254740993],"b":"q\"\\\n\u00e9\ud83d\ude00","c":{"d":null,"e":true},"f":[],"g":{}}"#;
        let v = parse(t).unwrap();
        assert_eq!(parse(&v.to_string()).unwrap(), v);
        assert_eq!(parse(&v.pretty()).unwrap(), v);
        assert_eq!(v.path("a.4").and_then(Value::int), Some(9007199254740993));
        assert_eq!(v.path("a.3").and_then(Value::num), Some(1000.0));
        assert_eq!(v.path("b").unwrap().text(), "q\"\\\né😀");
        assert_eq!(v.path("c.e"), Some(&Value::Bool(true)));
        assert_eq!(v.path("c.x"), None);
    }

    #[test]
    fn a_float_stays_a_float() {
        assert_eq!(Value::Num(2.0).to_string(), "2.0");
        assert_eq!(parse("2.0").unwrap(), Value::Num(2.0));
        assert_eq!(Value::Num(f64::NAN).to_string(), "null");
    }

    #[test]
    fn names_with_dots_are_found() {
        let v = obj! { "tone.freq" => obj! { "hz" => 5 } };
        assert_eq!(v.path("tone.freq.hz").and_then(Value::int), Some(5));
    }

    #[test]
    fn nonsense_is_refused() {
        for t in ["", "{", "[1,]", "{\"a\"}", "01", "1.", "-", "nul", "\"\\x\"", "\"\\ud800\"", "\"a", "[1] 2", "{a:1}", "\"\u{1}\"", "+1", ".5"] {
            assert!(parse(t).is_err(), "{t}");
        }
        assert!(parse(&"[".repeat(100_000)).is_err());
    }

    /// Cut, flip and repeat bytes of real messages: every outcome is fine except a panic.
    #[test]
    fn no_text_makes_it_panic() {
        let seed = r#"{"id":7,"cmd":"tone.freq","args":{"hz":440.5e0,"s":"\u00e9\ud83d\ude00é","l":[true,null,-1]}}"#;
        let mut r = 0x2545_F491_4F6C_DD1Du64;
        for _ in 0..200_000 {
            let mut b = seed.as_bytes().to_vec();
            for _ in 0..1 + r % 4 {
                r ^= r << 13;
                r ^= r >> 7;
                r ^= r << 17;
                let i = (r >> 8) as usize % b.len();
                match r % 3 {
                    0 => b[i] = (r >> 40) as u8,
                    1 => b.truncate(i.max(1)),
                    _ => b.insert(i, b"\"\\{}[],:u0"[(r >> 40) as usize % 10]),
                }
            }
            let _ = parse(&String::from_utf8_lossy(&b));
        }
    }
}
