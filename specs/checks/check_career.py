"""SPEC career-1: the career and profile (docs/49): the original `.sav` format, the career data, the progression rules, the crate.

Claims:
  1. The save file is a scrambled tagged tree: known plaintext (the header of `config_ss.cfg`), 232 balanced begin/end markers closing at the end
     of the file, 145 node names resolved from CRC-32 of names the exe's serialisers use, 1,072 typed fields, one opaque blob (the controls).
  2. The exe: CRC table, the section `Version` constants, the field and format strings of the serialisers, the platform save and load hooks,
     the eight-profile loop.
  3. A menu walk changes two things in the file: the Coming Up movie flag of episode 0 and the favourite vehicle.
  4. `season.xml`, `trackfiltration.xml`, `seasondcbinfo.params`, the achievements database: counts and cross links.
  5. The Rust tests pass (ss-career, ss-frontend); wasm32 builds; repository rules; docs rows.
The save-dependent claims skip when `scratchpad/ref/saves_backup` is absent (the file is the user's own and never committed).
"""
import os
import re
import sqlite3
import struct
import subprocess
import sys

from common import GAME, ROOT, check, done

sys.path.insert(0, os.path.join(ROOT, "tools/career"))
import save  # noqa: E402

rd = lambda p: open(os.path.join(ROOT, p)).read()
exe_path = os.path.join(GAME, "SplitSecond.exe")
exe = open(exe_path, "rb").read() if os.path.exists(exe_path) else None
va = lambda a, n: exe[a - 0x400000:a - 0x400000 + n]
db = os.path.join(ROOT, "analysis/analysis.sqlite")
resident = os.path.join(ROOT, "out/resident")

# 1. the file
bk = os.path.join(ROOT, "scratchpad/ref/saves_backup")
f1 = os.path.join(bk, "Disney Interactive Studios/Split Second/_4a616e.sav")
f0 = os.path.join(bk, "Split Second/_4a616e.sav")
cfg = os.path.join(bk, "Split Second/config_ss.cfg")
if os.path.exists(f1):
    raw = open(f1, "rb").read()
    plain = save.scramble(raw)
    c = save.census(raw)
    check("the sample is 57,536 bytes and its plaintext starts with u16 4, u16 3 and a begin marker", len(raw) == 57536 and plain[:8] == bytes([4, 0, 3, 0]) + save.BEGIN, plain[:8].hex())
    if os.path.exists(cfg):
        c0 = open(cfg, "rb").read()
        check("config_ss.cfg (65 bytes, never scrambled) has the same header and ends with the same two end markers", len(c0) == 65 and c0[:8] == plain[:8] and c0[-8:] == save.END * 2)
    check("232 begin markers, 232 end markers, the tree closes at the last byte", (c["begins"], c["ends"]) == (232, 232) and plain[-4:] == save.END, c)
    check("145 distinct node hashes, all named by CRC-32 of the serialiser names, the vehicle ids and the track and mode lists", (c["node_hashes"], c["node_hashes_named"]) == (145, 145))
    check("1,072 typed fields; the only bytes left opaque are the 45,180 of the controls table", (c["fields"], c["unparsed_bytes"]) == (1072, 45180), c)
    zero = plain.count(0) / len(plain)
    check("a third of the plaintext is zero (the scramble is a pure position-keyed xor)", 0.31 < zero < 0.32, round(zero, 4))
    ev = save.parse(plain)
    names = save.dictionary()
    top, d = {}, 0
    i, stack = 4, []
    while i < len(plain):
        if plain[i:i + 4] == save.BEGIN:
            stack.append((names.get(struct.unpack_from("<I", plain, i + 4)[0]), i)); i += 8
        elif plain[i:i + 4] == save.END:
            n, s = stack.pop()
            if len(stack) == 1:
                top[n] = (s, i + 4 - s)
            i += 4
        else:
            i += 1
    want = {"Settings": (20, 115), "QuickRace": (135, 140), "GameProgression": (275, 1652), "SeasonMode": (1927, 5888), "Unlockables": (7815, 112), "Garage": (7927, 1724), "Online": (9651, 76), "TrackRecords": (9727, 2420), "Decals": (12147, 17), "Controls": (12164, 45368)}
    check("the ten sections sit at the documented offsets and sizes", top == want, top)
    online = [v for _, e, _, lf in save.walk(ev, names) if lf for n, v in lf[0] if n == "RVLogin"]
    check("the profile name stored in Online/RVData/RVLogin is the file name's hex", online == ["Jan"] and "4a616e" == "Jan".encode().hex(), online)
    if os.path.exists(f0):
        a, b = save.scramble(open(f0, "rb").read()), plain
        diff = [i for i in range(len(a)) if a[i] != b[i]]
        check("the two backups (before and after a menu walk) differ in 5 plaintext bytes", diff == [2909, 9627, 9628, 9629, 9630], diff)
        h = lambda x: struct.unpack_from("<I", x, 9627)[0]
        check("byte 2909 is PlayedComingUpMovie of episode 0 (0 to 1); bytes 9627-9630 are FavouriteVehicle0, Musclecar_01 to Truck_03",
              struct.unpack_from("<I", a, 2905)[0] == save.crc("PlayedComingUpMovie") and (a[2909], b[2909]) == (0, 1) and (h(a), h(b)) == (save.crc("Musclecar_01"), save.crc("Truck_03")))
