#![forbid(unsafe_code)]
use hkx::{Packfile, Reflection, Value};
use std::collections::BTreeMap;

fn show(v: &Value, ind: usize, out: &mut String) {
    let pad = "  ".repeat(ind);
    match v {
        Value::Struct(c, f) => {
            out.push_str(&format!("{c} {{\n"));
            for (n, v) in f {
                out.push_str(&format!("{pad}  {n}: "));
                show(v, ind + 1, out);
                out.push('\n');
            }
            out.push_str(&format!("{pad}}}"));
        }
        Value::Array(a) if a.len() > 8 => out.push_str(&format!("[{} éléments]", a.len())),
        Value::Array(a) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                show(x, ind + 1, out);
            }
            out.push(']');
        }
        Value::Ptr(Some(r)) => out.push_str(&format!("->s{}:{:#x}", r.section, r.offset)),
        Value::Enum(v, Some(n)) => out.push_str(&format!("{n}({v})")),
        other => out.push_str(&format!("{other:?}")),
    }
}

fn unsupported(v: &Value) -> usize {
    match v {
        Value::Unsupported(_) => 1,
        Value::Array(a) => a.iter().map(unsupported).sum(),
        Value::Struct(_, f) => f.iter().map(|(_, v)| unsupported(v)).sum(),
        _ => 0,
    }
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut decode = None;
    let mut max = 3usize;
    let mut reflect = false;
    let mut verify = false;
    let mut bodies = false;
    while let Some(a) = args.first().cloned() {
        match a.as_str() {
            "--decode" => decode = Some(args.remove(1)),
            "--max" => max = args.remove(1).parse().expect("--max N"),
            "--reflect" => reflect = true,
            "--verify" => verify = true,
            "--bodies" => bodies = true,
            _ => break,
        }
        args.remove(0);
    }
    if args.is_empty() {
        eprintln!("usage : hkx-dump [--reflect] [--decode CLASSE [--max N]] <fichier.w57>...");
        std::process::exit(2);
    }
    for path in &args {
        let data = std::fs::read(path).expect("lecture");
        let pf = match Packfile::parse(&data) {
            Ok(p) => p,
            Err(e) => {
                println!("{path}\tERREUR\t{e}");
                continue;
            }
        };
        let h = &pf.header;
        println!("{path}: {} v{} tag={} size={} sections={} racine={}", h.contents_version, h.file_version, h.user_tag, data.len(), h.num_sections, pf.contents().map_or("?", |o| o.class.as_str()));
        for s in &pf.sections {
            println!("  {:<16} data@{:#x} len={:#x} local={} global={} virt={}", s.name, s.data_start, s.data_len(), s.local.len(), s.global.len(), s.virt.len());
        }
        let refl = Reflection::from_packfile(&pf).expect("réflexion");
        if bodies {
            for o in pf.objects.iter().filter(|o| o.class == "hkpRigidBody") {
                let Ok(b) = refl.decode_object(&pf, o.at, "hkpRigidBody") else { continue };
                let m = b.field("motion").unwrap();
                let ms = m.field("motionState").unwrap();
                let tr = match ms.field("transform") {
                    Some(Value::Floats(f)) => format!("{:.3}\t{:.3}\t{:.3}", f[12], f[13], f[14]),
                    _ => "?".into(),
                };
                let (inv_i, mass) = match m.field("inertiaAndMassInv") {
                    Some(Value::Floats(f)) => (format!("{:.4}", f[0]), if f[3] > 0.0 { format!("{:.3}", 1.0 / f[3]) } else { "inf".into() }),
                    _ => ("?".into(), "?".into()),
                };
                let mt = match m.field("type") {
                    Some(Value::Enum(_, Some(n))) => n.clone(),
                    _ => "?".into(),
                };
                let shape = match b.field("collidable").and_then(|c| c.field("shape")) {
                    Some(Value::Ptr(Some(r))) => pf.objects.iter().find(|x| x.at == *r).map_or("?", |x| x.class.as_str()).to_string(),
                    _ => "-".into(),
                };
                let name = match b.field("name") {
                    Some(Value::Str(Some(n))) => n.clone(),
                    _ => "".into(),
                };
                let g = |f: &str| match b.field("material").and_then(|m| m.field(f)) {
                    Some(Value::Real(x)) => format!("{x:.3}"),
                    _ => "?".into(),
                };
                println!("{path}\t{name}\t{mt}\t{mass}\t{tr}\t{}\t{}\t{shape}\t{inv_i}", g("friction"), g("restitution"));
            }
        } else if verify {
            let mut bad: BTreeMap<String, usize> = BTreeMap::new();
            for o in pf.objects.iter().filter(|o| o.at.section != 1) {
                match refl.decode_object(&pf, o.at, &o.class) {
                    Err(e) => *bad.entry(format!("{}: {e}", o.class)).or_default() += 1,
                    Ok(v) if unsupported(&v) > 0 => *bad.entry(format!("{}: Unsupported", o.class)).or_default() += 1,
                    Ok(_) => {}
                }
            }
            for (k, n) in bad {
                println!("  KO x{n} {k}");
            }
        } else if let Some(class) = &decode {
            for o in pf.objects.iter().filter(|o| &o.class == class).take(max) {
                let mut s = String::new();
                match refl.decode_object(&pf, o.at, class) {
                    Ok(v) => show(&v, 0, &mut s),
                    Err(e) => s = format!("ERREUR {e}"),
                }
                println!("  @s{}:{:#x} {s}", o.at.section, o.at.offset);
            }
        } else if reflect {
            let mut cl: Vec<_> = refl.classes.values().collect();
            cl.sort_by(|a, b| a.name.cmp(&b.name));
            for c in cl {
                println!("  class {} : {} size={:#x}", c.name, c.parent.as_deref().unwrap_or("-"), c.object_size);
                for m in &c.members {
                    println!("    +{:#04x} {} ty={} sub={} n={} cls={:?} enum={:?}", m.offset, m.name, m.ty, m.subtype, m.array_size, m.class, m.enum_def.as_ref().map(|e| &e.name));
                }
            }
        } else {
            let mut hist: BTreeMap<(u32, &str), usize> = BTreeMap::new();
            for o in &pf.objects {
                *hist.entry((o.at.section, o.class.as_str())).or_default() += 1;
            }
            for ((s, c), n) in hist {
                println!("  obj s{s} {c} x{n}");
            }
        }
    }
}
