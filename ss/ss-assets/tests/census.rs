//! Check ch.2 figures: kinds over the 42 archives.
mod common;
use ss_assets::ark::{sniff, ArkSource, Kind};
use std::collections::BTreeMap;

#[test]
fn kinds_over_all_archives() {
    let data = data_or_skip!();
    let arks = common::all_arks(&data);
    let (mut total, mut empty) = (0usize, 0usize);
    let mut kinds: BTreeMap<Kind, usize> = BTreeMap::new();
    let mut short_text = 0usize;
    for a in &arks {
        for e in a.entries() {
            total += 1;
            if e.stored == 0 {
                empty += 1;
                continue;
            }
            let k = sniff(&a.head(e, 64).unwrap());
            short_text += usize::from(k == Kind::Text && a.read(e).unwrap().len() < 16);
            *kinds.entry(k).or_default() += 1;
        }
    }
    let k = |x| kinds.get(&x).copied().unwrap_or(0);
    println!("FIG short_text={short_text}");
    println!("FIG archives={} entries={total} empty={empty}", arks.len());
    println!(
        "FIG bin={} r0108={} irds={} text={} params={} rdhs={} cxf={} sxet={} w57={} gfx={}",
        k(Kind::Bin), k(Kind::R0108), k(Kind::Irds), k(Kind::Text) + k(Kind::Params), k(Kind::Params),
        k(Kind::Rdhs), k(Kind::Cxf), k(Kind::Sxet), k(Kind::W57), k(Kind::Gfx)
    );
    assert_eq!(arks.len(), 42);
    assert_eq!(total, 37_113);
    assert_eq!(empty, 51);
    assert_eq!((k(Kind::Bin), k(Kind::R0108), k(Kind::Irds), k(Kind::Rdhs), k(Kind::Cxf), k(Kind::Sxet)), (13_539, 12_361, 3_918, 1_280, 1_280, 1_230));
    assert_eq!((k(Kind::Text) + k(Kind::Params), k(Kind::Params), k(Kind::W57), k(Kind::Gfx)), (3_123, 1_302, 195, 136));
}
