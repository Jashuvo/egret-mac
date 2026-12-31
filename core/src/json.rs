//! Reads and writes JSON: what Docker and Apple's tools answer with, and Egret's own notes.
use std::fmt::Write;

#[derive(Clone, Debug, PartialEq)]
pub enum J {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    List(Vec<J>),
    Map(Vec<(String, J)>),
}

impl J {
    pub fn get(&self, k: &str) -> &J {
        match self {
            J::Map(m) => m.iter().find(|x| x.0 == k).map_or(&J::Null, |x| &x.1),
            _ => &J::Null,
        }
    }
    pub fn str(&self) -> &str {
        if let J::Str(s) = self { s } else { "" }
    }
    pub fn num(&self) -> f64 {
        match self {
            J::Num(n) => *n,
            J::Str(s) => s.parse().unwrap_or(0.0),
            _ => 0.0,
        }
    }
    pub fn big(&self) -> u64 {
        self.num().max(0.0) as u64
    }
    pub fn yes(&self) -> bool {
        matches!(self, J::Bool(true))
    }
    pub fn list(&self) -> &[J] {
        if let J::List(l) = self { l } else { &[] }
    }
    pub fn map(&self) -> &[(String, J)] {
        if let J::Map(m) = self { m } else { &[] }
    }
    pub fn write(&self) -> String {
        let mut o = String::new();
        self.put(&mut o);
        o
    }
    fn put(&self, o: &mut String) {
        match self {
            J::Null => o.push_str("null"),
            J::Bool(b) => o.push_str(if *b { "true" } else { "false" }),
            J::Num(n) if n.fract() == 0.0 && n.abs() < 9e15 => {
                let _ = write!(o, "{}", *n as i64);
            }
            J::Num(n) => {
                let _ = write!(o, "{n}");
            }
            J::Str(s) => quote(s, o),
            J::List(l) => {
                o.push('[');
                for (i, x) in l.iter().enumerate() {
                    if i > 0 {
                        o.push(',');
                    }
                    x.put(o);
                }
                o.push(']');
            }
            J::Map(m) => {
                o.push('{');
                for (i, (k, x)) in m.iter().enumerate() {
                    if i > 0 {
                        o.push(',');
                    }
                    quote(k, o);
                    o.push(':');
                    x.put(o);
                }
                o.push('}');
            }
        }
    }
}

pub fn s(t: &str) -> J {
    J::Str(t.into())
}
pub fn n(v: u64) -> J {
    J::Num(v as f64)
}

fn quote(s: &str, o: &mut String) {
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            c if (c as u32) < 32 => {
                let _ = write!(o, "\\u{:04x}", c as u32);
            }
            c => o.push(c),
        }
    }
    o.push('"');
}

pub fn read(t: &str) -> Option<J> {
    let b = t.as_bytes();
    let mut i = 0;
    let v = value(t, b, &mut i, 0)?;
    space(b, &mut i);
    (i == b.len()).then_some(v)
}

fn space(b: &[u8], i: &mut usize) {
    while b.get(*i).is_some_and(|c| c.is_ascii_whitespace()) {
        *i += 1;
    }
}

fn value(t: &str, b: &[u8], i: &mut usize, deep: u32) -> Option<J> {
    if deep > 100 {
        return None;
    }
    space(b, i);
    match *b.get(*i)? {
        b'{' => {
            *i += 1;
            let mut m = vec![];
            loop {
                space(b, i);
                match *b.get(*i)? {
                    b'}' => {
                        *i += 1;
                        return Some(J::Map(m));
                    }
                    b',' if !m.is_empty() => *i += 1,
                    b'"' => {
                        let k = string(t, b, i)?;
                        space(b, i);
                        (*b.get(*i)? == b':').then_some(())?;
                        *i += 1;
                        m.push((k, value(t, b, i, deep + 1)?));
                    }
                    _ => return None,
                }
            }
        }
        b'[' => {
            *i += 1;
            let mut l = vec![];
            loop {
                space(b, i);
                match *b.get(*i)? {
                    b']' => {
                        *i += 1;
                        return Some(J::List(l));
                    }
                    b',' if !l.is_empty() => *i += 1,
                    _ => l.push(value(t, b, i, deep + 1)?),
                }
            }
        }
        b'"' => string(t, b, i).map(J::Str),
        _ => {
            let from = *i;
            while b.get(*i).is_some_and(|c| c.is_ascii_alphanumeric() || b"+-.".contains(c)) {
                *i += 1;
            }
            match &t[from..*i] {
                "true" => Some(J::Bool(true)),
                "false" => Some(J::Bool(false)),
                "null" => Some(J::Null),
                n => n.parse().ok().map(J::Num),
            }
        }
    }
}

fn string(t: &str, b: &[u8], i: &mut usize) -> Option<String> {
    *i += 1;
    let mut o = String::new();
    loop {
        let from = *i;
        while !matches!(*b.get(*i)?, b'"' | b'\\') {
            *i += 1;
        }
        o.push_str(&t[from..*i]);
        if b[*i] == b'"' {
            *i += 1;
            return Some(o);
        }
        *i += 1;
        match *b.get(*i)? {
            b'n' => o.push('\n'),
            b't' => o.push('\t'),
            b'r' => o.push('\r'),
            b'b' => o.push('\u{8}'),
            b'f' => o.push('\u{c}'),
            b'u' => {
                let hex = |at: usize| u32::from_str_radix(t.get(at..at + 4)?, 16).ok();
                let mut c = hex(*i + 1)?;
                *i += 4;
                if (0xD800..0xDC00).contains(&c) && b.get(*i + 1) == Some(&b'\\') && b.get(*i + 2) == Some(&b'u') {
                    let low = hex(*i + 3)?;
                    c = 0x10000 + ((c - 0xD800) << 10) + low.wrapping_sub(0xDC00) % 0x400;
                    *i += 6;
                }
                o.push(char::from_u32(c).unwrap_or('\u{FFFD}'));
            }
            c => o.push(c as char),
        }
        *i += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn there_and_back() {
        let t = r#"{"a":[1,2.5,-3],"b":"x\"y\\z\nআ","c":true,"d":null,"e":{}}"#;
        let j = read(t).unwrap();
        assert_eq!(read(&j.write()).unwrap(), j);
        assert_eq!(j.get("b").str(), "x\"y\\z\nআ");
        assert_eq!(j.get("a").list()[1].num(), 2.5);
        assert_eq!(read(r#""\ud83d\ude00""#).unwrap().str(), "😀");
    }
    #[test]
    fn broken_is_refused() {
        for t in ["{", "[1,", "\"abc", "{\"a\" 1}", "", "[1] x", "\"\\u12\"", &"[".repeat(5000)] {
            assert!(read(t).is_none(), "{}", &t[..t.len().min(10)]);
        }
    }
}
