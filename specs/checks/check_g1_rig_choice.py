"""SPEC g1-rig-choice-1: how the exe chooses the light rig of a race (docs/40 section 3.1), task G1.

Claims:
  1. Exe: the game setup object registers the tweaks `game_setup/sub_track` (default `A`) and `game_setup/light_rig` (default `default`) and an integer
     `game_setup/subtracklightrigIndex` (`0x412fc0`); no line of `subtracklightrigs.txt` is named `default`.
  2. Exe: the resolver `0x790950(db, &subtrack, &rig)` walks the lines of the environment (stride 0x50) with two byte-exact string compares (`0x530880`, no case
     folding): a line matching both names wins at once, else the first line matching the subtrack, else line 0; it writes the line's names back and returns the line index.
     Its only callers are `0x4133e0` (game setup), `0x415e90` (the auto-cycle driver) and `0x4ae930` (the environment loader, from the race setup fields +0x1e0 subtrack,
     +0x2f0 rig; the index goes to +0x2ec).
  3. Exe: the season start `0x414050` reads the rig name of the current event with `0x772ab0` -> `0x775350` (`[event + 0x9c]`, the field `LightRigName` that the
     event reader `0x77a020` registers at `+0x9c`) and stores it in the race setup at `+0x2f0` (`0x414298`).
  4. Data: all 72 events of `season.xml` name a (subtrack, rig) pair that is a line of their level in `subtracklightrigs.txt`; 30 of them are not the first line of their
     subtrack (the rule `first line` of the old port was wrong for those); the first event of the first episode is airport_test_03 A `midday` (the original captures of
     A1/C1 are that event). Writes `specs/data/g1-rig-choice.tsv`.
  5. Port: `Rig::pick` implements 2, `Season::rig_request` and `Options::light_rig` carry the event's request, the unit test passes.
  6. Docs and annex row.
"""
import collections
import os
import re
import struct
import subprocess

from common import GAME, ROOT, check, done

rd = lambda p: open(os.path.join(ROOT, p)).read()
exe_path = GAME + "/SplitSecond.exe"
if os.path.exists(exe_path):
    exe = open(exe_path, "rb").read()
    at = lambda va, n: exe[va - 0x400000:va - 0x400000 + n]
    cstr = lambda va: at(va, 64).split(b"\0")[0].decode()
    check("0x413054: sub_track default string 'A' pushed after the name 'game_setup/sub_track'", at(0x413054, 1) == b"\x68" and cstr(0xba3014) == "A" and cstr(0xba3018) == "game_setup/sub_track")
    check("0x413069: light_rig tweak 'game_setup/light_rig' with default 'default'", cstr(0xba2ffc) == "game_setup/light_rig" and cstr(0xba2ff4) == "default" and at(0x413069, 5) == bytes.fromhex("68fc2fba00") and at(0x413064, 1) == b"\xe8")
    check("0x41315b: tweak 'game_setup/subtracklightrigIndex' at game_setup+0xe44 (lea edi,[esi+0xe44])", cstr(0xba2ee4) == "game_setup/subtracklightrigIndex" and at(0x41314f, 6) == bytes.fromhex("8dbe440e0000"))
    check("0x790950 -> 0x790810 (environment lines) at 0x790975; line stride 0x50 (add edi,0x50 at 0x790a70)", at(0x790975, 1) == b"\xe8" and at(0x790a70, 3) == bytes.fromhex("83c750"))
    cmp_calls = [va for va in range(0x790950, 0x790b10) if exe[va - 0x400000] == 0xe8 and va + 5 + struct.unpack("<i", at(va + 1, 4))[0] == 0x530880]
    check("two string compares only: subtrack at 0x7909d7, rig at 0x790a43", cmp_calls == [0x7909d7, 0x790a43], [hex(v) for v in cmp_calls])
    check("0x530880 is a plain byte compare (movzx / cmp / sub), no case folding", at(0x530880, 60) == bytes.fromhex("8b5424040fb602568b74240c0fb60e83c20183c6013bc1751b8da4240000000085c074140fb6020fb60e83c20183c6013bc174ec2bc15ec333c05ec3"))
    check("first subtrack match remembered (esi = -1 at 0x7909e4, cmp [esp+0x14],esi ; mov [esp+0x14],[esp+0x10]) at 0x7909f8..0x790a02, exact match jumps to 0x790a85, no match -> xor esi,esi (0x790a92)", at(0x7909e4, 3) == bytes.fromhex("83ceff") and at(0x7909f8, 4) == bytes.fromhex("39742414") and at(0x7909fe, 8) == bytes.fromhex("8b44241089442414") and at(0x790a63, 2) == bytes.fromhex("7520") and at(0x790a92, 2) == bytes.fromhex("33f6"))
    callers = [va for va in range(0x401000, 0x401000 + 0x799f91 - 5) if exe[va - 0x400000] == 0xe8 and va + 5 + struct.unpack("<i", at(va + 1, 4))[0] == 0x790950]
    check("0x790950 has three callers: 0x4133e0 (0x413418), 0x415e90 (0x416677), 0x4ae930 (0x4aea08)", callers == [0x413418, 0x416677, 0x4aea08], [hex(v) for v in callers])
    check("0x4ae930 reads the setup fields +0x1e0 (subtrack, 0x4ae9a1) and +0x2f0 (rig, 0x4ae9c1), stores the index at +0x2ec (0x4aea2f)", at(0x4ae9a1, 6) == bytes.fromhex("8b87e0010000") and at(0x4ae9c1, 6) == bytes.fromhex("8b87f0020000") and at(0x4aea2f, 6) == bytes.fromhex("899fec020000"))
    check("0x4133e0 clamps the index into game_setup+0xe44 (0x41343f) and copies it to +0x38c (0x4134c7)", at(0x41343f, 6) == bytes.fromhex("898e440e0000") and at(0x4134c7, 6) == bytes.fromhex("898e8c030000"))
    check("0x414050 (season start): call 0x772ab0 at 0x414283, result stored through lea ecx,[ebp+0x2f0] at 0x414298", at(0x414283, 1) == b"\xe8" and 0x414288 + struct.unpack("<i", at(0x414284, 4))[0] == 0x772ab0 and at(0x414298, 6) == bytes.fromhex("8d8df0020000"))
    check("0x772ab0 passes (season, episode [+0xc], event [+0x10]) to 0x775350 by a tail call (0x772aba)", at(0x772ab0, 10) == bytes.fromhex("8b41108b510c8b095052") and at(0x772aba, 1) == b"\xe8" and 0x772abf + struct.unpack("<i", at(0x772abb, 4))[0] == 0x775350)
    check("0x775350 reads [event+0x9c] (0x77536e) and falls back to null when empty", at(0x77536e, 6) == bytes.fromhex("8b889c000000") and at(0x775378, 3) == bytes.fromhex("803900"))
    check("0x77a020 registers 'LightRigName' (0xc0cf84) at edi+0x9c (0x77a1e4)", cstr(0xc0cf84) == "LightRigName" and at(0x77a1e4, 6) == bytes.fromhex("8d8f9c000000") and at(0x77a1eb, 5) == bytes.fromhex("6884cfc000"))

