"""SPEC s28-ai-target-speed-1: the destination speed of the exe's AI cars is the follower's, unscaled (docs/44 section 6c), task S28.

Claims:
  1. Exe: the pedals `0x524710` read `record+0x14` and are the only consumer of it in the control step; `0x522510` stores slot 12 of the action into `record+0x14`;
     slot 12 of `cFollowCloseRacingLine` is `0x5204c0` (entry 4 x the ideal-speed curve `0xd7278c`); the difficulty block's speed-multiplier curve (`block+0x104`) is
     passed to the evaluator `0x579220` at two call sites only (`0x4beb28`, `0x4befdd`), both in the functions that store `veh+0x548`.
  2. Exe: the action manager `0xabdd50` keeps the first action strictly above -1 and every earlier one; the priorities (vtable slot 6) of FollowClose, HoldFormation and
     Drift have the values of `ss-ai/src/actions.rs`; the drift global `0xd72640` has one writer (`0x786c1d`).
  3. Golden: `specs/data/ai-golden-target.tsv` (120 `chain` + 120 `select` rows) is what `tools/vehicle/emu.py` produces from the exe bytes now.
  4. Source: `ss-ai` replays the file bit for bit; `AiOptions::exe_target_speed` is off by default and is the only switch of the target scaling; crates forbid unsafe
     code; `ss-ai` and `ss-sandbox` build for wasm32.
  5. Measured: nem_downtown AI-only race, scaling kept and `AI_EXE_TARGET=1`, equal to the figures of docs/44 section 6c.
  6. Docs and annex.
"""
import os
import re
import struct
import subprocess

from common import GAME, ROOT, check, done

