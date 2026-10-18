//! `fe_survey <movie.gfx>...`: loads each movie, runs 60 ticks and prints stage, host calls, diagnostics and the tree head.
use ss_gfx_formats::GfxFile;
use ss_gfx_vm::{Recorder, Vm};

fn main() {
    for p in std::env::args().skip(1) {
        let f = GfxFile::parse(&std::fs::read(&p).unwrap()).unwrap();
        let mut vm = Vm::new(Recorder::default());
        vm.load(&f);
        for _ in 0..60 {
            vm.tick();
        }
        let r = f.frame_size;
        println!("== {p} stage {}x{} fps {}", (r.xmax - r.xmin) / 20, (r.ymax - r.ymin) / 20, f.frame_rate);
        for (t, e) in vm.host.events.iter().take(30) {
            println!("  f{t} {}", e.line());
        }
        for d in vm.diag.iter().take(5) {
            println!("  diag {d}");
        }
        for l in vm.dump_tree().lines().take(40) {
            println!("  | {l}");
        }
    }
}
