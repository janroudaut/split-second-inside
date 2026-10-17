//! `.params` tweak-variable files: lexer `0xabb5e0` and parser `0xabc460` of the exe (docs/23 section 5, docs/review/13).
//!
//! ```text
//!  !directory: /Root              -> slot 4, discarded
//!  /Group/Path:                   -> slot 5, leading '/' stripped (headers like Cameras/Data/1.-2.params: have none)
//!  <TAB>'name' = value (lo, hi);  -> slot 6 int, 8 float, 10 string, 11 bool, 7/9 lists
//!
//!  token ids   1 !   2 ,   3 :   4 ;   5 [   6 ]   7 (   8 )   9 =
//!             10 path (word with '-' or '/', may hold spaces)   11 word or quoted   13 int   14 float   15 too long
//!  lexer start   space \t \r \n \f \v skipped; '#' skips the line; '/' path; quote ' or " string; '-' or digit int;
//!                letter # . @ _ word; any other byte is skipped
//!  int/float     a word char other than a digit (an exponent 'e' included) turns it into a word; '-' or '/' into a path
//!  quoted        escapes \' and \\ only; any other \x keeps the backslash
//! ```
//! Parser quirks, all from the disassembly: a name token must be followed by `=` or both tokens are lost; the token
//! after a number (`;`, or the one after `)`) is consumed by the reader; a value that lexes as a path (`1.5e-05`, `-x`)
//! calls no slot; a malformed range calls no slot; mixed lists follow the type of the first element.
//! The registry key of a variable is `group + "/" + name`; names keep their `NNN; ` ordering prefix.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum TokId {
    Eof = 0,
    Bang = 1,
    Comma = 2,
    Colon = 3,
    Semicolon = 4,
    SquareOpen = 5,
    SquareClose = 6,
    RoundOpen = 7,
    RoundClose = 8,
    Equals = 9,
    Path = 10,
    Str = 11,
    Int = 13,
    Float = 14,
    TooLong = 15,
}

/// Token buffer sizes: the parser calls the lexer with 0x400, the directory line with 0x200; names are cut at 0x200.
const VALUE_LIMIT: usize = 0x400;
const NAME_LIMIT: usize = 0x200;

#[derive(Debug, Clone, PartialEq)]
struct Tok {
    id: TokId,
    text: String,
    quoted: bool,
}

struct Lexer<'a> {
    d: &'a [u8],
    p: usize,
}

fn is_word(c: u8) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, b'#' | b'.' | b'@' | b'_')
}

fn is_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\r' | b'\n' | 0x0b | 0x0c)
}

#[derive(Clone, Copy, PartialEq)]
enum St {
    Start,
    Int,
    Float,
    Word,
    Path,
    Quote(u8),
}

