//! Lists the events of every .fev project to out/audio/events.tsv:
//! project, group path, event, kind, category, parameters, layers (sound definition -> first wave file), volume, priority, 3D distances, loops.
use ss_audio_formats::{EventGroup, Fev};
use std::fs;
use std::path::Path;

const GAME: &str = "/mnt/c/Program Files (x86)/Disney Interactive Studios/Split Second/data/audio/release";

fn walk(fev: &Fev, g: &EventGroup, path: &str, out: &mut String) {
    let here = format!("{path}/{}", g.name);
    for e in &g.events {
        let defs: Vec<String> = e
            .sound_def_refs()
            .iter()
            .filter_map(|&i| fev.sound_defs.get(i as usize))
            .map(|d| format!("{}[{}]", d.name, d.waves.first().map(|w| w.file.rsplit(['/', '\\']).next().unwrap_or("")).unwrap_or("")))
            .collect();
        let params: Vec<String> = String::from_utf8_lossy(&e.tail)
            .split(|c: char| !c.is_ascii_graphic())
            .filter(|s| s.starts_with("param") || s.eq_ignore_ascii_case("rpm") || s.eq_ignore_ascii_case("speed") || s.eq_ignore_ascii_case("load"))
            .map(str::to_string)
            .collect();
        *out += &format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:.2}\t{}\t{}\t{}\n",
            fev.project,
            here,
            e.name,
            if e.kind == 8 { "complex" } else { "simple" },
            e.category,
            params.join(","),
            defs.join(";"),
            e.props.volume(),
            e.props.priority(),
            e.props.max_distance(),
            e.props.max_playbacks()
        );
    }
    for c in &g.children {
        walk(fev, c, &here, out);
    }
}

fn main() {
    let mut files = vec![];
    let mut stack = vec![Path::new(GAME).to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p)
            } else if p.extension().is_some_and(|x| x == "fev") {
                files.push(p)
            }
        }
    }
    files.sort();
    let mut out = String::from("project\tgroup\tevent\tkind\tcategory\tparams\tlayers\tvolume\tpriority\tmax_dist\tmax_playbacks\n");
    for f in files {
        let fev = Fev::parse(&fs::read(&f).unwrap()).unwrap();
        for g in &fev.groups {
            walk(&fev, g, "", &mut out);
        }
    }
    let dest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/audio/events.tsv");
    fs::write(&dest, &out).unwrap();
    println!("{} events", out.lines().count() - 1);
}
