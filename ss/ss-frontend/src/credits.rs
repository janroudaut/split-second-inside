//! The credit list of the staff-credits screen (docs/49 section 5e): `ui/frontend/credits/CreditListPC.txt` (`_PL`, `_RU` for those two languages, `0x4dcc00`) read the
//! way the movie `FE_Credits2.gfx` is fed it line by line (`SetNextLine(zIndex, zText, zStyle, zSpacing)`).
use crate::Dict;

/// One line: the style (`H1`, `H2`, `H3`) and the text, a `TEXT_` key or a plain name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub style: String,
    pub text: String,
}

/// UTF-16 little endian with a byte-order mark, one `<style> <text>` per CR LF line; a line with a style only is a blank line.
pub fn parse_list(bytes: &[u8]) -> Vec<Line> {
    let units: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).skip_while(|&u| u == 0xFEFF).collect();
    String::from_utf16_lossy(&units)
        .split("\r\n")
        .filter(|l| !l.is_empty())
        .map(|l| match l.split_once(' ') {
            Some((style, text)) => Line { style: style.into(), text: text.into() },
            None => Line { style: l.into(), text: String::new() },
        })
        .collect()
}

impl Line {
    /// The text as the movie shows it: a `TEXT_` key through the string table.
    pub fn shown(&self, dict: &Dict) -> String {
        if self.text.starts_with("TEXT_") { dict.text(&self.text).to_string() } else { self.text.clone() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_is_utf16_lines_of_style_and_text() {
        let mut b = vec![0xFF, 0xFE];
        for u in "H1 TEXT_CREDITS_LINE1\r\nH3 Nick Baynes\r\nH3\r\n".encode_utf16() {
            b.extend(u.to_le_bytes());
        }
        let l = parse_list(&b);
        assert_eq!(l.len(), 3);
        assert_eq!((l[0].style.as_str(), l[0].text.as_str()), ("H1", "TEXT_CREDITS_LINE1"));
        assert_eq!((l[1].style.as_str(), l[1].text.as_str()), ("H3", "Nick Baynes"));
        assert_eq!(l[2], Line { style: "H3".into(), text: String::new() });
    }
}
