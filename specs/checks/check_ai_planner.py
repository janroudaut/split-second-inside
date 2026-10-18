"""SPEC ai-planner: the AI route planner and car locator of the exe (docs/44 section 2), transcribed in `ss-ai` (planner.rs, locate.rs) and replayed
bit for bit against the interpreter run on the executable bytes.

Claims:
  1. Two planner classes derive from `DrivingAI::cRoutePlanner` (vtable 0xc515f4): `SSAI::cRoutePlanner` (0xbc4e3c, racers) and the Nemesis truck planner
     (0xbc478c); both hold the update 0x52dd90 in slot 11, only the base class's own vtable holds 0xa47f10 (so 0xa47f10, 0xa1a860 are the base
     update and its search, not the locator of the racers: the racers use 0x52dd90 and the search 0xa1aab0); the slots used are listed below.
  2. Constants the Rust code carries: planner look-ahead 100 m (0xbc3c84), route capacity 8 (the `cmp [ebp], 8` of 0xa48af0), 16 hypotheses (0xa48eb5), the
     generator (seed 0x75bcd15, multiplier 0x1df5e0d, modulus 2^30 in 0x576500/0x576540), weight constants, search radius 10 / vertical gap 1.5 / section
     test 0.01, hypothesis tolerance 2.0 (squared metric), the 15 m fork-flag test.
  3. Data facts the planner relies on: word 0 of the section extra is 1.0 in all 344 sections, word 0 of the node extra is 0 in all 3,954 nodes, byte +0xe of
     the section extra is 0 everywhere, the route reset 0x49d350 writes the `.nis` flag into word 0 of the section extra, 0x49d260 writes 1.0 / 0.0 and sets
     byte +0xe, and the car record fill 0x4bd900 stores the global generator 0xd11b64 at car+0x58 and zero at car+0x15f0 (no crowd).
  4. The interpreter run reproduces the golden files: specs/data/ai-golden-locate.tsv (0xa1cd30, 0xa1aab0, 0xa1a1a0, 0x528570: 1,200 rows) and
     specs/data/ai-golden-planner.tsv (the whole planner update 0x52dcc0 with its Init: 15 runs, 7,500 updates on 5 tracks).
  5. The Rust tests (`ss-sandbox/tests/lane.rs`) reproduce every output bit for bit, with the counts below; ss-ai builds for wasm32.
"""
import os
import re
import struct
import subprocess
import sys

from common import ROOT, check, done
import levelark as la

sys.path.insert(0, os.path.join(ROOT, "tools/vehicle"))
import disasm  # noqa: E402

rd = lambda p: open(os.path.join(ROOT, p)).read()