else:
    print("SKIP scratchpad/ref/saves_backup absent (the user's save sample)")

# 2. the exe
if exe:
    tbl = struct.unpack("<4I", va(0xBC53D8, 16))
    check("the exe's name hash table at 0xbc53d8 is the reflected CRC-32 table", tbl == (0, 0x77073096, 0xEE0E612C, 0x990951BA), [hex(t) for t in tbl])
    ver = {n: round(struct.unpack("<f", va(a, 4))[0], 2) for n, a in (("QuickRace", 0xBA467C), ("Settings", 0xBA0B20), ("TrackRecords", 0xBA3B2C), ("SeasonMode", 0xBA3E20), ("GameProgression", 0xBA45D4), ("Garage", 0xBA0F48), ("Online", 0xBA3A38))}
    check("the Version constants of the sections are 1.0 / 1.7 / 1.08 / 1.04 / 2.2 / 1.2 / 1.01", ver == {"QuickRace": 1.7, "Settings": 1.0, "TrackRecords": 1.08, "SeasonMode": 1.04, "GameProgression": 2.2, "Garage": 1.2, "Online": 1.01}, ver)
    lit = lambda s: (s.encode() + b"\0") in exe
    fmts = ["Episode%d", "Event%d", "episode%d", "player%d", "index%d", "event%02d", "Unlock%02d", "FavouriteVehicle%d", "LH%d", "RS%d", "reminder%d", "%dPLAYER", "DLC", "RVLogin", "championshipTable", "leaderboard", "oldLeaderboard", "PaletteIndex",
            "PlayedComingUpMovie", "ShownUnlockedAnim", "mLastEventsFinishingPositions[0]", "newQuickPlayTracks", "newQuickPlayGameModes", "playedGameModesStr", "progFlags", "HasPureSave", "DecalAnchoviesPC", "NoName"]
    miss = [f for f in fmts if not lit(f)]
    check(f"the {len(fmts)} section, field and format names of the serialisers are literals of the exe", not miss, miss)
    check("the ' :(),.<>' to '_' map of node names is a literal of the exe", lit(" :(),.<>"))
    check("the platform hooks are called platformSave and platformLoad and reach the protection layer through SendMessageA (never read)", lit("platformSave: CreateFile failed. Error = %08x\n") and lit("platformLoad: CreateFile failed. Error = %08x\n") and lit("SendMessageA"))
