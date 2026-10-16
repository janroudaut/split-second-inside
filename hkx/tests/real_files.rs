use hkx::{Error, Packfile, Reflection, Value};
use std::path::{Path, PathBuf};

fn out_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../out")
}

fn read(rel: &str) -> Vec<u8> {
    let p = out_dir().join(rel);
    std::fs::read(&p).unwrap_or_else(|e| panic!("échantillon {} illisible : {e}", p.display()))
}

fn all_w57(dir: &Path, acc: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            all_w57(&p, acc);
        } else if p.extension().is_some_and(|x| x == "w57") {
            acc.push(p);
        }
    }
}

#[test]
fn resident_sample_header_and_objects() {
    let data = read("resident/_unnamed/42ad6018.w57");
    let pf = Packfile::parse(&data).unwrap();
    assert_eq!(pf.header.contents_version, "Havok-5.5.0-r1");
    assert_eq!((pf.header.layout.pointer_size, pf.header.layout.little_endian), (4, true));
    let names: Vec<_> = pf.sections.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["__classnames__", "__types__", "__data__"]);
    assert_eq!(pf.contents().unwrap().class, "hkpPhysicsSystem");
    let count = |c: &str| pf.objects.iter().filter(|o| o.class == c).count();
    assert_eq!(count("hkpRigidBody"), 40);
    assert_eq!(count("hkpConvexVerticesShape"), 28);
    assert_eq!(count("hkClass"), 37);
}

#[test]
fn resident_sample_decodes_rigid_body() {
    let data = read("resident/_unnamed/42ad6018.w57");
    let pf = Packfile::parse(&data).unwrap();
    let refl = Reflection::from_packfile(&pf).unwrap();
    assert_eq!(refl.classes["hkpRigidBody"].parent.as_deref(), Some("hkpEntity"));
    let o = pf.objects.iter().find(|o| o.class == "hkpRigidBody").unwrap();
    let b = refl.decode_object(&pf, o.at, &o.class).unwrap();
    let mat = b.field("material").unwrap();
    assert_eq!(mat.field("friction"), Some(&Value::Real(0.5)));
    assert_eq!(mat.field("restitution"), Some(&Value::Real(0.4)));
    assert_eq!(mat.field("responseType"), Some(&Value::Enum(1, Some("RESPONSE_SIMPLE_CONTACT".into()))));
    let m = b.field("motion").unwrap();
    assert_eq!(m.field("type"), Some(&Value::Enum(2, Some("MOTION_SPHERE_INERTIA".into()))));
    let Some(Value::Floats(f)) = m.field("inertiaAndMassInv") else { panic!() };
    assert!((1.0 / f[3] - 1000.0).abs() < 1.0, "masse {}", 1.0 / f[3]);
}

#[test]
fn rejects_bad_input() {
    let data = read("resident/_unnamed/42ad6018.w57");
    assert_eq!(Packfile::parse(&data[..16]).err(), Some(Error::Truncated { what: "en-tête", at: 0 }));
    let mut bad = data.clone();
    bad[0] ^= 1;
    assert_eq!(Packfile::parse(&bad).err(), Some(Error::BadMagic));
    assert!(Packfile::parse(&data[..0x2000]).is_err());
}

#[test]
fn whole_corpus_parses_and_decodes() {
    let mut files = vec![];
    all_w57(&out_dir(), &mut files);
    assert!(files.len() >= 190, "corpus trouvé : {}", files.len());
    for f in files {
        let data = std::fs::read(&f).unwrap();
        let pf = Packfile::parse(&data).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
        let refl = Reflection::from_packfile(&pf).unwrap();
        for o in pf.objects.iter().filter(|o| o.at.section != 1) {
            refl.decode_object(&pf, o.at, &o.class).unwrap_or_else(|e| panic!("{} {}: {e}", f.display(), o.class));
        }
    }
}
