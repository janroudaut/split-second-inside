//! Hand-assembled programs: parser edge cases, interpreter semantics, translator output.
use ss_shader::interp::{Host, Inputs, Lod, run};
use ss_shader::wgsl::translate;
use ss_shader::*;

const VS: u32 = 0xFFFE0300;
const PS: u32 = 0xFFFF0300;

fn reg(t: u32, n: u32) -> u32 {
    n | ((t & 7) << 28) | ((t & 0x18) << 8)
}
fn dst(t: u32, n: u32, mask: u32, m: u32) -> u32 {
    reg(t, n) | (mask << 16) | (m << 20) | 1 << 31
}
fn src(t: u32, n: u32, swz: u32, m: u32) -> u32 {
    reg(t, n) | (swz << 16) | (m << 24) | 1 << 31
}
const ID: u32 = 0xE4;
const XXXX: u32 = 0x00;
fn ins(op: u32, args: &[u32]) -> Vec<u32> {
    let mut v = vec![op | ((args.len() as u32) << 24)];
    v.extend_from_slice(args);
    v
}
fn dcl(usage: u32, idx: u32, d: u32) -> Vec<u32> {
    ins(31, &[usage | (idx << 16) | 1 << 31, d])
}
fn dcl_sampler(ty: u32, n: u32) -> Vec<u32> {
    ins(31, &[(ty << 27) | 1 << 31, dst(10, n, 15, 0)])
}
fn def(n: u32, v: [f32; 4]) -> Vec<u32> {
    let mut a = vec![dst(2, n, 15, 0)];
    a.extend(v.map(f32::to_bits));
    ins(81, &a)
}
fn prog(ver: u32, parts: &[Vec<u32>]) -> Vec<u8> {
    let mut t = vec![ver];
    for p in parts {
        t.extend_from_slice(p);
    }
    t.push(0xFFFF);
    t.iter().flat_map(|w| w.to_le_bytes()).collect()
}

struct Tex;
impl Host for Tex {
    fn sample(&mut self, unit: u32, lod: Lod, c: [f32; 4]) -> [f32; 4] {
        assert_eq!(lod, Lod::Implicit);
        [c[0] + unit as f32, c[1], c[2], c[3]]
    }
}

fn eval(code: &[u8], mut f: impl FnMut(&mut Inputs)) -> interp::Outputs {
    let mut inp = Inputs::default();
    f(&mut inp);
    run(&parse(code).unwrap(), &inp, &mut Tex).unwrap()
}

#[test]
fn parse_errors() {
    assert_eq!(parse(&[]), Err(ParseError::Truncated));
    assert!(matches!(parse(&prog(0x0300_0300, &[])), Err(ParseError::BadVersion(_))));
    assert!(matches!(parse(&prog(PS, &[ins(77, &[])])), Err(ParseError::UnknownOpcode(77))));
    let endif = ins(43, &[]);
    assert!(matches!(parse(&prog(PS, &[endif.clone()])), Err(ParseError::BadNesting(_))));
    assert!(matches!(parse(&prog(PS, &[ins(44, &[])])), Err(ParseError::BadNesting(_))));
    let mut open = prog(PS, &[ins(38, &[src(7, 0, ID, 0)])]);
    assert!(matches!(parse(&open), Err(ParseError::BadNesting(_))));
    open.truncate(8);
    assert_eq!(parse(&open), Err(ParseError::Truncated));
}

