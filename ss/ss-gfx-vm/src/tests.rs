//! One test (or a few) per opcode of the 49 the shipped movies use, then functions, objects, timelines and the host.
use crate::asm::*;
use crate::host::{Arg, Event, Recorder};
use crate::{Vm, run};

fn vm_of(f: &ss_gfx_formats::GfxFile) -> Vm<Recorder> {
    let mut vm = Vm::new(Recorder::default());
    vm.load(f);
    vm
}

fn traces(vm: &Vm<Recorder>) -> Vec<String> {
    vm.host.events.iter().filter_map(|(_, e)| if let Event::Trace(m) = e { Some(m.clone()) } else { None }).collect()
}

fn run_a(a: A) -> Vec<String> {
    let vm = vm_of(&script(&a));
    assert!(vm.diag.is_empty(), "diagnostics: {:?}", vm.diag);
    traces(&vm)
}

/// Result of an expression (left on the stack), as a string.
fn ev(a: A) -> String {
    let t = run_a(a.trace());
    assert_eq!(t.len(), 1);
    t[0].clone()
}

fn bin(x: P, y: P, op: &str) -> String {
    ev(A::new().push(&[x, y]).op(op))
}

fn obj() -> A {
    A::new().push(&[P::I(0), P::S("Object")]).op("NewObject")
}

fn num_array(v: &[f64]) -> A {
    let mut a = A::new();
    for x in v.iter().rev() {
        a = a.n(*x);
    }
    a.n(v.len() as f64).op("InitArray")
}

#[test]
fn push_kinds() {
    assert_eq!(ev(A::new().push(&[P::S("a")])), "a");
    assert_eq!(ev(A::new().push(&[P::I(-7)])), "-7");
    assert_eq!(ev(A::new().push(&[P::D(2.5)])), "2.5");
    assert_eq!(ev(A::new().push(&[P::B(true)])), "true");
    assert_eq!(ev(A::new().push(&[P::Null])), "null");
    assert_eq!(ev(A::new().push(&[P::Undef])), "undefined");
    assert_eq!(ev(A::new().pool(&["zero", "one"]).push(&[P::C(1)])), "one");
}

#[test]
fn pop_and_push_duplicate() {
    assert_eq!(ev(A::new().s("a").s("b").op("Pop")), "a");
    assert_eq!(ev(A::new().s("a").op("PushDuplicate").op("Add2")), "aa");
}

#[test]
fn arithmetic() {
    assert_eq!(bin(P::D(7.0), P::D(2.0), "Subtract"), "5");
    assert_eq!(bin(P::D(7.0), P::D(2.0), "Multiply"), "14");
    assert_eq!(bin(P::D(7.0), P::D(2.0), "Divide"), "3.5");
    assert_eq!(bin(P::D(7.0), P::D(0.0), "Divide"), "Infinity");
    assert_eq!(bin(P::D(-7.0), P::D(3.0), "Modulo"), "-1");
    assert_eq!(bin(P::D(1.0), P::D(2.0), "Add2"), "3");
    assert_eq!(bin(P::S("a"), P::D(2.0), "Add2"), "a2");
    assert_eq!(bin(P::D(1.0), P::S("x"), "Add2"), "1x");
    assert_eq!(bin(P::Undef, P::D(1.0), "Add2"), "NaN");
    assert_eq!(bin(P::B(true), P::D(1.0), "Add2"), "2");
    assert_eq!(ev(A::new().n(4.0).op("Increment")), "5");
    assert_eq!(ev(A::new().n(4.0).op("Decrement")), "3");
}

#[test]
fn bit_operations() {
    assert_eq!(bin(P::D(6.0), P::D(3.0), "BitXor"), "5");
    assert_eq!(bin(P::D(1.0), P::D(4.0), "BitLShift"), "16");
    assert_eq!(bin(P::D(6.0), P::D(3.0), "BitAnd"), "2");
    assert_eq!(bin(P::D(6.0), P::D(3.0), "BitOr"), "7");
}

#[test]
fn comparisons() {
    assert_eq!(bin(P::D(1.0), P::D(2.0), "Less2"), "true");
    assert_eq!(bin(P::D(2.0), P::D(1.0), "Less2"), "false");
    assert_eq!(bin(P::S("a"), P::S("b"), "Less2"), "true");
    assert_eq!(bin(P::S("10"), P::D(9.0), "Less2"), "false", "a string against a number compares numbers");
    assert_eq!(bin(P::D(2.0), P::D(1.0), "Greater"), "true");
    assert_eq!(bin(P::D(1.0), P::D(1.0), "Greater"), "false");
    assert_eq!(bin(P::D(f64::NAN), P::D(1.0), "Less2"), "false");
}