if disasm.exe_present():
    d = disasm.load()
    u32 = lambda a: disasm.u32(d, a)
    f32 = lambda a: disasm.f32(d, a)

    def text(a, b):
        return "\n".join("%s %s" % (i.mnemonic, i.op_str) for i in disasm.disasm(d, a, b))

    ssai = [u32(0xBC4E3C + 4 * i) for i in range(15)]
    truck = [u32(0xBC478C + 4 * i) for i in range(15)]
    base = [u32(0xC515F4 + 4 * i) for i in range(15)]
    check("SSAI::cRoutePlanner vtable 0xbc4e3c: slot 1 init 0xa494a0, 2 update 0x52dcc0, 4 weight 0x52e5b0, 5 select 0xa48f70, 6 next 0xa489b0, 8 query 0x52db90, 9 post 0xa491b0, 10 0xa493e0, 11 0x52dd90, 12 0x52e170, 13 0x52e370, 14 0x52dc80",
          [ssai[i] for i in (1, 2, 4, 5, 6, 8, 9, 10, 11, 12, 13, 14)] == [0xA494A0, 0x52DCC0, 0x52E5B0, 0xA48F70, 0xA489B0, 0x52DB90, 0xA491B0, 0xA493E0, 0x52DD90, 0x52E170, 0x52E370, 0x52DC80],
          [hex(x) for x in ssai])
    check("the Nemesis truck planner vtable 0xbc478c also holds 0x52dd90 in slot 11 and the base weight 0x52bc30 in slot 4", truck[11] == 0x52DD90 and truck[4] == 0x52BC30, [hex(x) for x in truck])
    check("the base class vtable 0xc515f4 holds 0xa47f10 in slot 11 and 0xa47ec0 in slot 14; no other vtable word holds 0xa47f10",
          base[11] == 0xA47F10 and base[14] == 0xA47EC0 and [m.start() for m in re.finditer(struct.pack("<I", 0xA47F10), d[0x79B000:0x8F5000 + 0x70000])] != [] and len([m for m in re.finditer(re.escape(struct.pack("<I", 0xA47F10)), d)]) == 1)
    check("the SSAI constructor 0x52db50 stores the vtable 0xbc4e3c and the look-ahead 0xbc3c84 = 100.0 at +0x74; the base constructor 0xa48e70 stores 16 at +0x68 and the generator 0x75bcd15 / 0x1df5e0d at +0x80 / +0x84",
          f32(0xBC3C84) == 100.0 and u32(0xA48EF0) == 0x75BCD15 and u32(0xA48EFA) == 0x1DF5E0D and "0xbc4e3c" in text(0x52DB50, 0x52DB90) and "[0xbc3c84]" in text(0x52DB50, 0x52DB90) and "dword ptr [esi + 0x68], 0x10" in text(0xA48EB5, 0xA48EC0))
    check("route capacity 8 in 0xa48af0 (cmp [ebp], 8), the fork flag test `cmp byte [ecx + 0xd], 1` (more than one next section)", "cmp dword ptr [ebp], 8" in text(0xA48AF0, 0xA48B91) and "cmp byte ptr [ecx + 0xd], 1" in text(0xA48AF0, 0xA48B91))
    rng = text(0x576500, 0x57653B) + text(0x576540, 0x576594)
    check("generator 0x576500 / 0x576540: 15-bit halves, mask 0x3fffffff, +1, scaled by 0xbd3384 = 2^-30", "0xf" in rng and "0x3fffffff" in rng and f32(0xBD3384) == 2.0 ** -30 and u32(0xBD335C) == 0x40000000)
    consts = {0xC516D8: 1e-4, 0xBC4E7C: 1.0001, 0xBAAA08: -1e-4, 0xD17FF8: 10.0, 0xD18000: 2.5, 0xD18008: 1.0, 0xD18010: 0.75, 0xD18018: 0.2, 0xC5156C: 2.0, 0xC51558: 1e-6, 0xD58998: 15.0, 0xBC4E78: 2.0, 0xC38CB8: 1e-5, 0xBC07AC: 0.01, 0xC3276C: 1.5, 0xBC1BBC: 10.0, 0xBC4E30: -1000.0}
    bad = {hex(a): f32(a) for a, v in consts.items() if abs(f32(a) - v) > abs(v) * 1e-3}
    check("constants of the weight, fork choice, search and hypotheses (17 floats)", not bad, bad)
    w = text(0x52E5B0, 0x52E8D3)
    check("weight 0x52e5b0: extra bytes +0xc / +0xe / +0xf, the random draw through 0x576540 (twice at most), the crowd call 0x52e0b0, the acos helper 0x757e40",
          all(x in w for x in ("[eax + 0xc]", "[eax + 0xe]", "[eax + 0xf]", "call 0x52e0b0", "call 0x757e40")) and w.count("call 0x576540") == 2)
    nis = text(0x49D350, 0x49D42F)
    check("route reset 0x49d350: word 0 of the section extra := 1.0, then the .nis flag (+0x48 of a 0x4c-byte entry) as 1.0 or 0.0", "0xba0b20" in nis and "[ecx + edi + 0x48], 0" in nis and "imul" not in nis and "add edi, 0x4c" in nis)
    op = text(0x49D260, 0x49D346)
    check("route open/close 0x49d260 (by CRC): word 0 := 1.0 or 0.0 and byte +0xe := 1", "movss dword ptr [edi], xmm0" in op and "mov byte ptr [edi + 0xe], 1" in op)
    fill = text(0x4BD900, 0x4BDE00)
    check("car record fill 0x4bd900: car+0x58 = 0xd11b64 (the global generator), car+0x15f0 = 0 (no crowd), car+0x160c from the report +0xf54", "dword ptr [esi + 0x58], 0xd11b64" in fill and "byte ptr [esi + 0x15f0], 0" in fill and "[esi + 0x160c]" in fill)
    check("the report field +0xf54 is the first float of the high-speed settings (default 100 mph)", "dword ptr [esi + 0xf54]" in text(0x8C2F46, 0x8C2F5A))
else:
    print("SKIP executable absent (exe claims)")

if not la.present():
    print("SKIP game folder absent (data claims and golden vectors)")
    done()
    sys.exit(0)