#[test]
fn parse_relative_addressing_and_defs() {
    let rel_src = reg(2, 3) | (ID << 16) | 1 << 13 | 1 << 31;
    let a0x = src(3, 0, XXXX, 0);
    let code = prog(
        VS,
        &[
            dcl(0, 0, dst(1, 0, 15, 0)),
            dcl(0, 0, dst(6, 0, 15, 0)),
            def(1, [1.0, 2.0, 3.0, 4.0]),
            ins(46, &[dst(3, 0, 1, 0), src(1, 0, XXXX, 0)]),
            ins(1, &[dst(0, 0, 15, 0), rel_src, a0x]),
            ins(1, &[dst(6, 0, 15, 0), src(0, 0, ID, 0)]),
        ],
    );
    let sh = parse(&code).unwrap();
    assert_eq!(sh.def_f, vec![(1, [1.0, 2.0, 3.0, 4.0])]);
    assert_eq!(sh.insts[1].srcs[0].rel, Some(Rel { file: File::Addr, comp: 0 }));
    assert_eq!(sh.insts[1].srcs.len(), 1);
    let w = translate(&sh).unwrap().wgsl;
    assert!(w.contains("cr(a0.x + 3i)") && w.contains("fn cr(i: i32)") && w.contains("if (i == 1) { return c1; }"), "{w}");

    let out = eval(&code, |i| {
        i.v[0] = [2.4, 0.0, 0.0, 0.0];
        i.consts[3 + 2] = [5.0, 6.0, 7.0, 8.0];
    });
    assert_eq!(out.o[0], [5.0, 6.0, 7.0, 8.0], "mova rounds 2.4 to 2 and reads c[a0.x + 3]");
    let out = eval(&code, |i| i.v[0] = [-9.0, 0.0, 0.0, 0.0]);
    assert_eq!(out.o[0], [0.0; 4], "out-of-range relative read is zero");
}

#[test]
fn arithmetic_semantics() {
    // oC0 = [rsq(-4), log2(-8), pow(-2, 3), sin(0)] through single-component destinations
    let d = |c: u32| dst(8, 0, c, 0);
    let c = |n: u32, s: u32| src(2, n, s, 0);
    let code = prog(
        PS,
        &[
            ins(7, &[d(1), c(0, XXXX)]),
            ins(15, &[d(2), c(1, XXXX)]),
            ins(32, &[d(4), c(2, XXXX), c(2, 0x55)]),
            ins(37, &[dst(0, 0, 3, 0), c(3, XXXX)]),
            ins(1, &[d(8), src(0, 0, 0x55, 0)]),
        ],
    );
    let o = eval(&code, |i| {
        i.consts[0] = [-4.0; 4];
        i.consts[1] = [-8.0; 4];
        i.consts[2] = [-2.0, 3.0, 0.0, 0.0];
        i.consts[3] = [0.0; 4];
    });
    assert_eq!(o.oc[0][0], 0.5, "rsq uses |x|");
    assert_eq!(o.oc[0][1], 3.0, "log uses |x|");
    assert!((o.oc[0][2] - 8.0).abs() < 1e-5);
    assert_eq!(o.oc[0][3], 0.0, "sin(0)");
    let sat = prog(PS, &[ins(1, &[dst(8, 0, 15, 1), src(2, 0, ID, 0)])]);
    let o = eval(&sat, |i| i.consts[0] = [-1.0, 0.5, 2.0, f32::NAN]);
    assert_eq!(o.oc[0], [0.0, 0.5, 1.0, 0.0], "saturate clamps and maps NaN to 0");
}