lines = [l.strip().split(":") for l in open(os.path.join(ROOT, "out/resident/environments/subtracklightrigs.txt")) if l.count(":") == 2]
env = collections.defaultdict(list)
for lv, sub, rig in lines:
    env[lv.lower()].append((sub, rig))
check("no line of subtracklightrigs.txt is named 'default' (the quick-play request never matches by name)", all(r != "default" for ls in env.values() for _, r in ls))


def pick(ls, sub, rig):
    """The rule of 0x790950."""
    first = next((i for i, (s, _) in enumerate(ls) if s == sub), None)
    exact = next((i for i, (s, r) in enumerate(ls) if s == sub and r == rig), None)
    return exact if exact is not None else (first if first is not None else 0)


season = rd("out/resident/ui/logic/season.xml")
events = []
for e, ep in enumerate(re.findall(r"<Episode .*?</Episode>", season, re.S)):
    for v, m in enumerate(re.findall(r'<Event Type="(\w+)" GameMode="(\w+)" Track="(\w+)" SubTrack="(\w)" Variation="(\d+)" LightRigName="(\w*)"', ep)):
        events.append((e + 1, v + 1) + m)
out = ["episode\tevent\ttype\tgame_mode\tlevel\tsubtrack\trig_requested\tline_index\trig_chosen\tfirst_line_rig\tsame_as_first_line"]
bad, diff = 0, 0
for e, v, ty, gm, tr, sub, var, rig in events:
    ls = env[tr.lower()]
    i = pick(ls, sub, rig)
    first = pick(ls, sub, "default")
    bad += ls[i][1] != rig
    diff += i != first
    out.append("\t".join(map(str, (e, v, ty, gm, tr.lower(), sub, rig, i, ls[i][1], ls[first][1], "yes" if i == first else "no"))))
out.append("")
out.append("level\tsubtrack\tquick_play_rig\tquick_play_line\tlines_of_subtrack")
for lv, ls in env.items():
    for sub in dict.fromkeys(s for s, _ in ls):
        i = pick(ls, sub, "default")
        out.append("\t".join(map(str, (lv, sub, ls[i][1], i, ",".join(r for s, r in ls if s == sub)))))
open(os.path.join(ROOT, "specs/data/g1-rig-choice.tsv"), "w").write("\n".join(out) + "\n")
check("72 events in 12 episodes", len(events) == 72 and max(e[0] for e in events) == 12, len(events))
check("every event names a (subtrack, rig) line of its level: the exact match of 0x790950 always succeeds", bad == 0, bad)
check("30 events do not take the first line of their subtrack", diff == 30, diff)
first = events[0]
check("episode 1 event 1 is airport_test_03 A midday, line 1 of 2 (the original captures of A1/C1: midday)", first[4].lower() == "airport_test_03" and first[7] == "midday" and pick(env["airport_test_03"], "A", "midday") == 1)
check("the quick-play default of airport_test_03 A stays line 0 (sunrise)", env["airport_test_03"][pick(env["airport_test_03"], "A", "default")][1] == "sunrise")
check("13 environments have lines (11 levels of the game plus scale_track_01 and mlr_fastload)", len(env) == 13, sorted(env))

rig = rd("ss/ss-sandbox/src/rig.rs")
check("port: Rig::pick and index_requested exist; Options::light_rig and Season::rig_request carry the request", "pub fn pick(" in rig and "pub fn index_requested(" in rig and "pub light_rig: Option<String>" in rd("ss/ss-sandbox/src/sim.rs") and "pub fn rig_request(" in rd("ss/ss-career/src/data.rs") and "rig_request" in rd("ss/ss-native/src/main.rs"))
r = subprocess.run(["cargo", "test", "-j", "3", "-p", "ss-sandbox", "--test", "lighting", "the_rig_is_picked_like_the_exe"], cwd=os.path.join(ROOT, "ss"), capture_output=True, text=True, timeout=900)
check("port: unit test the_rig_is_picked_like_the_exe passes", r.returncode == 0 and "1 passed" in r.stdout, r.stdout[-200:] + r.stderr[-200:] if r.returncode else "")
doc = rd("docs/40-lighting.md")
check("docs/40 section 3.1 states the rule", "### 3.1 " in doc and "0x790950" in doc)
check("annex row", "check_g1_rig_choice.py" in rd("docs/review/17-annexes.md"))
done()
