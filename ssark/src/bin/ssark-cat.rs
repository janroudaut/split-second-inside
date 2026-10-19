//! `ssark-cat <ark> <index>...`: writes the decoded bytes of the entries (table order) to stdout, each as `u32 le length | bytes`.
//! Reads the table and the stored range only, never the whole archive.
#![forbid(unsafe_code)]
use ssark::*;
use std::io::{Read, Seek, SeekFrom, Write};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() < 3 {
        eprintln!("usage: ssark-cat <ark> <index>...");
        std::process::exit(2);
    }
    let mut f = std::fs::File::open(&a[1]).expect("open");
    let mut head = [0u8; 12];
    f.read_exact(&mut head).expect("header");
    let n = u32::from_le_bytes(head[8..12].try_into().unwrap()) as usize;
    let mut table = vec![0u8; TABLE_START + n * ENTRY_SIZE];
    f.seek(SeekFrom::Start(0)).unwrap();
    f.read_exact(&mut table).expect("table");
    let entries = parse_table(&table).expect("bad header");
    let mut out = std::io::stdout().lock();
    for s in &a[2..] {
        let e = entries[s.parse::<usize>().expect("index")];
        let mut raw = vec![0u8; e.stored as usize];
        f.seek(SeekFrom::Start(e.offset as u64)).unwrap();
        f.read_exact(&mut raw).expect("range");
        let b = decode(&e, &raw).unwrap_or_default();
        out.write_all(&(b.len() as u32).to_le_bytes()).unwrap();
        out.write_all(&b).unwrap();
    }
}
