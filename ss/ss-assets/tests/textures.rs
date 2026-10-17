//! DDS and SXET figures (check_chapter2.py, check_formats_open.py section T).
mod common;
use ss_assets::ark::{sniff, ArkSource, Kind};
use ss_assets::texture::{streamed_bin, Dim, PixelFormat, Sxet};
use std::collections::BTreeMap;

fn bump(m: &mut BTreeMap<String, u64>, k: impl Into<String>, n: u64) {
    *m.entry(k.into()).or_default() += n;
}

#[test]
fn sxet_and_streamed_textures() {
    let data = data_or_skip!();
    let arks = common::all_arks(&data);
    let mut t = BTreeMap::new();
    for a in &arks {
        let stream_archive = a.name().ends_with(".stream.ark");
        for e in a.entries().iter().filter(|e| e.stored > 0) {
            let h = a.head(e, 16).unwrap();
            match sniff(&h) {
                Kind::Sxet => {
                    let d = a.read(e).unwrap();
                    bump(&mut t, "sxet", 1);
                    let sx = match Sxet::parse(&d) {
                        Ok(s) => s,
                        Err(err) => {
                            bump(&mut t, "sxet_fail", 1);
                            println!("sxet fail {} {:08x}: {err}", a.name(), e.hash);
                            continue;
                        }
                    };
                    bump(&mut t, "sxet_empty", u64::from(sx.images.is_empty()));
                    bump(&mut t, "sxet_doubled", u64::from(sx.doubled));
                    bump(&mut t, "sxet_entries", sx.entries.len() as u64);
                    bump(&mut t, "sxet_named", u64::from(!sx.names.is_empty()));
                    bump(&mut t, "names_not_ascii", sx.names.iter().filter(|n| !n.1.is_ascii()).count() as u64);
                    for i in 0..sx.images.len() {
                        let dds = sx.dds(&d, i).unwrap();
                        bump(&mut t, "dds", 1);
                        bump(&mut t, format!("dds_{:?}", dds.format), 1);
                        bump(&mut t, "dds_len_exact", u64::from(dds.total_len() == sx.images[i].len()));
                        bump(&mut t, "dds_cube", u64::from(dds.dim == Dim::Cube));
                        bump(&mut t, "dds_volume", u64::from(dds.dim == Dim::Volume));
                        bump(&mut t, "dds_premult", u64::from(dds.premultiplied));
                    }
                    bump(&mut t, "streamed_half", (0..sx.entries.len()).filter(|&k| sx.is_streamed_half(k)).count() as u64);
                    for (k, en) in sx.entries.iter().enumerate() {
                        if let Some(i) = sx.image_of_entry(k) {
                            let dds = sx.dds(&d, i).unwrap();
                            let fmt = match dds.format {
                                PixelFormat::Bc1 => 33,
                                PixelFormat::Bc3 if dds.premultiplied => 36,
                                PixelFormat::Bc3 => 37,
                                PixelFormat::Bgra8 => 2,
                                PixelFormat::Bc2 => 0,
                            };
                            let same = en.fmt == fmt && en.mips == dds.mip_count && en.width == dds.width && en.height == dds.height;
                            bump(&mut t, "entry_matches_image", u64::from(same));
                            bump(&mut t, "mm_fmt", u64::from(en.fmt != fmt));
                            bump(&mut t, "mm_mips", u64::from(en.mips != dds.mip_count));
                            bump(&mut t, "mm_w", u64::from(en.width != dds.width));
                            bump(&mut t, "mm_h", u64::from(en.height != dds.height));
                            bump(&mut t, "mm_faces", u64::from(en.faces != dds.layers() * if dds.dim == Dim::Volume { dds.depth } else { 1 }));
                            if en.fmt != fmt && t["mm_fmt"] < 4 { println!("fmt mm {:?} {} {}", dds.format, en.fmt, dds.premultiplied); }
                            bump(&mut t, "entry_with_image", 1);
                            if !sx.names.is_empty() {
                                bump(&mut t, "name_hash_matches_entry", u64::from(sx.names[i].0 == en.hash));
                            }
                        }
                    }
                }
                Kind::Bin if stream_archive => {
                    let d = a.read(e).unwrap();
                    if d.get(4..8) == Some(b"DDS ") {
                        match streamed_bin(&d) {
                            Ok(dds) => {
                                bump(&mut t, "bin_dds", 1);
                                bump(&mut t, format!("bin_{:?}", dds.format), 1);
                                bump(&mut t, "bin_cube", u64::from(dds.dim == Dim::Cube));
                                bump(&mut t, "bin_payload_exact", 1);
                            }
                            Err(err) => println!("bin fail {} {:08x}: {err}", a.name(), e.hash),
                        }
                    }
                }
                _ => {}
            }
        }
    }
    for (k, v) in &t {
        println!("FIG tex.{k}={v}");
    }
    let g = |k: &str| t.get(k).copied().unwrap_or(0);
    assert_eq!((g("sxet"), g("sxet_fail"), g("sxet_empty"), g("sxet_doubled")), (1_230, 0, 100, 98));
    assert_eq!((g("dds"), g("dds_Bc1"), g("dds_Bc3"), g("dds_premult"), g("dds_Bgra8")), (10_654, 5_977, 4_131, 4_015, 546));
    assert_eq!(g("dds_len_exact"), g("dds"));
    assert_eq!(g("entry_matches_image"), g("entry_with_image"));
    assert_eq!((g("bin_dds"), g("bin_Bc1"), g("bin_Bc3"), g("bin_Bgra8"), g("bin_cube")), (5_409, 3_104, 2_275, 30, 170));
    assert_eq!(g("streamed_half"), 5_411);
    assert_eq!(g("names_not_ascii"), 0);
    assert_eq!((g("dds_cube"), g("dds_volume")), (278, 121));
}
