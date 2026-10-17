//! Minimal XML tree for the authored level files: elements and attributes only (the files carry no text content).
//! Handles the prolog, comments, CDATA-free bodies, `&amp; &lt; &gt; &quot; &apos; &#N;`, single or double quotes.
use crate::read::{err, Result};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Node {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Node>,
}

impl Node {
    pub fn attr(&self, k: &str) -> Option<&str> {
        self.attrs.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
    }

    pub fn f32(&self, k: &str) -> Option<f32> {
        self.attr(k)?.trim().parse().ok()
    }

    pub fn bool(&self, k: &str) -> Option<bool> {
        match self.attr(k)? {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        }
    }

    /// `0xHEX` or decimal.
    pub fn u32(&self, k: &str) -> Option<u32> {
        let v = self.attr(k)?.trim();
        match v.strip_prefix("0x").or_else(|| v.strip_prefix("0X")) {
            Some(h) => u32::from_str_radix(h, 16).ok(),
            None => v.parse::<u32>().ok().or_else(|| v.parse::<i64>().ok().map(|x| x as u32)),
        }
    }

    pub fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|c| c.name == name)
    }

    pub fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> {
        self.children.iter().filter(move |c| c.name == name)
    }

    /// Depth-first walk including `self`.
    pub fn walk<'a>(&'a self, f: &mut dyn FnMut(&'a Node)) {
        f(self);
        for c in &self.children {
            c.walk(f);
        }
    }

    pub fn count(&self) -> usize {
        1 + self.children.iter().map(Node::count).sum::<usize>()
    }

    /// `<Row0 X Y Z/>` ... `<Row3 X Y Z/>` children of `self` (or of its child `holder`) as a 4x3 matrix, rows 0..3.
    pub fn matrix4x3(&self) -> Option<[[f32; 3]; 4]> {
        let mut m = [[0f32; 3]; 4];
        for (i, row) in m.iter_mut().enumerate() {
            let r = self.child(&format!("Row{i}"))?;
            *row = [r.f32("X")?, r.f32("Y")?, r.f32("Z")?];
        }
        Some(m)
    }
}

struct P<'a> {
    s: &'a [u8],
    i: usize,
}

fn is_name(c: u8) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.' | b':')
}