rd = lambda p: open(os.path.join(ROOT, p)).read()
exe_path = GAME + "/SplitSecond.exe"
if os.path.exists(exe_path):
    exe = open(exe_path, "rb").read()
    at = lambda va, n: exe[va - 0x400000:va - 0x400000 + n].hex()
    word = lambda va: struct.unpack_from("<I", exe, va - 0x400000)[0]
    check("0x5204c0: entry 0xd72808 speed (+0x40) x curve 0xd7278c evaluated at car+0x1618 by 0x579220, ret 0xc",
          at(0x5204C0, 48) == "51a10828d7008d0480d944c140518b4c2414d95c2404d98118160000b98c27d700d91c24e8378d0500d80c2459c20c00")
    check("0x522510 stores the result of virtual slot 12 (+0x30) at record+0x14",
          at(0x522655, 10) == "8b068b5030ffd2d95f14")
    check("0x524710 reads record+0x14 (fld [edx+0x14]) and compares it with car+0x160c; 0x524ac0 calls it between the steering demand and the PI step",
          at(0x524738, 3) == "d94214" and at(0x524744, 8) == "f30f10820c160000" and at(0x524B2E, 5) == "e8ddfbffff" and at(0x524AF8, 5) == "e8e3f8ffff")
    scan = [(lo, hi) for lo, hi in ((0x5243E0, 0x524710), (0x524870, 0x524D00))]
    reads = []
    for lo, hi in scan:
        code = exe[lo - 0x400000:hi - 0x400000]
        reads += [lo + m.start() for m in re.finditer(rb"\xd9[\x40-\x47]\x14|\xd9[\x80-\x87]\xf8\x15\x00\x00|\xd9[\x80-\x87]\x0c\x16\x00\x00|\xf3\x0f\x10[\x40-\x7f]\x14|\xf3\x0f\x10[\x80-\xbf]\xf8\x15\x00\x00|\xf3\x0f\x10[\x80-\xbf]\x0c\x16\x00\x00", code)]
    check("no read of record+0x14, car+0x15f8 or car+0x160c in 0x5243e0, 0x524870 or 0x524ac0 (the bytes of the loads are absent)", not reads, [hex(r) for r in reads])
    txt = exe[0x1000:0x1000 + 0x799F91]
    sites = [0x401000 + m.start() for m in re.finditer(rb"\xe8", txt) if m.start() + 5 <= len(txt) and 0x401000 + m.start() + 5 + struct.unpack_from("<i", txt, m.start() + 1)[0] == 0x579220]
    block = [hex(s) for s in sites if re.search(rb"(\x81[\xc0-\xc7]|\x8d[\x80-\xbf])\x04\x01\x00\x00", txt[s - 0x401000 - 48:s - 0x401000])]
    check("the evaluator 0x579220 has 95 call sites and only two follow an add / lea of +0x104 (the block curve): 0x4beb28 and 0x4befdd", len(sites) == 95 and block == ["0x4beb28", "0x4befdd"], (len(sites), block))
    check("both sites store their result as veh+0x548 (movss [ebp+0x48] after the 0x500 offset in 0x4be250; the 0x548 store of 0x4bee50 is the F23 golden)",
          at(0x4BEB22, 12) == "81c104010000e8f3a60b00d9" and at(0x4BEB83, 12) == "f30f10442418f30f1145488b" and at(0x4BEFD4, 10) == "8d8804010000d91c24e8" and at(0x4BF017, 16) == "8b442414f30f10442428f30f11804805")
    check("vtable slot 12 / 6: FollowClose 0x5204c0 / 0x52be00, Drift 0x51ed50 / 0x51f2c0, HoldFormation 0x52a430 / 0x52a3b0",
          [word(0xBC17B4 + 24), word(0xBC17B4 + 48), word(0xBC1824 + 24), word(0xBC1824 + 48), word(0xBC426C + 24), word(0xBC426C + 48)] == [0x52BE00, 0x5204C0, 0x51F2C0, 0x51ED50, 0x52A3B0, 0x52A430])
    check("priority constants: 0.0 / 1.0 / 0.1 / 0.9 at 0xc6020c.., TurnAround 0.5 at 0xba0ec4, start value 0 - 1 in 0xabdd50, strict 'jbe' skip",
          [word(0xC6020C), word(0xC60210), word(0xC60214), word(0xC60218), word(0xBA0EC4)] == [0, 0x3F800000, 0x3DCCCCCD, 0x3F666666, 0x3F000000]
          and at(0xABDD50, 20) == "83ec0cf30f10050c02c600f30f5c05200bba0053" and at(0xABDDA6, 6) == "dff1ddd87610")
    check("FollowClose priority 0x52be00 loads 0xc60214; HoldFormation 0x52a3b0 tests 0xd728a0 and car+0x1684; Drift 0x51f2c0 tests 0xd72640 first",
          at(0x52BE00, 8) == "d9051402c600c204" and at(0x52A3B0, 12) == "803da028d7000075168b4424" and at(0x51F2C3, 7) == "803d4026d70000")
    check("0xd72640 has one writer, 0x786c1d (byte from +0x49 of an event record); the context update calls 0xa469d0 (action manager) at 0x52881a",
          at(0x786C1D, 6) == "88154026d700" and at(0x52881A, 5) == "e8b1e15100" and len(re.findall(rb"\x40\x26\xd7\x00", exe[0x1000:0x1000 + 0x799F91])) == 2)
    check("0x4be250 is called at 0x4bf13b after the loop store of 0x4bee50 (0x4bf021); its mode-3 and drone tweaks are MGF/nemdrones/speedmultiplier (0xd11b54) and Enable drone match speed (0xd11b5c)",
          at(0x4BF13B, 5) == "e810f1ffff" and at(0x4BF021, 8) == "f30f118048050000" and at(0xB6DFE2, 10) == "68541bd10068d07dbb00"
          and exe[0xBB7DD0 - 0x400000:].startswith(b"MGF/nemdrones/speedmultiplier\0") and exe[0xBB7DF0 - 0x400000:].startswith(b"MGF/nemdrones/Enable drone match speed with nearest truck\0") and at(0xB6E000, 5) == "685c1bd100")
    stores = [hex(0x401000 + m.start()) for m in re.finditer(rb"\xd9[\x98-\x9f]\x0c\x16\x00\x00|\xf3\x0f\x11[\x80-\xbf]\x0c\x16\x00\x00|\x89[\x80-\xbf]\x0c\x16\x00\x00", exe[0x1000:0x1000 + 0x799F91])]
    check("car+0x160c (the speed limit of the pedals) has three stores in the AI record fillers (0x4bdc11, 0x4be36b, 0x4bee16) and two in an unrelated object (0x824d4f, 0x824fb9)",
          stores == ["0x4bdc11", "0x4be36b", "0x4bee16", "0x824d4f", "0x824fb9"], stores)
    text = exe[0x1000:0x1000 + 0x799F91]
    readers = [hex(0x401000 + m.start()) for g_ in (b"\x74\x88\xd5\x00", b"\x7c\x88\xd5\x00") for m in re.finditer(re.escape(g_), text) if text[m.start() - 1:m.start()] != b"\x68"]
    check("the DrivingAI Min / Max speed globals 0xd58874 / 0xd5887c have one reader each (the displacement bytes outside the registering push), both inside 0xa46f50, which is slot 13 of the FollowClose vtable",
          word(0xBC17B4 + 52) == 0xA46F50 and len(readers) == 2 and all(0xA46F50 <= int(r, 16) < 0xA47020 for r in readers), readers)
    g = subprocess.run(["python3", "tools/ai/golden_target.py", "check"], cwd=ROOT, capture_output=True, text=True)
    check("golden file equals what the interpreter produces from the exe now", g.returncode == 0, (g.stdout + g.stderr)[-200:].replace("\n", " "))