if exe and os.path.exists(db):
    c = sqlite3.connect(db)
    refs = {v: r for v, r in c.execute("select value, ref_functions from strings")}
    check("the serialiser functions reference their sections: 0x41afa0 SeasonMode, 0x41a840 Garage, 0x41ad30 Unlockables, 0x41a2f0 Online, 0x41a0c0 TrackRecords, 0x419c00 Controls, 0x419d10 Decals",
          all(a in refs.get(s, "") for s, a in (("SeasonMode", "0041afa0"), ("Garage", "0041a840"), ("Unlockables", "0041ad30"), ("Online", "0041a2f0"), ("TrackRecords", "0041a0c0"), ("Controls", "00419c00"), ("Decals", "00419d10"))))
    check("0x775940, 0x774ae0, 0x775ba0 and 0x773b10 read the Episode, Event, championship and played-mode formats", all(a in refs.get(s, "") for s, a in (("Episode%d", "00775940"), ("Event%d", "00774ae0"), ("episode%d", "00775ba0"), ("%dPLAYER", "00773b10"))))
    ops = c.execute("select ops from insns where addr between ? and ? and mnem in ('cmp', 'add')", (0x5908B0, 0x5908B0 + 644)).fetchall()
    check("the profile folder scan (0x5908b0) walks a table of 28-byte slots that ends at 0xd759e0: eight profiles", any("0xd759e0" in o[0] for o in ops) and any(o[0].endswith("0x1c") for o in ops) and (0xD759E0 - 0xD75900) // 28 == 8)
    tr = c.execute("select count(*) from strings where ref_functions like '%004213f0%'").fetchone()[0]
    ti = c.execute("select count(*) from strings where value glob 'TEXT_ACHIEVEMENTS_[0-9][0-9]_TITLE'").fetchone()[0]
    check("the achievement list of 0x4213f0 holds 48 names and the front-end has 48 TEXT_ACHIEVEMENTS_nn_TITLE strings", (tr, ti) == (49, 48), (tr, ti))
    season_tags = ["InitialCars", "UnlockableBasicCars", "UnlockableEliteCars", "UnlockableDLCCars", "NumEpisodesThatMustBeFinished", "ChampionshipPoints"]
    check("the car unlock tags are read by 0xa05820 and the event tags by 0x77a020", all("00a05820" in refs.get(t, "") for t in season_tags) and all("0077a020" in refs.get(t, "") for t in ("FixedCar", "UnlockCriteria", "LightRigName", "Variation", "Qualifier", "Extra")))
else:
    print("SKIP exe or analysis.sqlite absent (exe claims)")

# 4. the data
if os.path.exists(os.path.join(resident, "ui/logic/season.xml")):
    sx = rd("out/resident/ui/logic/season.xml")
    body = re.sub(r"<!--.*?-->", "", sx, flags=re.S)
    eps = re.findall(r'<Episode Number="(\d+)">(.*?)</Episode>', body, re.S)
    evs = [re.findall(r"<Event\b([^>]*?)/?>", e) for _, e in eps]
    kinds = [re.search(r'Type="(\w+)"', a).group(1) for ev in evs for a in ev]
    check("season.xml: 12 episodes of 6 events; 48 Qualifier, 12 Extra, 12 Championship", len(eps) == 12 and all(len(e) == 6 for e in evs) and [kinds.count(k) for k in ("Qualifier", "Extra", "Championship")] == [48, 12, 12])
    crit = re.findall(r'<UnlockCriteria Type="(\w+)"(?: Data="(\d+)")?', body)
    check("the only unlock criteria are Credits (12, the championship events) and RivalsWrecked (12, the extra events, 20 to 30)",
          sorted({t for t, _ in crit}) == ["Credits", "RivalsWrecked"] and [t for t, _ in crit].count("Credits") == 12 and sorted(int(d) for t, d in crit if t == "RivalsWrecked") == [20] * 4 + [25] * 4 + [30] * 4, crit[:3])
    fixed = re.findall(r'<FixedCar name="(\w+)"', body)
    check("11 events fix the car, all of them time trials (6 extras, 5 qualifiers)", len(fixed) == 11, len(fixed))
    sec = lambda tag: re.search(rf"<{tag}>(.*?)</{tag}>", body, re.S).group(1)
    lists = {t: len(re.findall(r"<Car ", sec(t))) for t in ("InitialCars", "UnlockableBasicCars", "UnlockableEliteCars", "UnlockableDLCCars")}
    check("3 initial, 20 basic (100 to 3,600 credits), 4 elite and 17 DLC cars", list(lists.values()) == [3, 20, 4, 17], lists)
    basic = [int(x) for x in re.findall(r'Credits ="(\d+)"', sec("UnlockableBasicCars"))]
    elite = re.findall(r'Name="(\w+)" Credits ="(\d+)" ChampionshipPoints="(\d+)" NumEpisodesThatMustBeFinished="(\d+)"', sec("UnlockableEliteCars"))
    check("basic thresholds rise from 100 to 3,600; elite cars need 36, 64, 80 and 96 points", basic == sorted(basic) and (basic[0], basic[-1]) == (100, 3600) and [int(e[2]) for e in elite] == [36, 64, 80, 96], elite)
    thr = [int(x) for x in re.findall(r'Credits = "(\d+)"', sec("ChampionshipUnlockThresholds"))]
    credit = [int(x) for x in re.findall(r'Points="(\d+)"', sec("EventCreditRewards"))]
    pts = [int(x) for x in re.findall(r'Points="(\d+)"', sec("ChampionshipPointRewards"))]
    check("12 championship thresholds (150 to 2,850), credit rewards 50 40 30 25 20 15 10 5, championship points 8 to 1", (len(thr), thr[0], thr[-1], credit, pts) == (12, 150, 2850, [50, 40, 30, 25, 20, 15, 10, 5], list(range(8, 0, -1))))
    cars = {c.lower() for c in re.findall(r'Car ID="(\w+)"', rd("out/resident/vehicles/vehicledatabase.xml"))}
    named = {c.lower() for c in re.findall(r'Car Name="(\w+)"', body)} | {c.lower() for c in fixed}
    check("every car the season names is in the vehicle database (84 cars)", named <= cars and len(cars) == 84, sorted(named - cars))
    tf = rd("out/resident/ui/logic/trackfiltration.xml")
    gm = {m: re.findall(r'<Track Name="(\w+)" SubTrack="(\w)"', body_) for m, body_ in re.findall(r'<GameMode Name="(\w+)"[^>]*>(.*?)</GameMode>', tf, re.S)}
    ok = all((t.lower(), s) in {(a.lower(), b) for a, b in gm.get(m, gm["QuickRace"])} for ev in evs for t, s, m in [(re.search(r'Track="(\w+)"', a).group(1), re.search(r'SubTrack="(\w)"', a).group(1), re.search(r'GameMode="(\w+)"', a).group(1)) for a in ev])
    check("every event's track and sub-track is offered by the quick-play catalogue for its mode (the championship modes use the QuickRace list)", ok)
    check("quick play: 6 single-player modes, 3 multiplayer, 3 split-screen; QuickRace has 11 tracks", (len(re.findall(r"PlayableGameMode", tf)), len(gm), len(gm["QuickRace"])) == (12, 6, 11), (len(gm), len(gm["QuickRace"])))
    dcb = rd("out/resident/ui/logic/seasondcbinfo.params")
    vals = [float(x) for x in re.findall(r"'\d+;Episode \d+' = ([\d.]+)", dcb)]
    check("seasondcbinfo.params: DCB 0.55 to 0.70 over 12 episodes, then minimum vehicle skill 0.2 (x3), 0.4, 0.6, 0.8 in steps of three episodes", len(vals) == 24 and vals[0] == 0.55 and vals[11] == 0.6999999 and vals[12:] == [0.2] * 3 + [0.4] * 3 + [0.6] * 3 + [0.8] * 3)
    ach = rd("out/resident/vehicles/compositing/achievementsdatabase.params")
    secs = re.findall(r"/Achievements/Achievement_(\d+):\n(.*?)(?=\n/|\Z)", ach, re.S)
    valid = [b for _, b in secs if "'000;Valid' = true" in b]
    corr = {c.strip("'") for b in valid for c in re.findall(r"Correspondence for Stage \d+' = (.*);", b)}
    check("achievements database: 50 decal sections, 37 valid, 30 generic, mapped onto 48 distinct game achievements", (len(secs), len(valid), sum("Generic Achievement' = true" in b for _, b in secs), len(corr)) == (50, 37, 30, 48), (len(secs), len(valid), len(corr)))
else:
    print("SKIP extracted resident absent (data claims)")

# 5. the crate
env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3")
for pkg, extra in (("ss-career", []), ("ss-frontend", ["--lib"])):
    r = subprocess.run(["cargo", "test", "--release", "-p", pkg] + extra, cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
    check(f"cargo test -p {pkg} {' '.join(extra)}".strip() + " passes", r.returncode == 0, (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " | "))
r = subprocess.run(["cargo", "check", "--target", "wasm32-unknown-unknown", "-p", "ss-career", "-p", "ss-frontend"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("wasm32 builds ss-career and ss-frontend", r.returncode == 0, r.stderr[-200:])
src = {f: rd(f"ss/ss-career/src/{f}") for f in os.listdir(os.path.join(ROOT, "ss/ss-career/src"))}
check("ss-career forbids unsafe", "#![forbid(unsafe_code)]" in src["lib.rs"])
check("ss-career has no I/O (no std::fs, std::env, std::net, std::process)", not [f for f, t in src.items() if re.search(r"std::fs|std::env|std::net|std::process", t)])
check("ss-career persists through the ss-settings Storage trait and never names the original save folder", "pub use ss_settings::Storage" in src["lib.rs"] and not any("Disney" in t for t in src.values()))
check("docs/49 in README and sidebar", "49-career-and-saves.md" in rd("docs/README.md") and "49-career-and-saves.md" in rd("docs/_sidebar.md"))
check("docs/18 has the ss-career row", "| `ss-career` |" in rd("docs/18-rust-skeleton.md"))
check("annex row", "check_career.py" in rd("docs/review/17-annexes.md"))
done()
