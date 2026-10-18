use ss_powerplay::anim;
#[test]
fn explore() {
    let Some(p) = std::env::var_os("PP_FILE") else { return };
    let d = std::fs::read(p).unwrap();
    let pack = anim::read(&d).unwrap();
    println!("systems {} bodies {}", pack.systems.len(), pack.bodies.len());
    let (mut ok, mut fail) = (0, 0);
    for (i, s) in pack.systems.iter().enumerate() {
        for (c, cl) in s.clips.iter().enumerate() {
            match cl.decode() {
                Ok(_) => ok += 1,
                Err(e) => { fail += 1; if fail < 8 { println!("sys {i} {} clip {c}: {e}", s.key()); } }
            }
        }
    }
    println!("clips ok {ok} fail {fail}");
}

#[test]
fn continuity() {
    let Some(p) = std::env::var_os("PP_FILE") else { return };
    let d = std::fs::read(p).unwrap();
    let pack = anim::read(&d).unwrap();
    let mut worst = 1.0f32;
    for s in &pack.systems {
        for cl in &s.clips {
            let Ok(sp) = cl.decode() else { continue };
            let mut prev = sp.sample(0.0);
            let mut t = 0.0;
            while t < cl.raw.duration {
                t += 0.005;
                let cur = sp.sample(t);
                for (a, b) in prev.iter().zip(&cur) {
                    let dot: f32 = a.q.iter().zip(&b.q).map(|(x, y)| x * y).sum::<f32>().abs();
                    if dot < worst { worst = dot; if dot < 0.9 { println!("jump {} t={t:.3} dot {dot} a={:?} b={:?}", s.key(), a.q, b.q); } }
                }
                prev = cur;
            }
        }
    }
    println!("worst quaternion continuity dot {worst}");
}

#[test]
fn steps() {
    let Some(p) = std::env::var_os("PP_FILE") else { return };
    let d = std::fs::read(p).unwrap();
    let pack = anim::read(&d).unwrap();
    for s in &pack.systems {
        for cl in &s.clips {
            let Ok(sp) = cl.decode() else { continue };
            let w = sp.max_cp_step();
            if w.0 > 60.0 { println!("{} step {:.1} deg block {} track {}", s.key(), w.0, w.1, w.2); }
        }
    }
}

#[test]
fn one() {
    let Some(p) = std::env::var_os("PP_FILE") else { return };
    let d = std::fs::read(p).unwrap();
    let pack = anim::read(&d).unwrap();
    let s = pack.systems.iter().find(|s| s.key().ends_with("pp09_crn_girder_drpc_i")).unwrap();
    let sp = s.clips[0].decode().unwrap();
    for q in sp.debug_rot(0, 1).iter().take(12) { println!("{q:?}"); }
    println!("{:?}", s.skeleton.as_ref().map(|k| (&k.bones, &k.reference)));
    println!("{:?}", &s.clips[0].raw.data[..48]);
}

#[test]
fn rest_pose() {
    let Some(p) = std::env::var_os("PP_FILE") else { return };
    let d = std::fs::read(p).unwrap();
    let pack = anim::read(&d).unwrap();
    let (mut n, mut rot_ok, mut pos_ok, mut sc_ok) = (0, 0, 0, 0);
    let mut bad_pos = 0;
    for s in &pack.systems {
        let Some(sk) = &s.skeleton else { continue };
        for cl in &s.clips {
            let Ok(sp) = cl.decode() else { continue };
            for (t, tr) in sp.sample(0.0).iter().enumerate() {
                let b = *cl.bone_of_track.get(t).unwrap_or(&(t as u16)) as usize;
                let r = &sk.reference[b];
                n += 1;
                let dot: f32 = tr.q.iter().zip(&r.q).map(|(a, b)| a * b).sum::<f32>().abs();
                rot_ok += (dot > 0.999) as usize;
                let dp = (0..3).map(|i| (tr.t[i] - r.t[i]).abs()).fold(0.0, f32::max);
                pos_ok += (dp < 0.01) as usize;
                if dp >= 0.01 && bad_pos < 4 { bad_pos += 1; println!("{} bone {b} pos {:?} ref {:?}", s.key(), tr.t, r.t); }
                sc_ok += ((0..3).map(|i| (tr.s[i] - r.s[i]).abs()).fold(0.0, f32::max) < 0.01) as usize;
            }
        }
    }
    println!("tracks {n} rot {rot_ok} pos {pos_ok} scale {sc_ok}");
}

#[test]
fn odd_clip() {
    let Some(p) = std::env::var_os("PP_FILE") else { return };
    let d = std::fs::read(p).unwrap();
    let pack = anim::read(&d).unwrap();
    for s in pack.systems.iter().filter(|s| s.key().ends_with("rc02_bridge_lpillar1_a")) {
        for cl in &s.clips { let r = &cl.raw; println!("tracks {} frames {} bo {:?} fbo {:?} data {} mask {} dur {}", r.tracks, r.num_frames, r.block_offsets, r.float_block_offsets, r.data.len(), r.mask_size, r.duration); }
    }
}

