//! Headless runner: loads a movie, advances it and returns the host calls it made.
use ss_gfx_formats::GfxFile;

use crate::host::{Arg, Event, Recorder};
use crate::vm::Vm;

#[derive(Debug, Default)]
pub struct Run {
    pub events: Vec<(u32, Event)>,
    pub diag: Vec<String>,
}

impl Run {
    /// One line per host call: `f<tick> <call>`; load-time calls are tick 0.
    pub fn trace(&self) -> String {
        self.events.iter().map(|(f, e)| format!("f{f} {}\n", e.line())).collect()
    }
}

pub fn run(f: &GfxFile, frames: u32) -> Run {
    let mut vm = Vm::new(Recorder::default());
    vm.load(f);
    for _ in 0..frames {
        vm.tick();
    }
    Run { events: std::mem::take(&mut vm.host.events), diag: std::mem::take(&mut vm.diag) }
}

fn parse_arg(t: &str) -> Arg {
    match t {
        "true" => Arg::Bool(true),
        "false" => Arg::Bool(false),
        "null" => Arg::Null,
        "undefined" => Arg::Undefined,
        _ => match (t.strip_prefix('"').and_then(|x| x.strip_suffix('"')), t.parse::<f64>()) {
            (Some(s), _) => Arg::Str(s.into()),
            (None, Ok(n)) => Arg::Num(n),
            _ => Arg::Str(t.into()),
        },
    }
}

fn tokens(line: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = line.trim();
    while !rest.is_empty() {
        let end = match rest.strip_prefix('"') {
            Some(r) => r.find('"').map_or(rest.len(), |i| i + 2),
            None => rest.find(' ').unwrap_or(rest.len()),
        };
        out.push(&rest[..end]);
        rest = rest[end..].trim_start();
    }
    out
}

/// Runs a scripted session and returns its transcript. Lines: `tick N`, `call <name> <args>`, `get <path>`, `set <path> <value>`,
/// `key down|up <code>`, `fire <path> <event>`, `tree`; `#` starts a comment, a `movie <path>` line is for the caller. Arguments are numbers, `true`, `false`, `null`,
/// `undefined` or `"quoted strings"`. Host calls are listed after the step that made them, prefixed with the tick.
pub fn scenario(f: &GfxFile, script: &str) -> Result<String, String> {
    let mut vm = Vm::new(Recorder::default());
    let mut out = String::new();
    let flush = |vm: &mut Vm<Recorder>, out: &mut String| {
        for (t, e) in vm.host.events.drain(..) {
            out.push_str(&format!("  f{t} {}\n", e.line()));
        }
    };
    vm.load(f);
    out.push_str("load\n");
    flush(&mut vm, &mut out);
    for line in script.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with("movie ")) {
        let t = tokens(line);
        out.push_str(&format!("> {line}\n"));
        match t.as_slice() {
            ["tick", n] => {
                for _ in 0..n.parse::<u32>().map_err(|e| format!("{line}: {e}"))? {
                    vm.tick();
                }
            }
            ["call", name, args @ ..] => {
                let a: Vec<Arg> = args.iter().map(|x| parse_arg(x)).collect();
                match vm.invoke(name, &a) {
                    Ok(r) => out.push_str(&format!("  = {r:?}\n")),
                    Err(e) => out.push_str(&format!("  error: {e}\n")),
                }
            }
            ["get", path] => out.push_str(&format!("  = {:?}\n", vm.get_path(path))),
            ["set", path, v] => vm.set_path(path, &parse_arg(v)),
            ["key", dir, code] => vm.key_event(*dir == "down", code.parse().map_err(|e| format!("{line}: {e}"))?, 0),
            ["fire", path, ev] => {
                if let Err(e) = vm.fire_clip_event(path, ev) {
                    out.push_str(&format!("  error: {e}\n"));
                }
            }
            ["tree"] => out.push_str(&vm.dump_tree()),
            _ => return Err(format!("unknown step: {line}")),
        }
        flush(&mut vm, &mut out);
    }
    let mut seen: Vec<(&String, usize)> = Vec::new();
    for d in &vm.diag {
        match seen.iter_mut().find(|(m, _)| *m == d) {
            Some((_, n)) => *n += 1,
            None => seen.push((d, 1)),
        }
    }
    for (d, n) in seen {
        out.push_str(&format!("diag: {d}{}\n", if n > 1 { format!(" (x{n})") } else { String::new() }));
    }
    Ok(out)
}