# ---------------------------------------------------------------- 3. data facts
LEVELS = (("airport_test_03", "a"), ("docks", "abc"), ("downtown", "abc"), ("end_sequence", "a"), ("graveyard", "ab"), ("nem_downtown", "a"), ("nem_graveyard", "ab"), ("nem_storm", "a"), ("nem_training", "a"), ("nem_warehouse", "a"), ("powerplant", "ab"))
secs = nodes = 0
w0_ok = n0_ok = b2_zero = True
flagged = {0: 0, 1: 0, 3: 0}
for lv, subs in LEVELS:
    ark = la.level_arks(lv)["main"]
    for s in subs:
        lip = ark.get(f"event/racing/tracklogic/{s}/track.lip")
        n, l, c = struct.unpack_from("<3I", lip, 24)
        ex = 0x24 + n * 0x50 + l * 0x100 + c * 0x34
        for i in range(n):
            n0_ok &= struct.unpack_from("<I", lip, ex + 0x30 * i)[0] == 0
        sx = ex + n * 0x30 + l * 8
        for i in range(c):
            w, b = struct.unpack_from("<I4B", lip, sx + 16 * i)[0], struct.unpack_from("<4B", lip, sx + 16 * i + 12)
            w0_ok &= w == 0x3F800000
            b2_zero &= b[2] == 0
            for k in (0, 1, 3):
                flagged[k] += b[k] != 0
        secs += c
        nodes += n
check("word 0 of the section extra is 1.0 in all 344 sections, word 0 of the node extra is 0 in all 3,954 nodes, byte +0xe is 0 everywhere", secs == 344 and nodes == 3954 and w0_ok and n0_ok and b2_zero, (secs, nodes))
check("section flags: byte +0xc in 40 sections, +0xd in 32, +0xf (closed) in 16", flagged == {0: 40, 1: 32, 3: 16}, flagged)

# ---------------------------------------------------------------- 4. golden vectors
for name, rows in (() if os.environ.get("FAST") else (("golden_locate.py", 1200), ("golden_planner.py", 7515))):
    g = subprocess.run([sys.executable, "-I", os.path.join(ROOT, "tools/ai", name), "check"], capture_output=True, text=True)
    check(f"tools/ai/{name} check: the interpreter run on the executable bytes reproduces its golden file", g.returncode == 0, (g.stdout + g.stderr)[-200:])
check("ai-golden-locate.tsv has 1,200 rows (300 each of dist, search, global, desired), ai-golden-planner.tsv 7,515 (15 init + 7,500 updates)",
      len(rd("specs/data/ai-golden-locate.tsv").splitlines()) == 1200 and len(rd("specs/data/ai-golden-planner.tsv").splitlines()) == 7515)

# ---------------------------------------------------------------- 5. the Rust tests
env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3", SS_GAME_DIR=la.GAME)
r = subprocess.run(["cargo", "test", "--release", "-p", "ss-sandbox", "--test", "lane", "--", "--nocapture", "--test-threads=1"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("cargo test --release -p ss-sandbox --test lane passes", r.returncode == 0, (r.stdout[-300:] + r.stderr[-300:]).replace("\n", " | "))
fig = {}
for line in r.stdout.splitlines():
    if "FIG " in line:
        for kv in line.split("FIG ", 1)[1].split():
            k, _, v = kv.partition("=")
            fig[k] = int(v)
check("locator rows: 300 dist, 300 search (168 with a near link, 77 with a far one), 300 global, 300 desired offsets, all bit for bit",
      [fig.get(k) for k in ("locate.golden_dist", "locate.golden_search", "locate.golden_near", "locate.golden_far", "locate.golden_global", "locate.golden_desired")] == [300, 300, 168, 77, 300, 300], fig)
check("planner: 15 runs, 7,500 updates, 596 link changes, 37 route extensions, every field of the planner equal after every update",
      [fig.get(k) for k in ("planner.golden_runs", "planner.golden_steps", "planner.golden_link_changes", "planner.golden_extensions")] == [15, 7500, 596, 37], fig)
w = subprocess.run("cargo check -q --target wasm32-unknown-unknown -p ss-ai", shell=True, cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("ss-ai builds for wasm32-unknown-unknown", w.returncode == 0, w.stderr[-300:])
for f in ("ss/ss-ai/src/planner.rs", "ss/ss-ai/src/locate.rs"):
    check(f + " cites the executable addresses and has no unsafe", "0x52dcc0" in rd("ss/ss-ai/src/planner.rs") + rd("ss/ss-ai/src/locate.rs") and "unsafe" not in rd(f))
done()