#[test]
fn equality() {
    assert_eq!(bin(P::D(1.0), P::S("1"), "Equals2"), "true");
    assert_eq!(bin(P::Null, P::Undef, "Equals2"), "true");
    assert_eq!(bin(P::B(true), P::D(1.0), "Equals2"), "true");
    assert_eq!(bin(P::S("a"), P::S("b"), "Equals2"), "false");
    assert_eq!(bin(P::Null, P::D(0.0), "Equals2"), "false");
    assert_eq!(bin(P::D(1.0), P::S("1"), "StrictEquals"), "false");
    assert_eq!(bin(P::D(1.0), P::D(1.0), "StrictEquals"), "true");
    assert_eq!(bin(P::Null, P::Undef, "StrictEquals"), "false");
}

#[test]
fn not_and_to_string() {
    assert_eq!(ev(A::new().push(&[P::B(false)]).op("Not")), "true");
    assert_eq!(ev(A::new().s("").op("Not")), "true");
    assert_eq!(ev(A::new().s("false").op("Not")), "false", "non-empty strings are true in SWF 7+");
    assert_eq!(ev(A::new().n(0.0).op("Not")), "true");
    assert_eq!(ev(A::new().n(12.0).op("ToString").s("x").op("Add2")), "12x");
}

#[test]
fn typeof_and_instanceof() {
    assert_eq!(ev(A::new().n(1.0).op("TypeOf")), "number");
    assert_eq!(ev(A::new().var("_root").op("TypeOf")), "movieclip");
    assert_eq!(ev(A::new().var("Math").op("TypeOf")), "object");
    assert_eq!(ev(A::new().var("parseInt").op("TypeOf")), "function");
    let a = A::new().push(&[P::I(0), P::S("Array")]).op("NewObject").var("Array").op("InstanceOf");
    assert_eq!(ev(a), "true");
}

#[test]
fn variables_and_members() {
    assert_eq!(ev(A::new().set_var("x", A::new().n(5.0)).var("x")), "5");
    assert_eq!(ev(A::new().set_var("o", obj()).set_member(A::new().var("o"), "k", A::new().n(9.0)).var("o").member("k")), "9");
    let a = A::new().set_var("o", obj()).set_member(A::new().var("o"), "k", A::new().n(9.0)).var("o").s("k").op("Delete").op("Pop").var("o").member("k");
    assert_eq!(ev(a), "undefined");
    assert_eq!(ev(A::new().var("nope")), "undefined");
}

#[test]
fn dotted_variable_paths() {
    assert_eq!(ev(A::new().set_var("_root.v", A::new().n(3.0)).var("_level0.v")), "3");
}

#[test]
fn registers_and_define_local() {
    assert_eq!(ev(A::new().n(8.0).reg(2).op("Pop").push(&[P::R(2)])), "8");
    let f = A::new().s("v").n(1.0).op("DefineLocal").var("v").op("Return");
    assert_eq!(ev(A::new().func("f", &[], f).call_fn("f", &[])), "1");
    let f = A::new().s("v").op("DefineLocal2").var("v").op("Return");
    assert_eq!(ev(A::new().func("f", &[], f).call_fn("f", &[])), "undefined");
    let f = A::new().s("v").n(1.0).op("DefineLocal");
    assert_eq!(ev(A::new().func("f", &[], f).call_fn("f", &[]).op("Pop").var("v")), "undefined", "a local does not leak into the timeline");
}

#[test]
fn init_array_and_init_object() {
    assert_eq!(ev(num_array(&[10.0, 20.0, 30.0])), "10,20,30");
    assert_eq!(ev(num_array(&[10.0, 20.0, 30.0]).member("length")), "3");
    let o = A::new().s("a").n(1.0).s("b").n(2.0).n(2.0).op("InitObject");
    assert_eq!(ev(o.clone().member("b")), "2");
    assert_eq!(ev(o.member("a")), "1");
}

