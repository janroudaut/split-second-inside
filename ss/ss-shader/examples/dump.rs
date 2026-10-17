//! `cargo run -p ss-shader --example dump -- <container> <index>`: prints the WGSL of the index-th bytecode of a .cxf/.fxc.
use ss_shader::*;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let data = std::fs::read(&a[1]).unwrap();
    let list = scan(&data);
    let (off, code) = list[a[2].parse::<usize>().unwrap()];
    let sh = parse(code).unwrap();
    println!("// offset {off}, {:?} {}_{}, {} instructions", sh.stage, sh.major, sh.minor, sh.insts.len());
    println!("{}", wgsl::translate(&sh).unwrap().wgsl);
}
