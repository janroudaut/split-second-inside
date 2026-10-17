//! `cargo run -p ss-gfx-vm --example run -- movie.gfx [frames | @scenario.scn]`: prints the host calls, then the diagnostics (`TREE=1` prints the display list instead).
use ss_gfx_formats::GfxFile;

fn main() {
    let mut a = std::env::args().skip(1);
    let path = a.next().expect("movie path");
    let arg2 = a.next();
    let f = GfxFile::parse(&std::fs::read(&path).expect("read")).expect("parse");
    if let Some(s) = arg2.as_deref().and_then(|s| s.strip_prefix('@')) {
        print!("{}", ss_gfx_vm::scenario(&f, &std::fs::read_to_string(s).expect("scenario")).expect("scenario"));
        return;
    }
    let frames = arg2.map_or(100, |n| n.parse().expect("frame count"));
    if std::env::var_os("TREE").is_some() {
        let mut vm = ss_gfx_vm::Vm::new(ss_gfx_vm::Recorder::default());
        vm.load(&f);
        for _ in 0..frames {
            vm.tick();
        }
        print!("{}", vm.dump_tree());
        return;
    }
    let r = ss_gfx_vm::run(&f, frames);
    print!("{}", r.trace());
    for d in &r.diag {
        println!("diag: {d}");
    }
}