#[test]
fn functions_return_and_params() {
    let f = A::new().var("a").var("b").op("Subtract").op("Return");
    let a = A::new().func("sub", &["a", "b"], f).call_fn("sub", &[P::D(10.0), P::D(4.0)]);
    assert_eq!(ev(a), "6", "arguments are pushed last first and bound in order");
    assert_eq!(ev(A::new().func("noret", &["a"], A::new().var("a")).call_fn("noret", &[P::D(1.0)])), "undefined");
    assert_eq!(ev(A::new().func("short", &["a", "b"], A::new().var("b").op("Return")).call_fn("short", &[P::D(1.0)])), "undefined");
}

#[test]
fn anonymous_function_is_a_value() {
    let a = A::new().set_var("g", A::new().func("", &[], A::new().n(42.0).op("Return"))).call_fn("g", &[]);
    assert_eq!(ev(a), "42");
}

#[test]
fn function2_registers_and_preloads() {
    let body = A::new().push(&[P::R(2)]).op("Return");
    assert_eq!(ev(A::new().func2("f", &[(2, "x")], 3, 0x0001 | 0x08 | 0x20, body).call_fn("f", &[P::D(7.0)])), "7", "parameter bound to register 2");
    // this (0x01) lands in register 1: called as a method of an object carrying `k`
    let body = A::new().push(&[P::R(1)]).member("k").op("Return");
    let a = A::new()
        .set_var("o", obj())
        .set_member(A::new().var("o"), "k", A::new().n(11.0))
        .set_member(A::new().var("o"), "m", A::new().func2("", &[], 2, 0x01 | 0x08 | 0x20, body))
        .mcall(A::new().var("o"), "m", &[]);
    assert_eq!(ev(a), "11");
    // preload order: this, arguments, super, _root, _parent, _global
    let body = A::new().push(&[P::R(2)]).var("_global").op("StrictEquals").op("Return");
    assert_eq!(ev(A::new().func2("f", &[], 3, 0x40 | 0x100 | 0x08 | 0x20 | 0x02, body).call_fn("f", &[])), "true");
    let body = A::new().push(&[P::R(1)]).op("TypeOf").op("Return");
    assert_eq!(ev(A::new().func2("f", &[], 2, 0x40 | 0x08 | 0x20 | 0x02, body).call_fn("f", &[])), "movieclip");
}

#[test]
fn arguments_object() {
    let body = A::new().var("arguments").member("length").op("Return");
    assert_eq!(ev(A::new().func("f", &[], body).call_fn("f", &[P::D(1.0), P::D(2.0), P::D(3.0)])), "3");
}

#[test]
fn closures_capture_their_scope() {
    // make(n) returns a function that returns n
    let outer = A::new().func("", &[], A::new().var("n").op("Return")).op("Return");
    let a = A::new().set_var("make", A::new().func("", &["n"], outer)).set_var("g", A::new().call_fn("make", &[P::D(5.0)])).call_fn("g", &[]);
    assert_eq!(ev(a), "5");
}

#[test]
fn recursion_with_jumps() {
    // fib(n) = n < 2 ? n : fib(n-1) + fib(n-2)
    let early = A::new().var("n").op("Return");
    let mut body = A::new().var("n").n(2.0).op("Less2").op("Not").jump("If", early.0.len() as i16);
    body.0.extend(early.0);
    for k in [1.0, 2.0] {
        body = body.var("n").n(k).op("Subtract").push(&[P::I(1), P::S("fib")]).op("CallFunction");
    }
    body = body.op("Add2").op("Return");
    assert_eq!(ev(A::new().func("fib", &["n"], body).call_fn("fib", &[P::D(10.0)])), "55");
}

#[test]
fn jump_and_if() {
    let skipped = A::new().s("no").trace();
    let n = skipped.0.len() as i16;
    let mut a = A::new().push(&[P::B(true)]).jump("If", n);
    a.0.extend(skipped.0.clone());
    assert_eq!(run_a(a.s("yes").trace()), ["yes"]);
    let mut b = A::new().push(&[P::B(false)]).jump("If", n);
    b.0.extend(skipped.0.clone());
    assert_eq!(run_a(b), ["no"]);
    let mut c = A::new().jump("Jump", n);
    c.0.extend(skipped.0);
    assert_eq!(run_a(c.s("end").trace()), ["end"]);
}

