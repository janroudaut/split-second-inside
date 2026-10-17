//! `cargo run -p ss-gfx-vm --example dis -- movie.gfx [needle]`: disassembles the action blocks that contain `needle`,
//! constants resolved against the block's pool.
use ss_gfx_formats::{ActionData, GfxFile, PushValue};

fn main() {
    let mut a = std::env::args().skip(1);
    let path = a.next().expect("movie path");
    let needle = a.next().unwrap_or_default();
    let f = GfxFile::parse(&std::fs::read(&path).expect("read")).expect("parse");
    for (i, (kind, block)) in f.action_blocks().into_iter().enumerate() {
        let mut pool: Vec<String> = Vec::new();
        let text: Vec<String> = block
            .iter()
            .map(|x| {
                let d = match &x.data {
                    ActionData::ConstantPool(p) => {
                        pool = p.clone();
                        format!("{} strings", p.len())
                    }
                    ActionData::Push(v) => v
                        .iter()
                        .map(|p| match p {
                            PushValue::Constant(c) => format!("{:?}", pool.get(*c as usize).cloned().unwrap_or_default()),
                            o => format!("{o:?}"),
                        })
                        .collect::<Vec<_>>()
                        .join(", "),
                    ActionData::None => String::new(),
                    o => format!("{o:?}"),
                };
                format!("{:04x} {} {}", x.offset, x.mnemonic(), d)
            })
            .collect();
        if text.iter().any(|l| l.contains(&needle)) {
            println!("--- block {i} {kind:?}");
            for l in text {
                println!("{l}");
            }
        }
    }
}