fn unescape(raw: &[u8]) -> String {
    let s = String::from_utf8_lossy(raw);
    if !s.contains('&') {
        return s.into_owned();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest: &str = &s;
    while let Some(p) = rest.find('&') {
        out.push_str(&rest[..p]);
        rest = &rest[p..];
        let Some(e) = rest.find(';') else { break };
        let ent = &rest[1..e];
        match ent {
            "amp" => out.push('&'),
            "lt" => out.push('<'),
            "gt" => out.push('>'),
            "quot" => out.push('"'),
            "apos" => out.push('\''),
            _ => {
                let n = ent.strip_prefix("#x").and_then(|h| u32::from_str_radix(h, 16).ok()).or_else(|| ent.strip_prefix('#').and_then(|d| d.parse().ok()));
                match n.and_then(char::from_u32) {
                    Some(c) => out.push(c),
                    None => out.push_str(&rest[..=e]),
                }
            }
        }
        rest = &rest[e + 1..];
    }
    out.push_str(rest);
    out
}

impl P<'_> {
    fn ws(&mut self) {
        while self.s.get(self.i).is_some_and(|c| c.is_ascii_whitespace()) {
            self.i += 1;
        }
    }

    fn starts(&self, t: &[u8]) -> bool {
        self.s[self.i.min(self.s.len())..].starts_with(t)
    }

    fn skip_to(&mut self, t: &[u8]) -> Result<()> {
        match self.s[self.i..].windows(t.len()).position(|w| w == t) {
            Some(p) => {
                self.i += p + t.len();
                Ok(())
            }
            None => err("unterminated markup", self.i),
        }
    }

    /// Skip text, comments, processing instructions and doctype up to the next `<name` or `</`.
    fn skip_to_tag(&mut self) -> Result<()> {
        loop {
            while self.s.get(self.i).is_some_and(|&c| c != b'<') {
                self.i += 1;
            }
            if self.starts(b"<!--") {
                self.skip_to(b"-->")?;
            } else if self.starts(b"<?") {
                self.skip_to(b"?>")?;
            } else if self.starts(b"<!") {
                self.skip_to(b">")?;
            } else {
                return Ok(());
            }
        }
    }

    fn name(&mut self) -> Result<String> {
        let st = self.i;
        while self.s.get(self.i).is_some_and(|&c| is_name(c)) {
            self.i += 1;
        }
        if st == self.i {
            return err("expected a name", st);
        }
        Ok(String::from_utf8_lossy(&self.s[st..self.i]).into_owned())
    }

    fn element(&mut self, depth: usize) -> Result<Node> {
        if depth > 64 {
            return err("xml nesting too deep", self.i);
        }
        self.i += 1; // '<'
        let mut n = Node { name: self.name()?, ..Node::default() };
        loop {
            self.ws();
            match self.s.get(self.i) {
                Some(b'/') => {
                    if self.s.get(self.i + 1) != Some(&b'>') {
                        return err("expected '/>'", self.i);
                    }
                    self.i += 2;
                    return Ok(n);
                }
                Some(b'>') => {
                    self.i += 1;
                    break;
                }
                Some(_) => {
                    let k = self.name()?;
                    self.ws();
                    if self.s.get(self.i) != Some(&b'=') {
                        return err("expected '='", self.i);
                    }
                    self.i += 1;
                    self.ws();
                    let Some(&q) = self.s.get(self.i).filter(|&&q| q == b'"' || q == b'\'') else { return err("expected a quote", self.i) };
                    self.i += 1;
                    let st = self.i;
                    while self.s.get(self.i).is_some_and(|&c| c != q) {
                        self.i += 1;
                    }
                    if self.i >= self.s.len() {
                        return err("unterminated attribute", st);
                    }
                    n.attrs.push((k, unescape(&self.s[st..self.i])));
                    self.i += 1;
                }
                None => return err("unterminated tag", self.i),
            }
        }
        loop {
            self.skip_to_tag()?;
            if self.i >= self.s.len() {
                return err("unclosed element", self.i);
            }
            if self.starts(b"</") {
                self.i += 2;
                let close = self.name()?;
                self.ws();
                if close != n.name || self.s.get(self.i) != Some(&b'>') {
                    return err("mismatched closing tag", self.i);
                }
                self.i += 1;
                return Ok(n);
            }
            n.children.push(self.element(depth + 1)?);
        }
    }
}

/// Parse one document (single root element).
pub fn parse(src: &[u8]) -> Result<Node> {
    let src = src.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(src);
    let mut p = P { s: src, i: 0 };
    p.skip_to_tag()?;
    if p.i >= p.s.len() {
        return err("no root element", 0);
    }
    p.element(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tree_attrs_and_entities() {
        let x = br#"<?xml version="1.0"?><!-- c --><Root a="1" b='x&amp;y&#65;'><A X="1.5"/><B><C/></B></Root>"#;
        let r = parse(x).unwrap();
        assert_eq!((r.name.as_str(), r.attr("a"), r.attr("b")), ("Root", Some("1"), Some("x&yA")));
        assert_eq!(r.child("A").unwrap().f32("X"), Some(1.5));
        assert_eq!(r.count(), 4);
    }

    #[test]
    fn rejects_bad_input_without_panicking() {
        for bad in ["<a>", "<a></b>", "<a b=1/>", "<a b=\"1/>", "", "text", "<a><!-- x </a>", "<a/ >"] {
            assert!(parse(bad.as_bytes()).is_err(), "{bad}");
        }
        let deep = "<a>".repeat(200);
        assert!(parse(deep.as_bytes()).is_err());
    }

    #[test]
    fn hex_and_matrix() {
        let r = parse(br#"<T id="0xFF"><Row0 X="1" Y="2" Z="3"/><Row1 X="1" Y="2" Z="3"/><Row2 X="1" Y="2" Z="3"/><Row3 X="4" Y="5" Z="6"/></T>"#).unwrap();
        assert_eq!(r.u32("id"), Some(255));
        assert_eq!(r.matrix4x3().unwrap()[3], [4.0, 5.0, 6.0]);
    }
}