#[test]
fn new_object_and_call_method() {
    let ctor = A::new().set_member(A::new().var("this"), "x", A::new().var("x"));
    let getter = A::new().var("this").member("x").op("Return");
    let a = A::new()
        .func("Pt", &["x"], ctor)
        .set_member(A::new().var("Pt").member("prototype"), "get", A::new().func("", &[], getter))
        .set_var("p", A::new().push(&[P::D(8.0), P::I(1), P::S("Pt")]).op("NewObject"))
        .mcall(A::new().var("p"), "get", &[]);
    assert_eq!(ev(a), "8");
}

#[test]
fn new_method() {
    let ctor = A::new().set_member(A::new().var("this"), "tag", A::new().n(1.0));
    let a = A::new()
        .set_member(A::new().var("_global"), "K", A::new().func("", &[], ctor))
        .push(&[P::I(0)])
        .var("_global")
        .s("K")
        .op("NewMethod")
        .member("tag");
    assert_eq!(ev(a), "1");
}

#[test]
fn extends_and_super_method() {
    let a_f = A::new().s("A").op("Return");
    let b_f = A::new().mcall(A::new().var("super"), "f", &[]).s("B").op("Add2").op("Return");
    let a = A::new()
        .func("A", &[], A::new())
        .func("B", &[], A::new())
        .set_member(A::new().var("A").member("prototype"), "f", A::new().func("", &[], a_f))
        .var("B")
        .var("A")
        .op("Extends")
        .set_member(A::new().var("B").member("prototype"), "f", A::new().func("", &[], b_f))
        .set_var("b", A::new().push(&[P::I(0), P::S("B")]).op("NewObject"))
        .mcall(A::new().var("b"), "f", &[]);
    assert_eq!(ev(a), "AB");
}

#[test]
fn super_constructor_call() {
    let a_ctor = A::new().set_member(A::new().var("this"), "base", A::new().n(1.0));
    let b_ctor = A::new().push(&[P::I(0), P::S("super")]).op("CallFunction").op("Pop").set_member(A::new().var("this"), "own", A::new().n(2.0));
    let a = A::new()
        .func("A", &[], a_ctor)
        .func("B", &[], b_ctor)
        .var("B")
        .var("A")
        .op("Extends")
        .set_var("b", A::new().push(&[P::I(0), P::S("B")]).op("NewObject"))
        .var("b")
        .member("base")
        .var("b")
        .member("own")
        .op("Add2");
    assert_eq!(ev(a), "3");
}

#[test]
fn builtin_math() {
    let m = |f: &str, args: &[P]| ev(A::new().mcall(A::new().var("Math"), f, args));
    assert_eq!(m("floor", &[P::D(2.7)]), "2");
    assert_eq!(m("ceil", &[P::D(2.1)]), "3");
    assert_eq!(m("round", &[P::D(2.5)]), "3");
    assert_eq!(m("abs", &[P::D(-4.0)]), "4");
    assert_eq!(m("max", &[P::D(5.0), P::D(3.0)]), "5");
    assert_eq!(m("min", &[P::D(5.0), P::D(3.0)]), "3");
    assert_eq!(m("sqrt", &[P::D(9.0)]), "3");
}

#[test]
fn builtin_string_and_array_methods() {
    let s = |m: &str, args: &[P]| ev(A::new().mcall(A::new().s("hello"), m, args));
    assert_eq!(s("toUpperCase", &[]), "HELLO");
    assert_eq!(s("charAt", &[P::D(1.0)]), "e");
    assert_eq!(s("indexOf", &[P::S("l")]), "2");
    assert_eq!(s("substring", &[P::D(1.0), P::D(3.0)]), "el");
    assert_eq!(s("split", &[P::S("l")]), "he,,o");
    assert_eq!(ev(A::new().s("hello").member("length")), "5");
    assert_eq!(ev(A::new().mcall(num_array(&[1.0, 2.0]), "push", &[P::D(3.0)])), "3");
    assert_eq!(ev(A::new().mcall(num_array(&[1.0, 2.0, 3.0]), "join", &[P::S("-")])), "1-2-3");
    assert_eq!(ev(A::new().mcall(num_array(&[1.0, 2.0, 3.0]), "pop", &[])), "3");
}

#[test]
fn number_formatting_in_scripts() {
    assert_eq!(ev(A::new().n(0.1).n(0.2).op("Add2")), "0.3");
    assert_eq!(ev(A::new().n(1.0).n(3.0).op("Divide")), "0.333333333333333");
}

