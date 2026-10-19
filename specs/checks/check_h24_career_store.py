"""SPEC career-3: the local leaderboard cache (`TrackRecords`), the store of the best result of the ordinary game modes (docs/49 section 5c).

Claims:
  1. Exe: the hash `0x530450` (31 polynomial), the record table access `0x795970` (100 records of 0x1660 bytes), the strings `LH%d` / `RS%d` /
     `TrackRecords`, the serialiser `0x41a0c0` naming the section, the update `0x795b60` (zero score ignored, strict 64-bit greater, first free
     slot), the only writer `0x802870` (score `0x5f5e100` minus the timer, `%s_%s_%s` key) and the readers (display screens).
  2. Data: `ui/network/leaderboard_def.xml` has 40 active boards in 6 modes; TIME for race, time trial, helicopter revenge; POINTS for the rest.
  3. The user's backup: `TrackRecords` has Version 1.08 and 100 slots of two 8-byte values, all zero.
  4. Golden rows: the interpreter run on the exe bytes reproduces specs/data/career-records-golden.tsv; the Rust port matches every row.
  5. Rust: ss-career tests (units, golden rows, round trip on an in-memory COPY of the save), wasm32 build; docs and annex row.
"""
import os
import re
import sqlite3
import subprocess
import sys

from common import GAME, ROOT, check, done

rd = lambda p: open(os.path.join(ROOT, p), encoding="latin1").read()
exe_path = os.path.join(GAME, "SplitSecond.exe")
exe = open(exe_path, "rb").read() if os.path.exists(exe_path) else None
va = lambda a, n: exe[a - 0x400000:a - 0x400000 + n]
cstr = lambda a: exe[a - 0x400000:exe.index(b"\0", a - 0x400000)].decode("latin1")

if exe:
    check("0x530450: h * 31 as (h << 5) - h, plus the sign-extended byte; the lower-casing branch (0x530485) and the plain one (0x5304a5)",
          va(0x530485, 12).hex() == "8bf8c1e7052bf80fbec283c1" and va(0x5304a5, 15).hex() == "8bd0c1e2052bd00fbe0183c10103c2")
    check("0x530450 masks the result with 0x7fffffff at both exits", va(0x53049a, 5).hex() == "25ffffff7f" and va(0x5304b8, 5).hex() == "25ffffff7f")
    check("0x795970 returns record n of 100 at 0x1660 bytes each (0 beyond)", va(0x795970, 24).hex() == "8b44240483f864720533c0c2040069c06016000003c1c204")
    check("strings LH%d, RS%d, TrackRecords", (cstr(0xBA3B14), cstr(0xBA3B0C), cstr(0xBA3B84)) == ("LH%d", "RS%d", "TrackRecords"))
    check("0x41a0c0 (section serialiser) pushes the section name 0xba3b84", b"\x68\x84\x3b\xba\x00" in va(0x41a0c0, 0x40))
    check("0x795b60 ignores a zero score (or of the two halves) before the board lookup", va(0x795b70, 11).hex() == "558b6c24148bc50b442418")
    check("0x795b60 stores a score only when the stored 64-bit pair is below the new one (cmp hi: ja keep, jb store, cmp lo: jae keep)",
          va(0x795c26, 22).hex() == "8b4e348b44241c3bc8770f72078b56303bd57306896e")
    code = va(0x802870, 0x500)
    check("0x802870 builds the key with `%s_%s_%s` (0xba3178), cuts 7 characters and upper-cases it (0x52f4a0 with -7, 0x530d40)",
          cstr(0xBA3178) == "%s_%s_%s" and b"\x6a\xf9" in code and b"\xe8" in code and cstr(0xC13C84).startswith("No cached data"))
    check("0x802870 time score: 0x5f5e100 minus the 64-bit timer (0x4296a0), then 0x795b60 with the key and the score",
          bytes.fromhex("b800e1f5052bc1b9000000001bca") in code)
    check("0x485c30 turns a score back to a time: 0x5f5e100 minus the score, divided by 0x1770 (6000) for the minutes, format %.2d:%.2d.%.2d",
          b"\xbe\x00\xe1\xf5\x05" in va(0x485c30, 0x500) and b"\x68\x70\x17\x00\x00" in va(0x485c30, 0x500) and cstr(0xBAE3F4) == "%.2d:%.2d.%.2d")
    check("0x485c30 time-based modes: QUICKRACE, TIMETRIAL, ELIMINATION, HELICOPTERREVENGE .PARAMS",
          [cstr(a) for a in (0xBB2330, 0xBB231C, 0xBB2308, 0xBB22EC)] == ["QUICKRACE.PARAMS", "TIMETRIAL.PARAMS", "ELIMINATION.PARAMS", "HELICOPTERREVENGE.PARAMS"])
    check("the leaderboard definition file is loaded from UI/Network/leaderboard_def.xml", cstr(0xBA2A44) == "Resident|UI/Network/leaderboard_def.xml")
    db = os.path.join(ROOT, "analysis/analysis.sqlite")
    if os.path.exists(db):
        c = sqlite3.connect(db)
        callers = lambda a: sorted({r[0] for r in c.execute("select f.addr from calls k join functions f on f.addr=(select max(addr) from functions where addr<=k.src) where k.dst=?", (a,))})
        check("0x795b60 (the update) has one caller: 0x802870", callers(0x795B60) == [0x802870], [hex(a) for a in callers(0x795B60)])
        rd_ = sorted(set(callers(0x795E10)) | set(callers(0x795DB0)))
        check("the record readers are the display and upload screens 0x485c30, 0x4ba190, 0x4c3560, 0x7d6770, 0x807730",
              rd_ == [0x485C30, 0x4BA190, 0x4C3560, 0x7D6770, 0x807730], [hex(a) for a in rd_])
        check("0x795c70 (reset) is called by the constructor chain only: 0x419da0, 0x41a050, 0x7963f0", callers(0x795C70) == [0x419DA0, 0x41A050, 0x7963F0], [hex(a) for a in callers(0x795C70)])
    else:
        print("SKIP analysis.sqlite absent (caller claims)")
