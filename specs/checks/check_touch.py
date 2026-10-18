"""SPEC touch-1: the virtual controller (docs/18 section 8.7) feeds the unchanged Xbox 360 table.

Every virtual control must end on an action bound in XBOX360_PAD of input.rs (itself equal to the exe table, check_input.py);
the logic crate part stays pure (no I/O, no unsafe) and the web glue stays in ss-web.
"""
import os
import re

from common import ROOT, check, done

rd = lambda p: open(os.path.join(ROOT, p)).read()
inp, touch, lib = rd("ss/ss-engine/src/input.rs"), rd("ss/ss-engine/src/touch.rs"), rd("ss/ss-engine/src/lib.rs")
src = touch.split("#[cfg(test)]")[0]

KIND = {"Button": 0, "Axis": 1, "Hat": 2}
rows = [(int(a), KIND[k], int(t)) for a, k, t, _ in re.findall(r"b\((\d+), (\w+), (\d+), (\d+)\)", inp)]
bits = {n: i for i, n in enumerate(re.findall(r"pub const (\w+): u32 = 1(?: << \d+)?;", inp.split("pub mod button")[1].split("}")[0]))}
acts = {n: int(v) for n, v in re.findall(r"pub const (\w+): u8 = (\d+);", inp)}

check("lib.rs forbids unsafe and exports the touch module", lib.startswith("#![forbid(unsafe_code)]") and "mod touch;" in lib and "pub use touch::*;" in lib)
check("touch.rs does no I/O and touches no browser or clock API",
      not re.search(r"std::(fs|net|thread|time|env)|Instant|SystemTime|web_sys|wasm_bindgen|unsafe", src))

btn = re.findall(r"Control::Button\(button::(\w+)\)", src)
check("virtual buttons: A B X Y LB RB BACK START (face, shoulders, menu)", sorted(set(btn)) == sorted("A B X Y LB RB BACK START".split()), f"{sorted(set(btn))}")
for n in sorted(set(btn)):
    hit = [a for a, k, t in rows if k == 0 and t == bits[n]]
    check(f"button {n} (DirectInput bit {bits[n]}) is bound in XBOX360_PAD", bool(hit), f"actions {hit}")
tr = set(re.findall(r"Control::Trigger\(PadAxis::(\w+)\)", src))
check("two triggers: LeftTrigger and RightTrigger", tr == {"LeftTrigger", "RightTrigger"}, f"{tr}")
# to_di: lZ = left - right, token 4 = lZ positive half (left trigger), token 5 = negative half (right trigger)
row = {a: (k, t) for a, k, t in rows}
check("left trigger -> action BRAKE (axis token 4), right trigger -> THROTTLE (token 5)",
      row[acts["BRAKE"]] == (1, 4) and row[acts["THROTTLE"]] == (1, 5))
check("left stick X -> STEER_LEFT / STEER_RIGHT (axis tokens 1 / 0 = lX negative / positive half)",
      row[acts["STEER_LEFT"]] == (1, 1) and row[acts["STEER_RIGHT"]] == (1, 0))
check("look-back control drives the right stick down -> LOOK_BACK (token 8 = lRy positive half, DirectInput Y down)",
      row[acts["LOOK_BACK"]] == (1, 8) and "PadAxis::RightY" in src and "Control::LookBack" in src)
check("no software dead zone in the touch path (the original has none)", "dead_zone" not in src and "DEAD_ZONE" not in src)

d18 = rd("docs/18-rust-skeleton.md")
s87 = d18.split("### 8.7")[1].split("\n## ")[0] if "### 8.7" in d18 else ""
check("docs/18 has section 8.7 Virtual controller with the three tags", "Virtual controller" in s87.split("\n")[0] and all(t in s87 for t in ("[obs]", "[inf]", "[?]")))
check("section 8.7 cites the action ids of the exe table (41, 42, 43, 44, 56) and decision C7",
      all(re.search(rf"\b{a}\b", s87) for a in (41, 42, 43, 44, 56)) and "C7" in s87 and "C8" in s87)
d8 = d18.split("### 8.1")[1].split("### 8.2")[0]
check("section 8.1 (exe table) documents the same ids: actions 41, 42, 43, 44 and 55..58", "41, 42, 43, 44" in d8 and "55..58" in d8)

web = rd("ss/ss-web/src/lib.rs") + rd("ss/ss-web/src/touch.rs")
check("web glue lives in ss-web, calls TouchPad and pushes into an EventInput", "TouchPad" in web and "EventInput" in web and "pointerdown" in web)
check("ss-web Cargo.toml adds no crate, only web-sys features", re.findall(r"^([\w-]+)(?:\.workspace)? = ", rd("ss/ss-web/Cargo.toml").split("[dependencies]")[1], re.M)
      == ["ss-engine", "ss-render", "ss-display", "ss-game", "ss-pad", "ss-sandbox", "ss-assets", "ss-audio", "ss-settings", "ss-frontend", "ssark", "wgpu", "js-sys", "wasm-bindgen", "wasm-bindgen-futures", "web-sys"])
check("registry: C8 present", "| C8 |" in rd("docs/21-decision-registry.md"))
done()