#[test]
fn frame_script_stop_and_loop() {
    let f = movie(&[do_action(&A::new().op("Stop")), show_frame(), do_action(&A::new().s("two").trace()), show_frame()]);
    let mut vm = vm_of(&f);
    for _ in 0..3 {
        vm.tick();
    }
    assert!(traces(&vm).is_empty());
    assert_eq!(vm.current_frame("_root"), Some(1));
    let f = movie(&[do_action(&A::new().s("one").trace()), show_frame(), do_action(&A::new().s("two").trace()), show_frame()]);
    let mut vm = vm_of(&f);
    for _ in 0..3 {
        vm.tick();
    }
    assert_eq!(traces(&vm), ["one", "two", "one", "two"], "a playing timeline loops and replays its scripts");
}

#[test]
fn play_opcode_resumes_a_stopped_timeline() {
    let f = movie(&[do_action(&A::new().op("Stop")), show_frame(), do_action(&A::new().s("two").trace().op("Stop")), show_frame()]);
    let mut vm = vm_of(&f);
    vm.tick();
    assert_eq!(vm.current_frame("_root"), Some(1));
    vm.invoke("_root.play", &[]).unwrap();
    vm.tick();
    assert_eq!(traces(&vm), ["two"]);
}

fn three_frames(first: A) -> ss_gfx_formats::GfxFile {
    movie(&[
        do_action(&first),
        show_frame(),
        frame_label("mid"),
        do_action(&A::new().s("mid").trace().op("Stop")),
        show_frame(),
        do_action(&A::new().s("end").trace().op("Stop")),
        show_frame(),
    ])
}

#[test]
fn goto_frame_goto_label_goto_frame2() {
    assert_eq!(traces(&vm_of(&three_frames(A::new().goto_frame(2)))), ["end"], "GotoFrame is 0-based");
    assert_eq!(traces(&vm_of(&three_frames(A::new().label("mid")))), ["mid"]);
    assert_eq!(traces(&vm_of(&three_frames(A::new().n(3.0).rec("GotoFrame2", &[0])))), ["end"], "GotoFrame2 numbers are 1-based");
    let mut vm = vm_of(&three_frames(A::new().s("mid").rec("GotoFrame2", &[1])));
    assert_eq!(traces(&vm), ["mid"]);
    vm.tick();
    assert_eq!(vm.current_frame("_root"), Some(2), "Stop in the target frame holds it");
}

#[test]
fn goto_and_play_methods() {
    let mut vm = vm_of(&three_frames(A::new().op("Stop")));
    vm.invoke("_root.gotoAndStop", &[Arg::str("mid")]).unwrap();
    assert_eq!(vm.current_frame("_root"), Some(2));
    vm.invoke("_root.gotoAndPlay", &[Arg::Num(3.0)]).unwrap();
    assert_eq!(traces(&vm), ["mid", "end"]);
    assert_eq!(vm.current_frame("_root"), Some(3));
}

#[test]
fn goto_rebuilds_the_display_list() {
    let s = sprite(10, 1, &[show_frame()]);
    let f = movie(&[
        s,
        place(1, Some(10), Some("a"), false),
        do_action(&A::new().op("Stop")),
        show_frame(),
        remove(1),
        show_frame(),
        place(1, Some(10), Some("a"), false),
        show_frame(),
    ]);
    let mut vm = vm_of(&f);
    vm.set_path("a.mark", &Arg::Num(1.0));
    assert_eq!(vm.get_path("a.mark"), Some(Arg::Num(1.0)));
    vm.invoke("_root.gotoAndStop", &[Arg::Num(2.0)]).unwrap();
    assert_eq!(vm.get_path("a"), None, "removed at frame 2");
    vm.invoke("_root.gotoAndStop", &[Arg::Num(3.0)]).unwrap();
    assert_eq!(vm.get_path("a.mark"), None, "a new instance has no state");
    vm.set_path("a.mark", &Arg::Num(3.0));
    vm.invoke("_root.gotoAndStop", &[Arg::Num(1.0)]).unwrap();
    assert_eq!(vm.get_path("a.mark"), Some(Arg::Num(3.0)), "same character at the same depth survives a backward goto");
}

