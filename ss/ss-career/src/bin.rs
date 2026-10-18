//! The original profile container (docs/49 section 2).
//!
//! ```text
//! file      = scramble(plain)                       byte i xor (i & 0xff) xor KEY[i & 3]
//! plain     = u16 flags (4 = packed) | u16 bin version (3) | item*
//! item      = leaf | node
//! node      = f0 0d ab cd | u32 name hash | item* | de ad dc ba
//! leaf      = bytes up to the next marker: (u32 field hash | value)*, value sizes come from the serialiser (see leaf.rs)
//! ```
//! Parsing keeps every leaf byte, so [`Tree::encode`] gives back the plain bytes exactly.

pub const BEGIN: [u8; 4] = [0xF0, 0x0D, 0xAB, 0xCD];
pub const END: [u8; 4] = [0xDE, 0xAD, 0xDC, 0xBA];
const KEY: [u8; 4] = [0x2A, 0x91, 0x24, 0x4C];

/// Both directions of the file transform; recovered from a sample by known plaintext, the exe does it inside its protection layer.
pub fn scramble(data: &[u8]) -> Vec<u8> {
    data.iter().enumerate().map(|(i, b)| b ^ (i & 0xFF) as u8 ^ KEY[i & 3]).collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    Leaf(Vec<u8>),
    Node(Node),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub name: u32,
    pub items: Vec<Item>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tree {
    pub header: [u8; 4],
    pub items: Vec<Item>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    Short,
    Version(u16),
    Unbalanced(usize),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Short => write!(f, "file shorter than its header"),
            Error::Version(v) => write!(f, "bin version {v}, expected 3"),
            Error::Unbalanced(at) => write!(f, "unbalanced begin/end markers near byte {at}"),
        }
    }
}

impl Tree {
    /// `plain` is the unscrambled file.
    pub fn parse(plain: &[u8]) -> Result<Tree, Error> {
        if plain.len() < 4 {
            return Err(Error::Short);
        }
        let version = u16::from_le_bytes([plain[2], plain[3]]);
        if version != 3 {
            return Err(Error::Version(version));
        }
        let mut stack: Vec<Node> = vec![Node { name: 0, items: Vec::new() }];
        let (mut i, n) = (4, plain.len());
        while i < n {
            if plain[i..].starts_with(&BEGIN) {
                let name = plain.get(i + 4..i + 8).ok_or(Error::Unbalanced(i))?;
                stack.push(Node { name: u32::from_le_bytes(name.try_into().unwrap()), items: Vec::new() });
                i += 8;
            } else if plain[i..].starts_with(&END) {
                if stack.len() < 2 {
                    return Err(Error::Unbalanced(i));
                }
                let done = stack.pop().unwrap();
                stack.last_mut().unwrap().items.push(Item::Node(done));
                i += 4;
            } else {
                let mut j = i;
                while j < n && !plain[j..].starts_with(&BEGIN) && !plain[j..].starts_with(&END) {
                    j += 1;
                }
                stack.last_mut().unwrap().items.push(Item::Leaf(plain[i..j].to_vec()));
                i = j;
            }
        }
        if stack.len() != 1 {
            return Err(Error::Unbalanced(n));
        }
        Ok(Tree { header: plain[..4].try_into().unwrap(), items: stack.pop().unwrap().items })
    }

    pub fn encode(&self) -> Vec<u8> {
        fn put(items: &[Item], out: &mut Vec<u8>) {
            for it in items {
                match it {
                    Item::Leaf(b) => out.extend_from_slice(b),
                    Item::Node(n) => {
                        out.extend_from_slice(&BEGIN);
                        out.extend_from_slice(&n.name.to_le_bytes());
                        put(&n.items, out);
                        out.extend_from_slice(&END);
                    }
                }
            }
        }
        let mut out = self.header.to_vec();
        put(&self.items, &mut out);
        out
    }

    pub fn root(&self) -> Option<&Node> {
        self.items.iter().find_map(|i| if let Item::Node(n) = i { Some(n) } else { None })
    }
}

impl Node {
    pub fn child(&self, name: u32) -> Option<&Node> {
        self.children().find(|n| n.name == name)
    }

    pub fn children(&self) -> impl Iterator<Item = &Node> {
        self.items.iter().filter_map(|i| if let Item::Node(n) = i { Some(n) } else { None })
    }

    pub fn leaves(&self) -> impl Iterator<Item = &[u8]> {
        self.items.iter().filter_map(|i| if let Item::Leaf(b) = i { Some(b.as_slice()) } else { None })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<u8> {
        let mut p = vec![4, 0, 3, 0];
        p.extend_from_slice(&BEGIN);
        p.extend_from_slice(&7u32.to_le_bytes());
        p.extend_from_slice(&[1, 2, 3]);
        p.extend_from_slice(&BEGIN);
        p.extend_from_slice(&9u32.to_le_bytes());
        p.extend_from_slice(&[4]);
        p.extend_from_slice(&END);
        p.extend_from_slice(&[5, 6]);
        p.extend_from_slice(&END);
        p
    }

    #[test]
    fn scramble_is_an_involution() {
        let d: Vec<u8> = (0..600).map(|i| (i * 7) as u8).collect();
        assert_eq!(scramble(&scramble(&d)), d);
        assert_eq!(scramble(&[0, 0, 0, 0, 0])[..5], [0x2A, 0x90, 0x26, 0x4F, 0x2E]);
    }

    #[test]
    fn tree_round_trips_and_nests() {
        let p = sample();
        let t = Tree::parse(&p).unwrap();
        let root = t.root().unwrap();
        assert_eq!(root.name, 7);
        assert_eq!(root.child(9).unwrap().leaves().next().unwrap(), [4]);
        assert_eq!(root.leaves().collect::<Vec<_>>(), [&[1u8, 2, 3][..], &[5, 6][..]]);
        assert_eq!(t.encode(), p);
    }

    #[test]
    fn rejects_bad_input() {
        assert_eq!(Tree::parse(&[1]), Err(Error::Short));
        assert_eq!(Tree::parse(&[4, 0, 2, 0]), Err(Error::Version(2)));
        let mut p = sample();
        p.truncate(p.len() - 4);
        assert!(matches!(Tree::parse(&p), Err(Error::Unbalanced(_))));
        let mut q = vec![4, 0, 3, 0];
        q.extend_from_slice(&END);
        assert!(matches!(Tree::parse(&q), Err(Error::Unbalanced(_))));
    }
}