#[test]
fn bodies() {
    let Some(p) = std::env::var_os("PP_FILE") else { return };
    let d = std::fs::read(p).unwrap();
    let pack = anim::read(&d).unwrap();
    for b in pack.bodies.iter().take(40) { println!("{:?} adi {} ppi {} {} inv {} pos {:?}", b.name, b.animation_data_index, b.powerplay_index, b.motion, b.mass_inv, b.position); }
    let mut m = std::collections::BTreeMap::new();
    for b in &pack.bodies { *m.entry((b.animation_data_index, b.powerplay_index)).or_insert(0) += 1; }
    println!("{:?}", m);
}

#[test]
fn pp09() {
    let Some(p) = std::env::var_os("PP_FILE") else { return };
    let d = std::fs::read(p).unwrap();
    let pack = anim::read(&d).unwrap();
    for b in pack.bodies.iter().filter(|b| b.name.to_lowercase().contains("pp09") || b.name.contains("MESH")).take(30) { println!("{:?} pos {:?}", b.name, b.position); }
    let s = &pack.systems[25];
    let sk = s.skeleton.as_ref().unwrap();
    println!("skel {} bones {:?} parents {:?}", sk.name, &sk.bones[..10], &sk.parents[..20]);
    println!("bone_indices {:?}", &s.bone_indices[..20]);
    println!("ref0 {:?} ref1 {:?}", sk.reference[0], sk.reference[1]);
    println!("track->bone {:?}", &s.clips[0].bone_of_track[..20]);
}

#[test]
fn physics_systems() {
    let Some(p) = std::env::var_os("PP_FILE") else { return };
    let d = std::fs::read(p).unwrap();
    let pf = hkx::Packfile::parse(&d).unwrap();
    let refl = hkx::Reflection::from_packfile(&pf).unwrap();
    let mut n = 0;
    for o in pf.objects.iter().filter(|o| o.class == "hkpPhysicsSystem") {
        let v = refl.decode_object(&pf, o.at, "hkpPhysicsSystem").unwrap();
        let name = match v.field("name") { Some(hkx::Value::Str(Some(s))) => s.clone(), _ => String::new() };
        let nb = match v.field("rigidBodies") { Some(hkx::Value::Array(a)) => a.len(), _ => 0 };
        let first = match v.field("rigidBodies") { Some(hkx::Value::Array(a)) => a.first().cloned(), _ => None };
        let fname = match first { Some(hkx::Value::Ptr(Some(r))) => match refl.decode_object(&pf, r, "hkpRigidBody").unwrap().field("name") { Some(hkx::Value::Str(Some(s))) => s.clone(), _ => String::new() }, _ => String::new() };
        if n < 40 { println!("system {:?} bodies {nb} first {fname:?}", name); }
        n += 1;
    }
    println!("{n} physics systems");
    let sys: Vec<_> = ss_powerplay::anim::read(&d).unwrap().systems;
    for s in sys.iter().take(60).filter(|s| !s.bone_indices.is_empty()) { println!("anim {} bones {} bone_indices {}..{:?}", s.key(), s.skeleton.as_ref().map_or(0, |k| k.bones.len()), s.bone_indices.len(), &s.bone_indices[..s.bone_indices.len().min(6)]); }
}

#[test]
fn bone_names() {
    let Some(p) = std::env::var_os("PP_FILE") else { return };
    let d = std::fs::read(p).unwrap();
    let pf = hkx::Packfile::parse(&d).unwrap();
    let refl = hkx::Reflection::from_packfile(&pf).unwrap();
    let mut shown = 0;
    for o in pf.objects.iter().filter(|o| o.class == "hkaSkeleton") {
        let v = refl.decode_object(&pf, o.at, "hkaSkeleton").unwrap();
        if let Some(hkx::Value::Array(b)) = v.field("bones") { if b.len() < 25 && shown < 3 { println!("{:?}", b); shown += 1; } }
    }
    let n = pf.objects.iter().filter(|o| o.class == "hkaBone").count();
    println!("hkaBone objects {n}");
}

#[test]
fn match_bodies_to_bones() {
    let Some(p) = std::env::var_os("PP_FILE") else { return };
    let d = std::fs::read(p).unwrap();
    let pack = ss_powerplay::anim::read(&d).unwrap();
    for s in pack.systems.iter().filter(|s| s.key().ends_with("drpg_a") || s.key().ends_with("heli_explode01_a")).take(2) {
        let sk = s.skeleton.as_ref().unwrap();
        println!("{} bones {:?}", s.key(), sk.bones);
        println!("bone_indices {:?}", s.bone_indices);
    }
}