#[test]
fn child_scripts_and_on_enter_frame() {
    let s = sprite(10, 2, &[do_action(&A::new().s("child1").trace()), show_frame(), do_action(&A::new().s("child2").trace().op("Stop")), show_frame()]);
    let root = A::new().set_member(A::new().var("c"), "onEnterFrame", A::new().func("", &[], A::new().s("tick").trace()));
    let f = movie(&[s, place(1, Some(10), Some("c"), false), do_action(&root), show_frame(), show_frame()]);
    let mut vm = vm_of(&f);
    assert_eq!(traces(&vm), ["child1"], "frame 1 of a new clip runs at creation");
    vm.tick();
    assert_eq!(traces(&vm), ["child1", "tick", "child2"]);
    assert_eq!(vm.current_frame("c"), Some(2));
}

#[test]
fn attach_movie_register_class_and_remove() {
    let s = sprite(10, 1, &[show_frame()]);
    let ctor = A::new().set_member(A::new().var("this"), "built", A::new().n(1.0)).s("ctor").trace();
    let init = A::new().func("Widget", &[], ctor).var("Widget").var("MovieClip").op("Extends").var("Widget").s("Widget").n(2.0).var("Object").s("registerClass").op("CallMethod").op("Pop");
    let attach = A::new().mcall(A::new().var("_root"), "attachMovie", &[P::S("Widget"), P::S("w1"), P::D(5.0)]).op("Pop");
    let f = movie(&[s, export(10, "Widget"), init_action(10, &init), do_action(&attach), show_frame()]);
    let mut vm = vm_of(&f);
    assert_eq!(traces(&vm), ["ctor"]);
    assert_eq!(vm.get_path("w1.built"), Some(Arg::Num(1.0)));
    assert_eq!(vm.get_path("w1._name"), Some(Arg::str("w1")));
    vm.invoke("w1.removeMovieClip", &[]).unwrap();
    assert_eq!(vm.get_path("w1"), None);
    assert!(vm.diag.is_empty(), "{:?}", vm.diag);
}

#[test]
fn clip_properties_and_set_property() {
    let s = sprite(10, 1, &[show_frame()]);
    let a = A::new().var("c").n(0.0).n(25.0).op("SetProperty").var("c").n(0.0).op("GetProperty");
    let f = movie(&[s, place(1, Some(10), Some("c"), false), do_action(&a.trace()), show_frame()]);
    let vm = vm_of(&f);
    assert_eq!(traces(&vm), ["25"]);
    assert_eq!(vm.get_path("c._x"), Some(Arg::Num(25.0)));
    // NaN assigned to a position is ignored, like Flash
    let mut vm = vm;
    vm.set_path("c._x", &Arg::Num(f64::NAN));
    assert_eq!(vm.get_path("c._x"), Some(Arg::Num(25.0)));
}

#[test]
fn get_time_and_trace() {
    let vm = vm_of(&script(&A::new().op("GetTime").trace()));
    assert_eq!(traces(&vm), ["0"]);
    let mut vm = vm_of(&movie(&[do_action(&A::new().op("GetTime").trace()), show_frame(), show_frame()]));
    vm.tick();
    vm.tick();
    assert_eq!(traces(&vm), ["0", "66"], "30 fps: two ticks are 66.7 ms");
}

#[test]
fn fscommand_via_geturl_and_geturl2() {
    let a = A::new().geturl("FSCommand:TransInFinished", "").geturl("FSCommand:PlaySound", "Menu/Menu/Win").s("FSCommand:Intro_Done").s("x").rec("GetURL2", &[0]).geturl("http://x/y", "_blank");
    let r = run(&script(&a), 0);
    let lines: Vec<String> = r.events.iter().map(|(_, e)| e.line()).collect();
    assert_eq!(
        lines,
        ["fscommand TransInFinished \"\"", "playsound Menu/Menu/Win", "fscommand Intro_Done \"x\"", "geturl \"http://x/y\" \"_blank\""]
    );
    let a = A::new().call_fn("fscommand", &[P::S("Cmd"), P::S("arg")]).op("Pop");
    assert_eq!(run(&script(&a), 0).events[0].1.line(), "fscommand Cmd \"arg\"");
}