#[test]
fn flow_control_and_texkill() {
    // rep i0 (3 times): r0.x += 1 ; ifc_gt r0.x, c0.x: break
    let defi = ins(48, &[dst(7, 0, 15, 0), 3, 0, 0, 0]);
    let code = prog(
        PS,
        &[
            defi,
            ins(38, &[src(7, 0, ID, 0)]),
            ins(2, &[dst(0, 0, 1, 0), src(0, 0, XXXX, 0), src(2, 1, XXXX, 0)]),
            {
                let mut v = ins(45, &[src(0, 0, XXXX, 0), src(2, 0, XXXX, 0)]);
                v[0] |= 1 << 16;
                v
            },
            ins(39, &[]),
            ins(1, &[dst(8, 0, 15, 0), src(0, 0, XXXX, 0)]),
        ],
    );
    assert_eq!(parse(&code).unwrap().def_i, vec![(0, [3, 0, 0, 0])]);
    let o = eval(&code, |i| {
        i.consts[0] = [100.0; 4];
        i.consts[1] = [1.0; 4];
    });
    assert_eq!(o.oc[0][0], 3.0);
    let o = eval(&code, |i| {
        i.consts[0] = [1.5; 4];
        i.consts[1] = [1.0; 4];
    });
    assert_eq!(o.oc[0][0], 2.0, "breakc_gt leaves the loop after the second iteration");

    let kill = prog(PS, &[ins(1, &[dst(0, 0, 15, 0), src(2, 0, ID, 0)]), ins(65, &[dst(0, 0, 7, 0)])]);
    assert!(eval(&kill, |i| i.consts[0] = [1.0, 1.0, -0.1, -5.0]).killed);
    assert!(!eval(&kill, |i| i.consts[0] = [1.0, 1.0, 0.0, -5.0]).killed, "w is ignored");
    let w = translate(&parse(&kill).unwrap()).unwrap().wgsl;
    assert!(w.contains("discard"), "{w}");
}

#[test]
fn translation_conventions() {
    let code = prog(
        PS,
        &[
            dcl(5, 0, dst(1, 0, 15, 0)),
            dcl_sampler(3, 1),
            dcl_sampler(2, 0),
            dcl_sampler(4, 2),
            ins(66, &[dst(0, 0, 15, 0), src(1, 0, ID, 0), src(10, 1, ID, 0)]),
            ins(66, &[dst(0, 1, 15, 0), src(1, 0, ID, 0), src(10, 0, ID, 0)]),
            ins(66, &[dst(0, 2, 15, 0), src(1, 0, ID, 0), src(10, 2, ID, 0)]),
            ins(1, &[dst(8, 0, 15, 0), src(17, 0, ID, 0)]),
            ins(1, &[dst(8, 1, 15, 0), src(17, 1, ID, 0)]),
            ins(1, &[dst(9, 0, 1, 0), src(0, 0, XXXX, 0)]),
        ],
    );
    let t = translate(&parse(&code).unwrap()).unwrap();
    let w = &t.wgsl;
    assert!(w.contains("texture_cube<f32>") && w.contains("texture_2d<f32>") && w.contains("texture_3d<f32>"), "{w}");
    assert!(w.contains("textureSample(tex_s1, smp_s1, t1.xyz)"), "{w}");
    assert!(w.contains("a.frag.xy - vec2<f32>(0.5)"), "vPos is the integer pixel position in D3D9: {w}");
    assert!(w.contains("select(-1.0, 1.0, a.front)"), "{w}");
    assert!(w.contains("@builtin(frag_depth)"), "{w}");
    assert_eq!(t.info.color_outputs, vec![0, 1]);
    assert!(t.info.writes_depth && t.info.uses_vpos && t.info.uses_vface);
    assert_eq!(t.info.samplers.len(), 3);
    assert_eq!(t.info.inputs[0].location, Some(2), "texcoord0 -> location 2");
}

#[test]
fn unsupported_constructs_are_reported_not_mistranslated() {
    let lit = prog(PS, &[ins(16, &[dst(0, 0, 15, 0), src(2, 0, ID, 0)])]);
    assert_eq!(translate(&parse(&lit).unwrap()).unwrap_err(), "op:lit");
    let sm2 = prog(0xFFFF0200, &[]);
    assert_eq!(translate(&parse(&sm2).unwrap()).unwrap_err(), "version:2.0");
}

#[test]
fn naga_rejects_broken_wgsl() {
    assert!(naga::front::wgsl::parse_str("fn f( {").is_err());
    let passes = naga::front::wgsl::parse_str("fn f() { var x: f32 = vec4<f32>(); }")
        .is_ok_and(|m| naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&m).is_ok());
    assert!(!passes);
}