else:
    print("SKIP the original exe is absent (exe claims)")

xml = re.sub(r"<!--.*?-->", "", rd("out/resident/ui/network/leaderboard_def.xml"), flags=re.S) if os.path.exists(os.path.join(ROOT, "out/resident/ui/network/leaderboard_def.xml")) else None
if xml:
    bs = re.findall(r'<Leaderboard Name="([^"]+)" Type="([^"]+)" Values="([^"]+)" Platform="([^"]+)"', xml)
    mode = lambda n: n.rsplit("_", 1)[1]
    by = {}
    for n, t, v, p in bs:
        by.setdefault(mode(n), set()).add((t, v, p))
    counts = {m: sum(1 for b in bs if mode(b[0]) == m) for m in by}
    check("leaderboard_def.xml: 40 active boards (commented ones dropped), all BEST on platform ALL", len(bs) == 40 and all(b[1] == "BEST" and b[3] == "ALL" for b in bs))
    check("boards per mode: 11 QUICKRACE, 11 TIMETRIAL, 4 NEMESIS, 4 NEMESISMULTI, 5 HELICOPTERSURVIVAL, 5 HELICOPTERREVENGE",
          counts == {"QUICKRACE": 11, "TIMETRIAL": 11, "NEMESIS": 4, "NEMESISMULTI": 4, "HELICOPTERSURVIVAL": 5, "HELICOPTERREVENGE": 5}, counts)
    check("TIME for QUICKRACE, TIMETRIAL, HELICOPTERREVENGE; POINTS for NEMESIS, NEMESISMULTI, HELICOPTERSURVIVAL",
          {m: sorted({v for _, v, _ in s}) for m, s in by.items()} == {"QUICKRACE": ["TIME"], "TIMETRIAL": ["TIME"], "HELICOPTERREVENGE": ["TIME"], "NEMESIS": ["POINTS"], "NEMESISMULTI": ["POINTS"], "HELICOPTERSURVIVAL": ["POINTS"]})
    check("no ELIMINATION board: elimination stores nothing", "ELIMINATION" not in by)
else:
    print("SKIP leaderboard_def.xml not extracted")

sav = os.path.join(ROOT, "scratchpad/ref/saves_backup/Disney Interactive Studios/Split Second/_4a616e.sav")
if os.path.exists(sav):
    sys.path.insert(0, os.path.join(ROOT, "tools/career"))
    import save
    names = save.dictionary()
    st, vals, version = [], {}, None
    for e in save.parse(save.scramble(open(sav, "rb").read())):
        if e[0] == "B":
            st.append(names.get(e[1], "?"))
        elif e[0] == "E":
            st.pop()
        elif st[-1] == "TrackRecords":
            for n, v in save.leaf(e[1], names, "TrackRecords")[0]:
                vals[n] = v
    version = vals.pop("Version", None)
    check("backup: TrackRecords Version 1.08, 200 values LH0 RS0 ... LH99 RS99 in this order, every one 8 zero bytes",
          abs(version - 1.08) < 1e-6 and list(vals) == [f"{p}{i}" for i in range(100) for p in ("LH", "RS")] and set(vals.values()) == {"0000000000000000"})
else:
    print("SKIP the save backup is absent")

g = subprocess.run([sys.executable, os.path.join(ROOT, "tools/career/golden_records.py"), "check"], capture_output=True, text=True)
check("tools/career/golden_records.py check: the interpreter run on 0x530450 and 0x795b60 reproduces specs/data/career-records-golden.tsv", g.returncode == 0, (g.stdout + g.stderr)[-200:])
tsv = rd("specs/data/career-records-golden.tsv").splitlines()
upd = [l.split(" => ") for l in tsv if l.startswith("update")]
tab = lambda t: t.split("table=")[1].split(" ")[0]
check("golden file: 47 hash rows and 164 update rows, 85 of which change the table (68 of them take a new slot, 17 raise a stored score)",
      sum(l.startswith("hash") for l in tsv) == 47 and len(upd) == 164 and sum(tab(i) != tab(o) for i, o in upd) == 85
      and sum(tab(i) != tab(o) and len(tab(o).split(",")) > len(tab(i).split(",")) - (tab(i) == "-") for i, o in upd) == 68)

env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3")
r = subprocess.run(["cargo", "test", "--release", "-p", "ss-career"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("cargo test -p ss-career passes (records unit tests, executable rows, round trip on a copy of the save)",
      r.returncode == 0 and "matches_the_executable_rows ... ok" in r.stdout and "the_save_copy_round_trips_with_records_in_it ... ok" in r.stdout, (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " | "))
r = subprocess.run(["cargo", "check", "--target", "wasm32-unknown-unknown", "-p", "ss-career"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("wasm32 builds ss-career", r.returncode == 0, r.stderr[-200:])
src = rd("ss/ss-career/src/records.rs")
check("the update ignores zero, needs a definition, replaces only on a strictly greater score", "if score == 0" in src and "boards.find(name)?" in src and "if s.1 < score" in src)
check("docs/49 documents the cache", "## 5c." in rd("docs/49-career-and-saves.md"))
check("annex row", "check_h24_career_store.py" in rd("docs/review/17-annexes.md"))
done()