#[test]
fn engine_calls_a_movie_function_by_name() {
    let body = A::new().var("a").var("b").op("Add2").op("Return");
    let f = script(&A::new().func("Sum", &["a", "b"], body));
    let mut vm = vm_of(&f);
    assert_eq!(vm.invoke("Sum", &[Arg::Num(2.0), Arg::Num(3.0)]).unwrap(), Arg::Num(5.0));
    assert_eq!(vm.invoke("_root.Sum", &[Arg::str("a"), Arg::Bool(true)]).unwrap(), Arg::str("atrue"));
    assert_eq!(vm.invoke("_level0.Sum", &[Arg::Num(1.0), Arg::Num(1.0)]).unwrap(), Arg::Num(2.0));
    assert!(vm.invoke("Missing", &[]).is_err());
}

#[test]
fn unresolved_functions_go_to_the_host() {
    let r = run(&script(&A::new().call_fn("Engine", &[P::D(1.0), P::S("s")]).op("Pop")), 0);
    assert_eq!(r.events[0].1.line(), "external Engine(Num(1.0), Str(\"s\"))");
}

#[test]
fn key_listeners_receive_key_events() {
    let on_down = A::new().mcall(A::new().var("Key"), "getCode", &[]).trace();
    let a = A::new()
        .set_var("l", obj())
        .set_member(A::new().var("l"), "onKeyDown", A::new().func("", &[], on_down))
        .var("l")
        .n(1.0)
        .var("Key")
        .s("addListener")
        .op("CallMethod")
        .op("Pop");
    let mut vm = vm_of(&script(&a));
    vm.key_event(true, 37, 0);
    assert_eq!(traces(&vm), ["37"]);
}
#[test]
fn unsupported_opcode_aborts_only_that_script() {
    let vm = vm_of(&movie(&[do_action(&A::new().op("Throw")), show_frame(), do_action(&A::new().s("later").trace()), show_frame()]));
    assert!(vm.diag.iter().any(|d| d.contains("unsupported opcode")));
}

#[test]
fn runaway_loop_is_cut() {
    let vm = vm_of(&script(&A::new().jump("Jump", -5)));
    assert!(vm.diag.iter().any(|d| d.contains("step budget")), "{:?}", vm.diag);
}

#[test]
fn stop_then_play_opcodes() {
    let f = movie(&[do_action(&A::new().op("Stop").op("Play")), show_frame(), do_action(&A::new().s("two").trace()), show_frame()]);
    let mut vm = vm_of(&f);
    vm.tick();
    assert_eq!(traces(&vm), ["two"]);
}

#[test]
fn gfx_extensions_define_gfx_version() {
    let on = A::new().set_member(A::new().var("_global"), "gfxExtensions", A::new().push(&[P::B(true)])).var("_global").member("gfxVersion");
    assert_eq!(ev(on), "2.2.64");
    assert_eq!(ev(A::new().var("_global").member("gfxVersion")), "undefined", "off until the movie turns the extensions on");
    let off = A::new()
        .set_member(A::new().var("_global"), "gfxExtensions", A::new().push(&[P::B(true)]))
        .set_member(A::new().var("_global"), "gfxExtensions", A::new().push(&[P::B(false)]))
        .var("_global")
        .member("gfxVersion");
    assert_eq!(ev(off), "undefined");
}

#[test]
fn no_advance_and_no_invisible_advance_need_the_extensions() {
    let child = sprite(10, 2, &[show_frame(), show_frame()]);
    let flags = |ext: bool| {
        A::new()
            .set_member(A::new().var("_global"), "gfxExtensions", A::new().push(&[P::B(ext)]))
            .set_member(A::new().var("_global"), "noInvisibleAdvance", A::new().push(&[P::B(true)]))
            .set_member(A::new().var("a"), "_visible", A::new().push(&[P::B(false)]))
            .set_member(A::new().var("b"), "noAdvance", A::new().push(&[P::B(true)]))
    };
    let build = |ext: bool| {
        movie(&[child.clone(), place(1, Some(10), Some("a"), false), place(2, Some(10), Some("b"), false), place(3, Some(10), Some("c"), false), do_action(&flags(ext)), show_frame(), show_frame()])
    };
    let mut vm = vm_of(&build(true));
    vm.tick();
    assert_eq!((vm.current_frame("a"), vm.current_frame("b"), vm.current_frame("c")), (Some(1), Some(1), Some(2)));
    let mut vm = vm_of(&build(false));
    vm.tick();
    assert_eq!((vm.current_frame("a"), vm.current_frame("b"), vm.current_frame("c")), (Some(2), Some(2), Some(2)), "ignored without gfxExtensions");
}