impl Lexer<'_> {
    fn tok(id: TokId, text: &[u8], quoted: bool) -> Tok {
        Tok { id, text: String::from_utf8_lossy(text).into_owned(), quoted }
    }

    /// An end of file inside a token drops the token and reports EOF, like the exe.
    fn next(&mut self, limit: usize) -> Tok {
        let mut st = St::Start;
        let mut buf: Vec<u8> = Vec::new();
        let mut room = limit as i64;
        macro_rules! push {
            ($c:expr) => {{
                buf.push($c);
                self.p += 1;
                room -= 1;
                if room < 0 {
                    return Self::tok(TokId::TooLong, b"", false);
                }
            }};
        }
        loop {
            let Some(&c) = self.d.get(self.p) else { return Self::tok(TokId::Eof, b"", false) };
            match st {
                St::Start => {
                    if is_space(c) {
                        self.p += 1;
                    } else if c == b'#' {
                        while self.d.get(self.p).is_some_and(|&x| x != b'\n') {
                            self.p += 1;
                        }
                        self.p += 1;
                    } else if let Some(i) = b"!,:;[]()=".iter().position(|&x| x == c) {
                        self.p += 1;
                        let id = [TokId::Bang, TokId::Comma, TokId::Colon, TokId::Semicolon, TokId::SquareOpen, TokId::SquareClose, TokId::RoundOpen, TokId::RoundClose, TokId::Equals][i];
                        return Self::tok(id, b"", false);
                    } else if c == b'/' {
                        push!(c);
                        st = St::Path;
                    } else if c == b'\'' || c == b'"' {
                        self.p += 1;
                        st = St::Quote(c);
                    } else if c == b'-' || c.is_ascii_digit() {
                        push!(c);
                        st = St::Int;
                    } else if is_word(c) {
                        push!(c);
                        st = St::Word;
                    } else {
                        self.p += 1;
                    }
                }
                St::Int | St::Float => {
                    let float = st == St::Float;
                    if c == b'.' && !float {
                        push!(c);
                        st = St::Float;
                    } else if c.is_ascii_digit() {
                        push!(c);
                    } else if is_word(c) {
                        push!(c);
                        st = St::Word;
                    } else if c == b'-' || c == b'/' {
                        push!(c);
                        st = St::Path;
                    } else {
                        return Self::tok(if float { TokId::Float } else { TokId::Int }, &buf, false);
                    }
                }
                St::Word => {
                    if is_word(c) || c == b'\\' {
                        push!(c);
                    } else if c == b'-' || c == b'/' {
                        push!(c);
                        st = St::Path;
                    } else {
                        return Self::tok(TokId::Str, &buf, false);
                    }
                }
                St::Path => {
                    if is_word(c) || matches!(c, b'-' | b'/' | b' ') {
                        push!(c);
                    } else {
                        return Self::tok(TokId::Path, &buf, false);
                    }
                }
                St::Quote(q) => {
                    if c == b'\\' {
                        self.p += 1;
                        let Some(&c2) = self.d.get(self.p) else { return Self::tok(TokId::Eof, b"", false) };
                        if c2 != b'\'' && c2 != b'\\' {
                            buf.push(b'\\');
                            room -= 1;
                            if room < 0 {
                                return Self::tok(TokId::TooLong, b"", false);
                            }
                        }
                        push!(c2);
                    } else if c == q {
                        self.p += 1;
                        return Self::tok(TokId::Str, &buf, true);
                    } else {
                        push!(c);
                    }
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// Loader slot 6.
    Int(i32),
    /// Slot 8.
    Float(f32),
    /// Slot 11; `'true'` between quotes counts too.
    Bool(bool),
    /// Slot 10: quoted strings and bare words (enumerations, exponent numbers such as `1e5`).
    Str { text: String, quoted: bool },
    /// Slot 7; the type of the first element decides.
    IntList(Vec<i32>),
    /// Slot 9; an empty list takes this form.
    FloatList(Vec<f32>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// Group header without its leading '/'.
    pub group: String,
    /// As written, including the `NNN; ` ordering prefix.
    pub name: String,
    pub value: Value,
    /// `(lo, hi)`, integers for the integer slots.
    pub range: Option<(f64, f64)>,
}

impl Entry {
    /// Registry key offered to the tweak systems.
    pub fn path(&self) -> String {
        format!("{}/{}", self.group, self.name)
    }

    /// Name without the `NNN; ` / `NN; ` / `a; ` ordering prefix of the serialiser.
    pub fn display_name(&self) -> &str {
        let b = self.name.as_bytes();
        let digits = b.iter().take_while(|c| c.is_ascii_digit()).count();
        let k = if digits > 0 { digits + usize::from(b.get(digits).is_some_and(u8::is_ascii_lowercase)) } else { 1.min(b.iter().take_while(|c| c.is_ascii_lowercase()).count()) };
        if k > 0 && b.get(k) == Some(&b';') {
            self.name[k + 1..].trim_start()
        } else {
            &self.name
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Params {
    /// Text of the `!directory:` lines (slot 4 discards them).
    pub directories: Vec<String>,
    pub entries: Vec<Entry>,
    /// `name = ;`: no slot is called, the variable keeps its value.
    pub empty_values: usize,
    /// Names whose next token is not `=`: the name and that token are lost.
    pub lost_names: usize,
    /// Values that call no slot: path-like tokens, malformed ranges, unterminated lists.
    pub dropped_values: usize,
    pub too_long: usize,
}

fn c_atol(s: &str) -> i32 {
    let b = s.as_bytes();
    let (neg, mut i) = if b.first() == Some(&b'-') { (true, 1) } else { (false, 0) };
    let mut v: i32 = 0;
    while let Some(c) = b.get(i).filter(|c| c.is_ascii_digit()) {
        v = v.wrapping_mul(10).wrapping_add((c - b'0') as i32);
        i += 1;
    }
    if neg { v.wrapping_neg() } else { v }
}

fn c_atof(s: &str) -> f64 {
    let b = s.as_bytes();
    let mut i = usize::from(b.first() == Some(&b'-'));
    while b.get(i).is_some_and(u8::is_ascii_digit) {
        i += 1;
    }
    if b.get(i) == Some(&b'.') {
        i += 1;
        while b.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
    }
    s[..i].parse().unwrap_or(0.0)
}

fn numeric(t: &Tok) -> bool {
    matches!(t.id, TokId::Int | TokId::Float)
}

type Range = Option<(f64, f64)>;

/// `( lo , hi )` after a value. `None` when there is no `(`; `Some(None)` when it is malformed (no slot is called).
/// The token after the value is always consumed; after a complete range the token following `)` too.
fn range(lx: &mut Lexer, int: bool) -> Option<Range> {
    if lx.next(VALUE_LIMIT).id != TokId::RoundOpen {
        return None;
    }
    let conv = |t: &Tok| if int { c_atol(&t.text) as f64 } else { c_atof(&t.text) as f32 as f64 };
    let lo = lx.next(VALUE_LIMIT);
    if !numeric(&lo) {
        return Some(None);
    }
    if lx.next(VALUE_LIMIT).id != TokId::Comma {
        return Some(None);
    }
    let hi = lx.next(VALUE_LIMIT);
    if !numeric(&hi) {
        return Some(None);
    }
    let r = (conv(&lo), conv(&hi));
    if lx.next(VALUE_LIMIT).id == TokId::RoundClose {
        lx.next(VALUE_LIMIT);
    }
    Some(Some(r))
}

fn list(lx: &mut Lexer, first: Option<&Tok>, int: bool) -> Value {
    let mut ints = Vec::new();
    let mut floats = Vec::new();
    let mut add = |t: &Tok| {
        if int { ints.push(c_atol(&t.text)) } else { floats.push(c_atof(&t.text) as f32) }
    };
    if let Some(t) = first {
        add(t);
        loop {
            let t = lx.next(VALUE_LIMIT);
            if numeric(&t) { add(&t) } else { break }
        }
    }
    if int { Value::IntList(ints) } else { Value::FloatList(floats) }
}

fn cut(s: &str) -> String {
    s.chars().take(NAME_LIMIT).collect()
}

/// Parse a whole `.params` file. Never fails: like the exe, unexpected tokens are skipped.
pub fn parse(text: &[u8]) -> Params {
    let mut lx = Lexer { d: text, p: 0 };
    let mut out = Params::default();
    let mut group = String::new();
    loop {
        let t = lx.next(VALUE_LIMIT);
        let mut last = t.id;
        match t.id {
            TokId::Eof => break,
            TokId::Bang => {
                if lx.next(NAME_LIMIT).id == TokId::Str {
                    last = lx.next(VALUE_LIMIT).id;
                    if last == TokId::Colon {
                        let d = lx.next(NAME_LIMIT);
                        last = d.id;
                        if matches!(d.id, TokId::Str | TokId::Path | TokId::Int | TokId::Float) {
                            out.directories.push(d.text);
                        }
                    }
                }
            }
            TokId::Path => {
                last = lx.next(VALUE_LIMIT).id;
                if last == TokId::Colon {
                    let g = cut(&t.text);
                    group = g.strip_prefix('/').unwrap_or(&g).to_owned();
                }
            }
            TokId::Str => {
                let name = cut(&t.text);
                last = lx.next(VALUE_LIMIT).id;
                if last == TokId::Equals {
                    let v = lx.next(VALUE_LIMIT);
                    last = v.id;
                    let got = match v.id {
                        TokId::Int => {
                            let n = c_atol(&v.text);
                            let r = range(&mut lx, true);
                            r.map_or(Some((Value::Int(n), None)), |r| r.map(|r| (Value::Int(n), Some(r))))
                        }
                        TokId::Float => {
                            let n = c_atof(&v.text) as f32;
                            let r = range(&mut lx, false);
                            r.map_or(Some((Value::Float(n), None)), |r| r.map(|r| (Value::Float(n), Some(r))))
                        }
                        TokId::Str => Some((
                            match v.text.as_str() {
                                "true" => Value::Bool(true),
                                "false" => Value::Bool(false),
                                _ => Value::Str { text: v.text, quoted: v.quoted },
                            },
                            None,
                        )),
                        TokId::SquareOpen => {
                            let f = lx.next(VALUE_LIMIT);
                            last = f.id;
                            let val = match f.id {
                                TokId::SquareClose => Some(list(&mut lx, None, false)),
                                TokId::Int => Some(list(&mut lx, Some(&f), true)),
                                TokId::Float => Some(list(&mut lx, Some(&f), false)),
                                _ => None,
                            };
                            val.and_then(|val| {
                                let int = matches!(val, Value::IntList(_));
                                range(&mut lx, int).map_or(Some((val.clone(), None)), |r| r.map(|r| (val.clone(), Some(r))))
                            })
                        }
                        TokId::Semicolon => {
                            out.empty_values += 1;
                            continue;
                        }
                        TokId::TooLong => {
                            out.too_long += 1;
                            None
                        }
                        TokId::Eof => break,
                        _ => None,
                    };
                    match got {
                        Some((value, range)) => out.entries.push(Entry { group: group.clone(), name, value, range }),
                        None => out.dropped_values += 1,
                    }
                } else {
                    out.lost_names += 1;
                }
            }
            TokId::TooLong => out.too_long += 1,
            _ => {}
        }
        if last == TokId::Eof {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(src: &str) -> Params {
        parse(src.as_bytes())
    }

    #[test]
    fn typed_slots_and_ranges() {
        let p = one("!directory: /X\r\n/A/B:\r\n\t'n' = 3 (1, 9);\r\n\t'f' = 0.5 (0.0, 1.0);\r\n\t'b' = 'true';\r\n\t'l' = [1 2 3];\r\n\t'e' = [];\r\n");
        assert_eq!(p.directories, ["/X"]);
        let v: Vec<_> = p.entries.iter().map(|e| (e.path(), e.value.clone(), e.range)).collect();
        assert_eq!(v[0], ("A/B/n".into(), Value::Int(3), Some((1.0, 9.0))));
        assert_eq!(v[1].1, Value::Float(0.5));
        assert_eq!(v[2].1, Value::Bool(true));
        assert_eq!(v[3].1, Value::IntList(vec![1, 2, 3]));
        assert_eq!(v[4].1, Value::FloatList(vec![]));
    }

    #[test]
    fn quirks() {
        // name followed by ';' loses both tokens; exponent float is a word; empty value calls no slot
        let p = one("/G:\n\tAA0; = false;\n\t'x' = 1e5;\n\t'y' = ;\n\t'z' = 1.5e-05;\n\t'r' = 1.0 (-Big, 1.0);\n");
        assert_eq!(p.entries.len(), 1);
        assert_eq!(p.entries[0].value, Value::Str { text: "1e5".into(), quoted: false });
        assert_eq!((p.empty_values, p.dropped_values), (1, 2));
        assert!(p.lost_names >= 2);
    }

    #[test]
    fn escapes_and_group_without_slash() {
        let p = one("Cameras/Data/1.-2.params:\n\t'a' = 'Don\\'t';\n\t'b' = 'x\\y';\n");
        assert_eq!(p.entries[0].group, "Cameras/Data/1.-2.params");
        assert_eq!(p.entries[0].value, Value::Str { text: "Don't".into(), quoted: true });
        assert_eq!(p.entries[1].value, Value::Str { text: "x\\y".into(), quoted: true });
    }

    #[test]
    fn display_name_strips_ordering_prefix() {
        let e = |n: &str| Entry { group: String::new(), name: n.into(), value: Value::Int(0), range: None };
        assert_eq!(e("003; Speed").display_name(), "Speed");
        assert_eq!(e("b; Fade In Time").display_name(), "Fade In Time");
        assert_eq!(e("Speed").display_name(), "Speed");
    }
}