else:
    print("SKIP game folder absent (claims 1, 2 and the regeneration of 3)")

gold = rd("specs/data/ai-golden-target.tsv").splitlines()
check("golden rows: 120 chain and 120 select", (sum(l.startswith("chain ") for l in gold), sum(l.startswith("select ") for l in gold)) == (120, 120))
sel = [l for l in gold if l.startswith("select ")]
picks = {int(re.search(r"ipick=([0-9a-f]{8})", l).group(1), 16) for l in sel}
check("select rows cover pick 0 to 3 and lists of one to five actions", {0, 1, 2, 3} <= picks and {int(re.search(r"icount=([0-9a-f]{8})", l).group(1), 16) for l in sel} == {1, 2, 3, 4, 5})

ai, sb, ts = rd("ss/ss-sandbox/src/ai.rs"), rd("ss/ss-ai/src/actions.rs"), rd("ss/ss-ai/tests/target_speed.rs")
check("AiOptions::exe_target_speed defaults to false and is the only switch of the destination-speed scaling in the sandbox",
      "keep_lane_m: 200.0, exe_target_speed: false, cars: Vec::new() }" in ai and ai.count("speed_multiplier_at") == 1 and "if sh.exe_target_speed { t.speed } else { t.speed * sh.setting.speed_multiplier_at(self.skill) }" in ai)
check("ss-ai actions.rs transcribes 0xabdd50 and the three priorities; the test compares both golden families", all(a in sb for a in ("0xabdd50", "0x52be00", "0x52a3b0", "0x51f2c0")) and "ai-golden-target.tsv" in ts and "action_arbitration" in ts)
check("ss-ai and ss-sandbox forbid unsafe code", all("#![forbid(unsafe_code)]" in rd(f"ss/{c}/src/lib.rs") for c in ("ss-ai", "ss-sandbox")))

env = dict(os.environ, CARGO_BUILD_JOBS="3")
cargo = lambda *a, **k: subprocess.run(["nice", "cargo", *a], cwd=ROOT + "/ss", env=dict(env, **k.get("env", {})), capture_output=True, text=True)
r = cargo("test", "-q", "--release", "-p", "ss-ai", "--test", "target_speed")
check("cargo test -p ss-ai --test target_speed passes (2 tests)", r.returncode == 0 and "2 passed" in r.stdout, (r.stdout + r.stderr)[-200:].replace("\n", " "))
for crate in ("ss-ai", "ss-sandbox"):
    r = cargo("check", "-q", "--target", "wasm32-unknown-unknown", "-p", crate)
    check(f"{crate} builds for wasm32-unknown-unknown", r.returncode == 0, r.stderr[-200:].replace("\n", " "))

d44 = rd("docs/44-ai-drivers.md")
sec = d44.split("## 6c. S28")[1].split("\n## ")[0] if "## 6c. S28" in d44 else ""
figures = {"nem_downtown": (("51.4 / 59.9", "0"), ("47.7 / 66.0", "1"))}
if os.path.isdir(os.path.join(ROOT, "out/resident")):
    def probe(extra):
        r = cargo("test", "-q", "--release", "-p", "ss-sandbox", "--test", "ai", "probe", "--", "--ignored", "--nocapture", env=dict(AI_LEVEL="nem_downtown", AI_SUB="a", **extra))
        g = lambda k: (re.search(r"\.%s=(\S+)" % k, r.stdout) or [None, None])[1]
        return f"{g('first_s')} / {g('last_s')}", g("respawns")
    kept, exe_t = probe({}), probe({"AI_EXE_TARGET": "1"})
    check("nem_downtown AI-only race: scaling kept 51.4 / 59.9 s with 0 respawns, exe_target_speed 47.7 / 66.0 s with 1", (kept, exe_t) == figures["nem_downtown"], (kept, exe_t))
else:
    print("SKIP out/resident absent (claim 5)")
check("docs/44 section 6c: six levels measured, golden counts, the [obs] address chain, no first person",
      all(f"| {lv} |" in sec for lv in ("graveyard", "docks", "nem_downtown", "nem_training", "downtown", "airport_test_03")) and "120 `chain` rows" in sec and "120 `select` rows" in sec
      and "0x5204c0" in sec and "0xabdd50" in sec and not re.search(r"\b(I|we|my|our)\b", sec))
check("docs/44 sections 4 and 6b point to 6c", "(section 6c) and `AiOptions::exe_target_speed` removes it" in d44 and "which section 6c decodes" in d44)
check("the annex lists this check", "check_s28_ai_target_speed.py" in rd("docs/review/17-annexes.md"))
done()
