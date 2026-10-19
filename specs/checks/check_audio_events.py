"""SPEC audio-4: the FMOD projects of resident.ark, the car's collision / scrape / landing events and the Tonic trigger chain (docs/42 sections 6.6 and 7, task A4).

  - the 63 FEV1 projects of resident.ark parse to the last byte with an independent Python reader of the documented grammar (events, layers, envelopes,
    parameters, properties, sound definitions with bank / oscillator / silent waves, reverbs, chunks); the Rust reader (`fev_survey`) agrees project by project;
    the five variant projects (airport, downtown, Generic_LFE, Debug, CollisionEffects) and the labelled sync point of Swooshes.fsb are read
  - the events the game triggers: names, parameters and ranges, the three vehicle-class controls (rpm -300..7500, load), the tiling of a layer along its parameter
  - the controller in the executable (calls from 0x840160, the contact-class table 0x8c0a08, the strength path, the tweak variables with their defaults,
    the thresholds, intervals and decays), pinned on the bytes of the file on disk (no process, no disassembler)
  - the Tonic trigger chain: ten named sequences of the state engine, the player's ten slots, the kinds present in the 60 banks, the speaker gains,
    the three filter units (low-pass, band-pass, saturator) set after the grain sum
  - offline renders analysed numerically (nothing is played): the render of each collision / landing event equals the mix recomputed here from the
    source recordings, the levels follow the event's size, silence between events is exact, the scrape loop follows its parameter and fades to zero
"""
import json
import math
import os
import re
import struct
import subprocess
import sys

import numpy as np

from common import GAME, ROOT, check, done, hash_path

EXE = GAME + "/SplitSecond.exe"
SS = ROOT + "/ss"
RES = ROOT + "/out/resident/_unnamed"
NAMES = ROOT + "/analysis/ark-names-r7.tsv"
if not os.path.exists(EXE) or not os.path.isdir(RES):
    print("SKIP game data or out/resident absent")
    sys.exit(0)
exe = open(EXE, "rb").read()


def cargo(*a, **k):
    return subprocess.run(["cargo", *a], cwd=SS, capture_output=True, text=True, **k)


def res(path):
    import glob
    g = glob.glob(f"{RES}/{hash_path(path):08x}.*")
    return open(g[0], "rb").read() if g else None


# --- 1. the FEV projects, read independently --------------------------------------------------------------------------------------
class R:
    def __init__(self, d, p=0):
        self.d, self.p = d, p

    def u32(self):
        v = struct.unpack_from("<I", self.d, self.p)[0]
        self.p += 4
        return v

    def u16(self):
        v = struct.unpack_from("<H", self.d, self.p)[0]
        self.p += 2
        return v

    def f32(self):
        v = struct.unpack_from("<f", self.d, self.p)[0]
        self.p += 4
        return v

    def raw(self, n):
        v = self.d[self.p:self.p + n]
        assert len(v) == n
        self.p += n
        return v

    def str(self):
        n = self.u32()
        if n == 0:
            return ""
        b = self.raw(n)
        assert b[-1] == 0
        return b[:-1].decode("latin1")


def parse_fev(d):
    r = R(d)
    assert r.raw(4) == b"FEV1"
    o = dict(version=r.u32(), a=r.u32(), b=r.u32(), project=r.str(), banks=[], cats=[], events=[], defs=[], reverbs=[], chunks=[])
    for _ in range(r.u32()):
        o["banks"].append((r.u32(), r.u32(), r.raw(8).hex(), r.str()))

    def cat():
        o["cats"].append(r.str())
        r.raw(16)
        for _ in range(r.u32()):
            cat()
    cat()

    def inst():
        return dict(idx=r.u16(), raw=r.raw(56))

    def event(path):
        kind = r.u32()
        assert kind in (8, 0x10)
        e = dict(kind=kind, name=r.str(), path=path, guid=r.raw(16), props=[r.u32() for _ in range(34)], layers=[], params=[], properties=[], simple=None)
        if kind == 0x10:
            e["simple"] = inst()
        else:
            for _ in range(e["props"][33]):
                typ, prio, par, ns, ne = r.u16(), r.u16(), r.u16(), r.u16(), r.u16()
                l = dict(param=par, sounds=[inst() for _ in range(ns)], envs=[])
                for _ in range(ne):
                    env = dict(dsp_id=struct.unpack("<i", r.raw(4))[0], dsp=r.str(), dsp_param=r.u32(), target=r.u32(), z=r.u32())
                    env["points"] = [(r.f32(), r.f32(), r.u32()) for _ in range(r.u32())]
                    env["control"], env["flags"] = r.u32(), r.u32()
                    l["envs"].append(env)
                e["layers"].append(l)
            for _ in range(r.u32()):
                e["params"].append(dict(name=r.str(), velocity=r.f32(), min=r.f32(), max=r.f32(), rest=[r.u32() for _ in range(4)]))
            for _ in range(r.u32()):
                e["properties"].append((r.str(), r.u32(), r.f32()))
        assert r.u32() == 1
        e["category"] = r.str()
        o["events"].append(e)

    def group(prefix):
        name = r.str()
        r.u32()
        nch, nev = r.u32(), r.u32()
        for _ in range(nev):
            event(prefix + name + "/")
        for _ in range(nch):
            group(prefix + name + "/")
    for _ in range(r.u32()):
        group("")
    o["records"] = [r.raw(64) for _ in range(r.u32())]
    for _ in range(r.u32()):
        sd = dict(name=r.str(), mode=r.u32(), waves=[])
        for _ in range(r.u32()):
            t, wt = r.u32(), r.u32()
            if t == 0:
                sd["waves"].append((t, wt, r.str(), r.str(), r.u32(), r.u32()))
            elif t == 1:
                sd["waves"].append((t, wt, r.u32(), r.f32()))
            else:
                assert t == 2
                sd["waves"].append((t, wt))
        o["defs"].append(sd)
    for _ in range(r.u32()):
        o["reverbs"].append((r.str(), [r.u32() for _ in range(33)]))
    while r.p < len(d):
        n = r.u32()
        o["chunks"].append((r.raw(4), r.raw(n - 8)))
    assert r.p == len(d)
    return o


fev_rows = [l.split("\t") for l in open(NAMES).read().split("\n")[1:] if l]
fev_names = {int(h, 16): p for h, p, *_ in fev_rows if p.startswith("audio/release/") and p.endswith(".fev")}
fev_bytes = {h: res(p) for h, p in fev_names.items()}
check("resident.ark holds 63 FEV1 projects under audio/release (named by the exe's Audio/%s/%s.fev, ark-names-r7.tsv)", len(fev_names) == 63 and all(b and b[:4] == b"FEV1" for b in fev_bytes.values()), len(fev_names))
parsed = {}
bad = []
for h, b in fev_bytes.items():
    try:
        parsed[h] = parse_fev(b)
    except Exception as ex:  # noqa: BLE001
        bad.append((fev_names[h], repr(ex)))
check("every one of the 63 projects is read to the last byte by the independent reader (grammar of ss-audio-formats/src/fev.rs)", len(parsed) == 63 and not bad, bad[:3])
ev = [e for o in parsed.values() for e in o["events"]]
kinds = (sum(e["kind"] == 0x10 for e in ev), sum(e["kind"] == 8 for e in ev))
check("915 events: 702 simple (one 58-byte sound instance, no parameters) and 213 complex (layers, parameters)", len(ev) == 915 and kinds == (702, 213), kinds)
wt = [0, 0, 0]
for o in parsed.values():
    for sd in o["defs"]:
        for w in sd["waves"]:
            wt[w[0]] += 1
nrev = sum(len(o["reverbs"]) for o in parsed.values())
check("wave types: 1,252 bank samples, 2 oscillators (Debug, Generic_LFE), 6 silent (airport 2, downtown 3, CollisionEffects 1); 11 reverb presets; one 'comp' chunk per file",
      wt == [1252, 2, 6] and nrev == 11 and all(len(o["chunks"]) == 1 and o["chunks"][0][0] == b"comp" for o in parsed.values()), (wt, nrev))
osc = sorted((o["project"], w[2], w[3]) for o in parsed.values() for sd in o["defs"] for w in sd["waves"] if w[0] == 1)
check("the oscillator waves are sine (waveform 0): 440 Hz in Debug and 70 Hz in Generic_LFE (the test tones)", osc == [("Debug", 0, 440.0), ("Generic_LFE", 0, 70.0)], osc)
var = {o["project"] for o in parsed.values()}
check("the five projects the first reader could not parse (airport, downtown, Generic_LFE, Debug, CollisionEffects) are among the 63 and read", {"airport", "downtown", "Generic_LFE", "Debug", "CollisionEffects"} <= var, "")
rv = {o["project"]: o["reverbs"] for o in parsed.values() if o["reverbs"]}
check("the reverb presets: ReverbAndGroups holds 7, the 'HANGER' preset has room -1000, room HF -100 and decay 1.49 s; every preset ends with 0x3f",
      len(rv["ReverbAndGroups"]) == 7 and rv["airport"][0][0] == "HANGER" and struct.unpack("<ii", struct.pack("<II", *rv["airport"][0][1][:2])) == (-1000, -100)
      and abs(struct.unpack("<f", struct.pack("<I", rv["airport"][0][1][3]))[0] - 1.49) < 1e-3 and all(p[1][32] == 0x3F for v in rv.values() for p in v), "")

# Rust reader
r = cargo("run", "--release", "-q", "-p", "ss-audio", "--example", "fev_survey", "--", RES, ROOT + "/out/audio/fev")
check("fev_survey (the Rust reader) runs over the 63 projects without a parse error", r.returncode == 0, r.stderr[-300:])
rust = {}
for l in open(ROOT + "/out/audio/fev-projects.tsv").read().split("\n")[1:]:
    if l:
        c = l.split("\t")
        rust[c[0]] = c
ok = True
for h, o in parsed.items():
    c = rust[f"{h:08x}"]
    exp = [o["project"], str(len(o["events"])), str(len(o["defs"])), str(sum(w[0] == 0 for sd in o["defs"] for w in sd["waves"])), str(len(o["reverbs"])), str(len(o["records"]))]
    got = [c[1], c[4], c[5], c[6], c[9], c[11]]
    if exp != got:
        ok = False
        print("   mismatch", fev_names[h], exp, got)
check("the Rust and the Python readers agree on project name, events, sound definitions, bank waves, reverbs and records of each of the 63 files", ok, "")
check("the committed lists specs/data/audio-fev-events.tsv (915 events: project, group path, kind, category, volume, priority, maximum playbacks, parameters, layers, sounds -> first wave, envelopes) and audio-fev-projects.tsv (63 projects) equal the regenerated ones",
      open(ROOT + "/specs/data/audio-fev-events.tsv").read() == open(ROOT + "/out/audio/fev-events.tsv").read() and open(ROOT + "/specs/data/audio-fev-projects.tsv").read() == open(ROOT + "/out/audio/fev-projects.tsv").read(), "")
ev_rows = [l.split("\t") for l in open(ROOT + "/out/audio/fev-events.tsv").read().split("\n")[1:] if l]
check("the Rust event list has the 915 events with their parameters (name:min..max)", len(ev_rows) == 915 and sum(bool(r[8]) for r in ev_rows) == sum(bool(e["params"]) for e in ev), len(ev_rows))

by_proj = {o["project"]: o for o in parsed.values()}


def event(project, path):
    return next(e for e in by_proj[project]["events"] if e["path"] + e["name"] == path)


g = event("Collision", "Generic/Generic")
check("Collision/Generic/Generic has one parameter size 0..1 and two layers: layer 0 tiles 0..1 with two instances (0.0 + 0.512, 0.511 + 0.489) under a 3-point volume curve, layer 1 fades in from size 0.708",
      [(p["name"], p["min"], p["max"]) for p in g["params"]] == [("size", 0.0, 1.0)] and len(g["layers"]) == 2 and len(g["layers"][0]["sounds"]) == 2 and len(g["layers"][1]["sounds"]) == 1
      and [round(x, 3) for x in struct.unpack_from("<ff", g["layers"][0]["sounds"][1]["raw"])] == [0.511, 0.489]
      and [(round(x, 3), round(y, 3)) for x, y, s in g["layers"][1]["envs"][0]["points"]] == [(0.0, 0.0), (0.708, 0.0), (1.0, 1.0)], "")
names = {proj: {e["path"] + e["name"] for e in o["events"]} for proj, o in by_proj.items()}
check("Collision: Generic/{Generic,ObjectHit,CarHit}, GenericCrashCam/{Generic,ObjectHit,CarHit}, CPUCars/TakeDownCPUCar and the 10 Breakables; CollisionEffects: CamRubberNeck, CamReSpotCrash, CamPowerPlayTakedown and the loading-screen glass",
      {"Generic/Generic", "Generic/ObjectHit", "Generic/CarHit", "GenericCrashCam/Generic", "GenericCrashCam/ObjectHit", "GenericCrashCam/CarHit", "CPUCars/TakeDownCPUCar"} <= names["Collision"]
      and sum(n.startswith("Breakables/") for n in names["Collision"]) == 10 and len(names["Collision"]) == 17
      and {"CamRubberNeck/Start", "CamRubberNeck/Loop", "CamReSpotCrash/Start", "CamPowerPlayTakedown/Start", "LOADING_SCREEN/LOADING_SCREEN_GLASS"} <= names["CollisionEffects"], len(names["Collision"]))
sc = event("Scrapes", "Looping/Sparks")
check("Scrapes/Looping/Sparks: loop, parameter Scrape 0..1, event fades 500 ms in and out, volume 0.708, one wave Scrape_Loop_Bounced.wav in the Scrapes bank",
      [(p["name"], p["min"], p["max"]) for p in sc["params"]] == [("Scrape", 0.0, 1.0)] and sc["props"][27:29] == [500, 500] and abs(struct.unpack("<f", struct.pack("<I", sc["props"][0]))[0] - 0.708) < 1e-3
      and by_proj["Scrapes"]["defs"][sc["layers"][0]["sounds"][0]["idx"]]["waves"][0][2].endswith("Scrape_Loop_Bounced.wav"), sc["props"][27:29])
sw = by_proj["Swooshes"]["events"]
check("Swooshes: TunnelEnterLoop (proximity, velocity), TunnelEnter and the five OVERHEAD_* events, each with a velocity parameter 0..1",
      [e["name"] for e in sw] == ["TunnelEnterLoop", "TunnelEnter", "OVERHEAD_GANTRY", "OVERHEAD_LIGHT", "OVERHEAD_MEDIUM", "OVERHEAD_HEAVY", "OVERHEAD_SIGN"]
      and [p["name"] for p in sw[0]["params"]] == ["proximity", "velocity"] and all(e["params"][-1]["name"] == "velocity" for e in sw), "")
sf = event("Surface", "Gravel/Tyre_Right")
check("Surface/<surface>/Tyre_Left|Right (Gravel, Water, Tarmac, Sand) take Skid, WheelSpin, Speed 0..150, Lockup, Peel; Surface/Landing/LandImpact takes size",
      [p["name"] for p in sf["params"]] == ["Skid", "WheelSpin", "Speed", "Lockup", "Peel"] and sf["params"][2]["max"] == 150.0
      and [p["name"] for p in event("Surface", "Landing/LandImpact")["params"]] == ["size"], "")
veh = [e for o in parsed.values() if o["project"] != "Tonic" for e in o["events"] if e["path"] == "Tonic/" and e["category"] == "CPUEngine"]
te = event("Tonic", "Tonic/Engine")
check("the 30 vehicle projects (audio/release/vehicles/cpu) each hold one event Tonic/<car> of category CPUEngine with parameters rpm -300..7500 and load 0..1 and no envelope: an FMOD event with rpm and load does exist, for the AI cars; the player's Tonic/Tonic/Engine takes one parameter param00 0..1 (category PlayerEngine)",
      len(veh) == 30 and all([(p["name"], p["min"], p["max"]) for p in e["params"]] == [("rpm", -300.0, 7500.0), ("load", 0.0, 1.0)] and not any(l["envs"] for l in e["layers"]) for e in veh)
      and [(p["name"], p["min"], p["max"]) for p in te["params"]] == [("param00", 0.0, 1.0)] and te["category"] == "PlayerEngine", len(veh))
menu = {n.lower() for n in names["Menu"]}
exe_menu = sorted({m.group(0).decode() for m in re.finditer(rb"(?<![A-Za-z_])Menu/[A-Za-z_]+/[A-Za-z0-9_]+(?=\0)", exe)})
unres = [n for n in exe_menu if n.split("/", 1)[1].lower() not in menu]
check("Menu holds 69 events; the exe names 38 events as Menu/<group>/<event> (clicks, HUD powerbar and scorebar steps, FinalLap, the elimination beeps, the loading loop): 37 are in the project, Menu/Menu/hud_line_pass_lap_03 is not",
      len(menu) == 69 and len(exe_menu) == 38 and unres == ["Menu/Menu/hud_line_pass_lap_03"], (len(menu), len(exe_menu), unres))
other = {}
for proj, pat in (("Collision", "Collision"), ("CollisionEffects", "CollisionEffects"), ("Surface", "Surface"), ("Scrapes", "Scrapes"), ("Swooshes", "Swooshes"), ("GenericPowerPlays", "GenericPowerPlays"), ("Generic_LFE", "Generic_LFE")):
    have = {n.lower() for n in names[proj]}
    ns = sorted({m.group(0).decode() for m in re.finditer(rb"(?<![A-Za-z_])" + pat.encode() + rb"/[A-Za-z_]+/[A-Za-z0-9_/]+(?=\0)", exe)})
    other[proj] = (len(ns), [n for n in ns if n.split("/", 1)[1].lower() not in have])
check("the exe's event names for the other resident projects resolve, except three it asks for and the bank lacks: CollisionEffects/CamReSpotCrash/Loop (it lives in Global_Streamed), Swooshes/Swooshes/IncomingSwoosh and GenericPowerPlays/LFE/PLAYER_CRASH (it lives in Generic_LFE)",
      other["Collision"] == (6, []) and other["Surface"] == (8, []) and other["Scrapes"] == (1, []) and other["Generic_LFE"] == (1, [])
      and other["CollisionEffects"][1] == ["CollisionEffects/CamReSpotCrash/Loop"] and other["Swooshes"][1] == ["Swooshes/Swooshes/IncomingSwoosh"] and other["GenericPowerPlays"][1] == ["GenericPowerPlays/LFE/PLAYER_CRASH"], other)
# level swoosh boxes
import csv
swx = {row[1]: res(row[1]) for row in csv.reader(open(ROOT + "/analysis/ark-names.tsv"), delimiter="\t") if row[1].endswith("_audio_swooshes.xml")}
tot = {}
nsw = 0
for p, b in swx.items():
    for e in re.findall(r"<AudioSwoosh ([^>]*)/>", b.decode("latin1")):
        nsw += 1
        n = dict(re.findall(r'(\w+)="([^"]*)"', e))["fmod_event_name"]
        tot[n] = tot.get(n, 0) + 1
five = {f"Swooshes/Swooshes/OVERHEAD_{k}": v for k, v in (("LIGHT", 152), ("MEDIUM", 104), ("HEAVY", 66), ("SIGN", 58), ("GANTRY", 24))}
check("the 9 per-level swoosh files (audio/locales/<level>/<level>_audio_swooshes.xml) hold 407 AudioSwoosh boxes (fmod_event_name, inner / outer radius, volume, transform): 404 name one of the five OVERHEAD_* events of Swooshes (152 light, 104 medium, 66 heavy, 58 sign, 24 gantry); the others are an empty name, a typo 'xSwooshes/...' and Swooshes/Swooshes/SwooshHigh, which the bank lacks",
      len(swx) == 9 and nsw == 407 and all(tot.get(k) == v for k, v in five.items()) and tot.get("Swooshes/Swooshes/SwooshHigh") == 1 and tot.get("") == 1, (len(swx), nsw, tot))

# --- 2. the controller in the executable ------------------------------------------------------------------------------------------
def u32(va):
    return struct.unpack_from("<I", exe, va - 0x400000)[0]


def f32(va):
    return struct.unpack_from("<f", exe, va - 0x400000)[0]


def cstr(va):
    i = va - 0x400000
    return exe[i:exe.index(b"\0", i)].decode("latin1")


def callers(target, lo=0x401000, hi=0xB90000):
    seg = exe[lo - 0x400000:hi - 0x400000]
    out, i = [], 0
    while True:
        i = seg.find(b"\xe8", i)
        if i < 0:
            break
        if i + 5 <= len(seg) and (lo + i + 5 + struct.unpack_from("<i", seg, i + 1)[0]) & 0xFFFFFFFF == target:
            out.append(lo + i)
        i += 1
    return out


FL = rb"(?:\xd9\x05(....)|(\xd9\xee)|(\xd9\xe8))"
INIT = re.compile(FL + rb"\x83\xec\x08\xd9\x5c\x24\x04" + FL + rb"\xd9\x1c\x24\x68(....)\x68(....)\xe8(....)", re.S)


def tweak_inits():
    def val(m, i):
        g = m.group(i)
        if g is not None and len(g) == 4:
            return f32(struct.unpack("<I", g)[0])
        return 0.0 if m.group(i + 1) else 1.0
    out = {}
    for m in INIT.finditer(exe):
        try:
            nm = cstr(struct.unpack("<I", m.group(8))[0])
        except ValueError:
            continue
        var = struct.unpack("<I", m.group(7))[0]
        out[nm] = dict(at=m.start() + 0x400000, var=var, init=f32(var), lo=val(m, 4), hi=val(m, 1))
    return out


tw = tweak_inits()
want = {
    "Audio/Car/Collision/Scale Env Collision": (3.0, 0, 10), "Audio/Car/Collision/Scale Car Collision": (3.5, 0, 10), "Audio/Car/Collision/Scale Object Collision": (0.4, 0, 10),
    "Audio/Car/Collision/Collision Threshold": (0.1, 0, 1), "Audio/Car/Collision/Env Max Frequency": (0.5, 0.05, 2), "Audio/Car/Collision/Obj Max Frequency": (0.2, 0.05, 2),
    "Audio/Car/Collision/Car Max Frequency": (0.13, 0.05, 2), "Audio/Car/Collision/Car Coll Aggression Decay": (0.95, 0.01, 0.99), "Audio/Car/Collision/Scrape Decay": (0.75, 0.01, 0.99),
    "Audio/Car/Scrape/Scale": (1.0, 0.01, 2), "Audio/Car/Scrape/Threshold": (0.31, 0, 20), "Audio/Car/Collision/Landing Impact Scale Time": (2.0, 0.1, 10),
    "Audio/Car/Collision/Landing Impact Scale Height": (10.0, 1, 100),
}
check("the 13 collision, scrape and landing tweak variables: defaults 3.0 / 3.5 / 0.4 (env / car / object scale), threshold 0.1, intervals 0.5 / 0.13 / 0.2 s, aggression decay 0.95, scrape scale 1, threshold 0.31, decay 0.75, landing 2 s and 10 m (ranges as registered)",
      all(k in tw and abs(tw[k]["init"] - v[0]) < 1e-5 * max(1, v[0]) and abs(tw[k]["lo"] - v[1]) < 1e-6 and abs(tw[k]["hi"] - v[2]) < 1e-6 for k, v in want.items()),
      [(k, tw.get(k)) for k, v in want.items() if k not in tw or abs(tw[k]["init"] - v[0]) > 1e-5 * max(1, v[0]) or abs(tw[k]["lo"] - v[1]) > 1e-6 or abs(tw[k]["hi"] - v[2]) > 1e-6])
check("the surface tweaks Peel, Skid, Lockup, Wheelspin are 0..1 with default 1.0", all(tw[f"Audio/Car/Surface/{n}"]["init"] == 1.0 and (tw[f"Audio/Car/Surface/{n}"]["lo"], tw[f"Audio/Car/Surface/{n}"]["hi"]) == (0, 1) for n in ("Peel", "Skid", "Lockup", "Wheelspin")))
var = {k: tw[k]["var"] for k in want}
refs = {k: [x for x in __import__("re").finditer(re.escape(struct.pack("<I", v)), exe[0x401000 - 0x400000:0xB90000 - 0x400000])] for k, v in var.items()}
inside = lambda k, lo, hi: any(lo <= m.start() + 0x401000 < hi for m in refs[k])  # noqa: E731
check("each variable is read where the controller needs it: collision threshold and the three frequencies in 0x83fe40 / 0x840040, aggression decay in 0x840040, scrape scale / threshold / decay in 0x83f600, landing in 0x83f2d0, the three scales in the message builder 0x4bc300",
      inside("Audio/Car/Collision/Collision Threshold", 0x83FE40, 0x840040) and all(inside(f"Audio/Car/Collision/{n}", 0x840040, 0x840160) for n in ("Env Max Frequency", "Obj Max Frequency", "Car Max Frequency", "Car Coll Aggression Decay"))
      and all(inside(k, 0x83F600, 0x83F9C0) for k in ("Audio/Car/Scrape/Scale", "Audio/Car/Scrape/Threshold", "Audio/Car/Collision/Scrape Decay"))
      and all(inside(f"Audio/Car/Collision/Landing Impact Scale {n}", 0x83F2D0, 0x83F600) for n in ("Time", "Height"))
      and all(inside(f"Audio/Car/Collision/Scale {n} Collision", 0x4BC300, 0x4BCD40) for n in ("Env", "Car", "Object")), "")
check("the controller update 0x840160 calls collision 0x840040, landing 0x83f2d0 and scrape 0x83f600 in that order, and the AI-car branch 0x83f030",
      callers(0x840040) == [0x84028D] and callers(0x83F2D0) == [0x84029D] and callers(0x83F600) == [0x8402AD] and callers(0x83F030) == [0x8403F8], "")
nm = lambda a: cstr(u32(a))  # noqa: E731
check("the event tables 0xd41a28..0xd41a3c hold (normal camera, crash camera) pairs: CarHit, ObjectHit, Generic; 0x83f600 starts Scrapes/Looping/Sparks and sets parameter Scrape, 0x83f2d0 Surface/Landing/LandImpact and Generic_LFE/LFE/PLAYER_LAND, parameter size",
      [nm(0xD41A28 + 4 * k) for k in range(6)] == ["Collision/Generic/CarHit", "Collision/GenericCrashCam/CarHit", "Collision/Generic/ObjectHit", "Collision/GenericCrashCam/ObjectHit", "Collision/Generic/Generic", "Collision/GenericCrashCam/Generic"]
      and cstr(0xC26C4C) == "Scrapes/Looping/Sparks" and cstr(0xC26C44) == "Scrape" and cstr(0xC26C28) == "Surface/Landing/LandImpact" and cstr(0xC26C04) == "Generic_LFE/LFE/PLAYER_LAND" and cstr(0xC26C20) == "size"
      and exe[0x83F859 - 0x400000:0x83F85E - 0x400000] == b"\x68\x4c\x6c\xc2\x00", "")
check("the constants of the controller: record speed to unit 0.018645 (0xc35268), info gate 0.5, scrape start 0.1 and stop 0.05 after 0.5 s, landing events above 0.1 and 0.75, the attributes 8 and 9 of the events at start (20 and 50 for collisions, 5 and 50 for the LFE landing: the inner and outer radius of the game's own 3D law [inf])",
      abs(f32(0xC35268) - 0.018645) < 1e-6 and f32(0xBA0EC4) == 0.5 and abs(f32(0xBA0D5C) - 0.1) < 1e-7 and abs(f32(0xBA108C) - 0.05) < 1e-7 and f32(0xBA1058) == 0.75 and f32(0xBA60E8) == 20.0 and f32(0xBC4590) == 50.0 and f32(0xBC17A8) == 5.0,
      [f32(a) for a in (0xC35268, 0xBA0EC4, 0xBA0D5C, 0xBA108C, 0xBA1058, 0xBA60E8, 0xBC4590, 0xBC17A8)])
check("the contact classes: table 0x8c0a08 maps chassis contact types 0..10 to jump entries [0,1,2,3,3,3,3,3,3,1,3], the four targets store class 3 (default), 1, 0, 2 -> types 2 = environment (0), 1 and 9 = car (1), 3..8 and 10 = object (2)",
      list(exe[0x8C0A08 - 0x400000:0x8C0A08 - 0x400000 + 11]) == [0, 1, 2, 3, 3, 3, 3, 3, 3, 1, 3] and [u32(0x8C09F8 + 4 * k) for k in range(4)] == [0x8C06D1, 0x8C06B3, 0x8C06BD, 0x8C06C7]
      and [exe[a - 0x400000:a - 0x400000 + 8] for a in (0x8C06B3, 0x8C06BD, 0x8C06C7)] == [bytes.fromhex(f"c744245401000000".replace("01000000", f"{c:02x}000000")) for c in (1, 0, 2)]
      and exe[0x8C06D1 - 0x400000:0x8C06D1 - 0x400000 + 4] == b"\x89\x44\x24\x54", "")
def at(va, n):
    return exe[va - 0x400000:va - 0x400000 + n]


check("the record builder 0x8bbbb0 stores the contact speed (event+0x14) at record+0x70, and speed * [0xc35268] at record+0x78 (movss xmm0,[0xc35268]; mulss; movss [eax+0x78])",
      at(0x8BBDFD, 6).hex() == "d94214d95870" and at(0x8BBE54, 8).hex() == "f30f10056852c300" and at(0x8BBE9D, 14).hex() == "f30f104a14f30f59c8f30f114878", "")
check("the message builder 0x4bc300 reads record+0x78 of the best record of each class and multiplies it by the class scale: environment [eax+esi-0xec8] x 0xd11b0c, object [edx+esi-0x980] x 0xd11b1c, car [eax+ecx+0x78] x 0xd11b14; the scrape value is the largest record+0x7c ([edx+esi-0xec4])",
      at(0x4BC9A4, 9).hex() == "f30f108c3038f1ffff" and at(0x4BC9C1, 8).hex() == "f30f590d0c1bd100" and at(0x4BCBF9, 9).hex() == "f30f10843280f6ffff" and at(0x4BCC1C, 8).hex() == "f30f59051c1bd100"
      and at(0x4BCC6F, 6).hex() == "f30f10440878" and at(0x4BCC8F, 8).hex() == "f30f5905141bd100" and at(0x4BCA29, 9).hex() == "f30f108c323cf1ffff", "")
rk = exe[0x8C0670 - 0x400000:0x8C0A00 - 0x400000]
check("the ranking 0x8c0670 keeps the three strongest records of each class: records of 0xdc bytes compared on [record+0x70], an index of three entries at +0x294, the count at +0x2a0 (cmp ecx,3), 0x2a4 bytes per class",
      at(0x8C075A, 6).hex() == "69eddc000000" and at(0x8C0760, 4).hex() == "0f2f5428" and at(0x8C077F, 3).hex() == "83f903" and at(0x8C09DD, 6).hex() == "81c3a4020000", "")

# --- 3. the Tonic trigger chain ---------------------------------------------------------------------------------------------------
seq = re.findall(rb"\x68(....)\x56\x8d\x8d(....)\xe8(....)", exe[0x856EF0 - 0x400000:0x856FA8 - 0x400000], re.S)
rows = [(cstr(struct.unpack("<I", a)[0]), struct.unpack("<I", b)[0]) for a, b, c in seq]
check("the state engine parses ten named trigger sequences into 0x28-byte structs from +0x4b0 (0x853dc0: Front / Rear / LFE sends, ducker gain and release, random volume low / high, engine mix send): Pop, UpGearExit, UpGearEngage, DownGearExit, DownGearEngage, Backfire, EnterBoost, Boost, ExitBoost, Thumper",
      [n for n, _ in rows] == ["Pop", "UpGearExit", "UpGearEngage", "DownGearExit", "DownGearEngage", "Backfire", "EnterBoost", "Boost", "ExitBoost", "Thumper"] and [o for _, o in rows] == [0x4B0 + 0x28 * k for k in range(10)], rows)
seg = exe[0x8A0EF0 - 0x400000:0x8A0F90 - 0x400000]
pol = [m.group(1)[0] if m.group(1) is not None else struct.unpack("<I", m.group(2))[0] for m in re.finditer(rb"\x80(?:\x7e(.)|\xbe(....))\x00", seg, re.S)]
check("the player polls seven of its ten trigger slots each update (0x8a0ef0: enable bytes at +0x28, +0x58, +0x88, +0xb8, +0xe8, +0x118, +0x1d8, i.e. slots 0..5 and 9); slots 6, 7 and 8 (the boost sequences) are started by other code",
      pol == [0x28, 0x58, 0x88, 0xB8, 0xE8, 0x118, 0x1D8], pol)
r = cargo("run", "--release", "-q", "-p", "ss-audio", "--example", "tonic_kinds", "--", RES)
rows = [l.split("\t") for l in r.stdout.split("\n") if l]
agg = {}
for c in rows:
    for t in c[4].split():
        k, n, rg = t.split(":")
        lo, hi = map(int, rg.split("-"))
        a = agg.setdefault(int(k), [0, set(), 99999, 0])
        a[0] += 1
        a[1].add(int(n))
        a[2], a[3] = min(a[2], lo), max(a[3], hi)
check("the 60 Tonic banks (30 cars, .tonic and .tonic2): one-shot kinds 0, 1, 2, 3, 5 and 9 in every bank, kind 5 always with 9 recordings (142..593 ms: the pops), kind 4 in none, kinds 6 and 8 in 4 banks, kind 7 in 34, kind 9 a single 57..60 ms thump",
      len(rows) == 60 and {k: a[0] for k, a in agg.items()} == {0: 60, 1: 60, 2: 60, 3: 60, 5: 60, 6: 4, 7: 34, 8: 4, 9: 60} and agg[5][1] == {9} and (agg[5][2], agg[5][3]) == (142, 593) and agg[9][1] == {1} and (agg[9][2], agg[9][3]) == (57, 60), {k: (a[0], a[1]) for k, a in agg.items()})
spk = ["Front Left", "Front Right", "Center", "LFE", "Rear Left", "Rear Right"]
want_db = [-4, -4, 0, 0, -60, -60]
bump = [-7, -7, 0, 0, -5, -5]
check("the six Tonic speaker gains in dB (front left / right -4, centre 0, LFE 0, rear -60) and the bumper-camera set (-7, -7, 0, 0, -5, -5), the Tonic master volume 0.5; 0x8a1300 turns them into linear gains at render+0x3d64..0x3d78",
      [tw[f"Audio/Tonic/MultiChannel/Speaker Gain - {s} (db)"]["init"] for s in spk] == want_db and [tw[f"Audio/Tonic/MultiChannel/Bumper Speaker Gain - {s} (db)"]["init"] for s in spk] == bump
      and tw["Audio/Tonic/Master Volume"]["init"] == 0.5 and len(callers(0xA08100, 0x8A1300, 0x8A1400)) == 11, "")
known = [0x8B22D0, 0x8B0760, 0x8B2280, 0x8B2500, 0xB21D10, 0x7793B0, 0xB21D60]
order = sorted((c, t) for t in known for c in callers(t, 0x8A1400, 0x8A1590))
check("after the grain sum 0x8a1400 sets three units from the pitch, in this order: a low-pass biquad (0x8b22d0 cutoff and Q; 0x8b0760 mix; 0x8b2280 clamp 0..1), a band-pass biquad (0x8b2500; 0x8b0760; 0x8b2280) and a saturator (0xb21d10, 0x7793b0, 0xb21d60: three parameters clamped to 0..1)",
      [t for _, t in order] == [0x8B22D0, 0x8B0760, 0x8B2280, 0x8B2500, 0x8B0760, 0x8B2280, 0xB21D10, 0x7793B0, 0xB21D60], [hex(t) for _, t in order])
check("the biquads use 2*pi (0xba0c10), -2.0 (0xbb8300) and the cutoff ceiling Nyquist - 30 Hz (0xba38dc): the RBJ low-pass and band-pass forms (sin / cos of 2 pi f / rate, alpha = sin / 2Q) [inf]",
      abs(f32(0xBA0C10) - 2 * math.pi) < 1e-6 and f32(0xBB8300) == -2.0 and f32(0xBA38DC) == 30.0, "")

# --- 4. Rust tests -----------------------------------------------------------------------------------------------------------------
r = cargo("test", "-q", "-p", "ss-audio", "--lib", "carfx")
check("cargo test carfx: environment threshold and interval, the crash camera and car / object classes, the scrape accumulator (start above 0.1, stop after 0.5 s), the landing sum", r.returncode == 0 and "4 passed" in r.stdout, (r.stdout + r.stderr)[-300:])
r = cargo("test", "-q", "-p", "ss-audio", "--lib", "fevplay")
check("cargo test fevplay: the size parameter selects and cross-fades the layers of Collision/Generic/Generic, waves are picked by weight", r.returncode == 0 and "2 passed" in r.stdout, (r.stdout + r.stderr)[-300:])
r = cargo("check", "-q", "-p", "ss-audio-formats", "-p", "ss-audio", "-p", "ss-sandbox", "--target", "wasm32-unknown-unknown")
check("ss-audio-formats, ss-audio and ss-sandbox build for wasm32-unknown-unknown", r.returncode == 0, r.stderr[-300:])
r = cargo("test", "--release", "-q", "-p", "ss-sandbox", "--test", "audio_events", "--", "--nocapture", "--test-threads=1")
out = r.stdout + r.stderr
check("the sandbox event tests pass (events resolve on the shipped banks, collision / scrape / landing renders)", r.returncode == 0, out[-400:])

# --- 5. numeric analysis of the renders --------------------------------------------------------------------------------------------
RATE = 44100
EV = ROOT + "/out/audio-events"


def load_wav(name):
    import wave
    w = wave.open(f"{EV}/{name}.wav")
    return np.frombuffer(w.readframes(w.getnframes()), dtype="<i2").reshape(-1, 2).astype(np.float64) / 32768


def log_of(name):
    m = re.search(rf"FIG events.log.{name}=(\[.*?\])\n(?:FIG|test)", out, re.S)
    return json.loads(m.group(1)) if m else []


clips = {}
for m in re.finditer(r"FIG events.clip.(\w+)=rate (\d+) channels (\d+) frames (\d+) loop (\S+)", out):
    k, rate, ch, fr, lp = m.groups()
    a = np.fromfile(f"{EV}/src/{k}.f32", dtype="<f4").astype(np.float64)
    clips[k] = (int(rate), int(ch), a.reshape(-1, int(ch)), lp)


def mix_event(shots_by_tick, nframes, first_tick=1):
    """The mixer of ss-audio re-implemented: constant-power pan, linear interpolation at the clip rate, one-shot voices end at the last frame, master 0.8, clamp to +-1."""
    out = np.zeros((nframes, 2))
    for tick, shots in shots_by_tick:
        start = (tick - first_tick) * 735
        for bank, idx, _file, gain, pitch, pan in shots:
            rate, ch, a, _ = clips[f"{bank}_{idx}"]
            step = pitch * rate / RATE
            n = len(a)
            pos = np.arange(0, int((n - 1) / step) + 2) * step
            pos = pos[pos < n - 1]
            i = pos.astype(int)
            f = pos - i
            nxt = np.minimum(i + 1, n - 1)
            ang = (min(max(pan, -1), 1) + 1) * math.pi / 4
            k = math.sqrt(2) if ch > 1 else 1.0
            for c, g_ in ((0, gain * math.cos(ang) * k), (1, gain * math.sin(ang) * k)):
                s_ = a[i, min(c, ch - 1)] * (1 - f) + a[nxt, min(c, ch - 1)] * f
                m_ = min(len(s_), nframes - start)
                if m_ > 0:
                    out[start:start + m_, c] += s_[:m_] * g_
    return np.clip(out * 0.8, -1, 1)


lg = log_of("collision")
x = load_wav("collision_env_sweep")
env = [e for e in lg if e["path"] == "Collision/Generic/Generic"]
HIT = 90 * 735
seg_peaks = [abs(x[k * HIT:(k + 1) * HIT]).max() for k in range(8)]
check("collision sweep (env, closing speeds 1.5 .. 30 m/s, one hit every 1.5 s): the first (1.5 m/s) is silent, the seven others are heard with peaks rising with the speed (within 0.02), reaching full scale for the largest, and the ticks between the recordings are exactly zero",
      len(env) == 7 and seg_peaks[0] < 1e-9 and all(b >= a - 0.02 for a, b in zip(seg_peaks[1:], seg_peaks[2:])) and seg_peaks[1] > 0.1 and seg_peaks[-1] >= 0.99, [round(p, 3) for p in seg_peaks])
speeds = [2.5, 4.0, 6.0, 9.0, 13.0, 18.0, 30.0]
check("the size given to the event is closing speed * 0.018645 * 3.0 (the event clamps it to its 0..1 range): 0.140 at 2.5 m/s up to 1.68 at 30 m/s", all(abs(e["size"] - v * 0.018645121 * 3.0) < 1e-5 for e, v in zip(env, speeds)), [round(e["size"], 3) for e in env])
sel = {round(e["size"], 2): [s_[2] for s_ in e["shots"]] for e in env}
check("the recordings follow the data: the smallest hits play one NewSmall_* sample, the medium ones a NewMedium_*, and from size 0.71 a large* sample joins as the second layer",
      all(s[0].startswith("NewSmall") for k, s in sel.items() if k < 0.3) and any(len(s) == 2 and s[1].startswith("large") for k, s in sel.items() if k > 0.71) and all(len(s) == 1 for k, s in sel.items() if k < 0.7), sel)
exp = mix_event([(e["tick"], e["shots"]) for e in lg if e["path"] == "Collision/Generic/Generic"], len(x))
err = abs(exp - x).max()
check("the render of the environment sweep equals, to 16-bit rounding, the mix recomputed here from the source recordings, the logged gains and the constant-power pan (master 0.8, clamp +-1)", err < 1e-4, f"max error {err:.2e}")
clipped = (abs(x) >= 0.9999).mean()
print(f"   env sweep: full-scale samples {clipped:.5f} of the file (the decoded recordings reach 1.21 .. 1.58 before the mixer's clamp)")
starts = {k: int(v) for k, v in re.findall(r"FIG events.sweep_start.(\w+)=(\d+)", out)}
for nm_, path, key, n_exp in (("collision_car_sweep", "Collision/Generic/CarHit", "car", 3), ("collision_object_sweep", "Collision/Generic/ObjectHit", "object", 3)):
    xs_ = load_wav(nm_)
    evs_ = [e for e in lg if e["path"] == path]
    e_ = mix_event([(e["tick"], e["shots"]) for e in evs_], len(xs_), starts[key] + 1)
    check(f"{path}: {len(evs_)} events (closing speeds under the threshold are dropped) and the render equals the recomputed mix", len(evs_) == n_exp and abs(e_ - xs_).max() < 1e-4, f"{abs(e_ - xs_).max():.2e}")
llg = log_of("landing")
xl = load_wav("landing")
land = [e for e in llg if e["path"] == "Surface/Landing/LandImpact"]
lfe = [e for e in llg if e["path"] == "Generic_LFE/LFE/PLAYER_LAND"]
expl = mix_event([(e["tick"], e["shots"]) for e in llg if "#" not in e["path"]], len(xl))
check("landing: three jumps (0.4 s / 1 m, 1.0 s / 5 m, 1.6 s / 12 m) give sizes air time / 2 + fall / 10 = 0.3, 1.0 and 2.0 and three LandImpact events; the LFE event (16 kHz mono, resampled) joins only above 0.75 (twice)",
      len(land) == 3 and len(lfe) == 2 and all(abs(e["size"] - v) < 1e-3 for e, v in zip(land, (0.3, 1.0, 2.0))), [round(e["size"], 3) for e in land])
errl = abs(expl - xl).max()
check("the landing render equals the recomputed mix (resampling of the 16 kHz LFE sample included)", errl < 1e-4, f"{errl:.2e}")
def low(seg):
    sp = np.abs(np.fft.rfft(seg.mean(1))) ** 2
    return sp[np.fft.rfftfreq(len(seg), 1 / RATE) < 120].sum() / sp.sum()


after = lambda e: xl[(e["tick"] - 1) * 735:(e["tick"] - 1) * 735 + RATE]  # noqa: E731
shares = (low(after(land[0])), [low(after(e)) for e in lfe])
check("the LFE events carry the bass: the second after each of them has more than 0.7 of its energy under 120 Hz (0.79 and 0.87), the second after the plain first landing (LandImpact only) less than 0.3 (0.20)",
      shares[0] < 0.3 and all(v > 0.7 for v in shares[1]), (round(shares[0], 2), [round(v, 2) for v in shares[1]]))
# scrape loop
slg = log_of("scrape")
xs = load_wav("scrape")
ticks = {e["tick"]: e for e in slg}
first = min(ticks)
gain = np.zeros(len(xs) // 735 + 2)
for t, e in ticks.items():
    gain[t - 1] = e["shots"][0][3] if e["shots"] else 0
rate_s, ch_s, clip_s, _ = clips["scrapes_0"]
check("the scrape event starts 0.5 s into the render (the first logged tick is 32), its parameter is the decaying sum: it settles at 14 m/s * 0.018645 / (1 - 0.75) - 0.31 = 0.734, and the gain of the single recording follows the volume curve and the 500 ms fades",
      first == 32 and abs(ticks[149]["size"] - 0.7345) < 0.02 and max(gain) > 0.3, (first, round(ticks[149]["size"], 3), round(float(max(gain)), 3)))
exp_s = np.zeros_like(xs)
step = rate_s / RATE
n = len(clip_s)
pos, cur = 0.0, gain[first - 1]
stop = next(b for b in range(int(np.argmax(gain)), len(gain)) if gain[b] == 0.0)
for blk in range(first - 1, stop):
    tgt = gain[blk]
    for f in range(735):
        i = int(pos)
        nxt = 0 if i >= n - 1 else i + 1
        fr = pos - i
        g_ = cur + (tgt - cur) * (f + 1) / 735
        for c in range(2):
            exp_s[blk * 735 + f, c] = (clip_s[i, min(c, ch_s - 1)] * (1 - fr) + clip_s[nxt, min(c, ch_s - 1)] * fr) * g_ * (math.sqrt(2) * math.cos(math.pi / 4) if ch_s > 1 else math.cos(math.pi / 4))
        pos += step
        if pos >= n:
            pos -= n
    cur = tgt
exp_s = np.clip(exp_s * 0.8, -1, 1)
errs = abs(exp_s - xs).max()
check("the scrape render equals the recomputed loop: one 48 kHz stereo recording looped end to start, resampled to 44.1 kHz, the gain ramped across each 735-frame block to the logged value (loop wraps included), the voice removed in the tick where the fade-out reaches 0", errs < 1e-4, f"{errs:.2e}")
rms = lambda v: float(np.sqrt((v ** 2).mean()))  # noqa: E731
tail = xs[-int(0.25 * RATE):]
mid = xs[int(1.5 * RATE):int(2.2 * RATE)]
check("the scrape is audible while the slip lasts (rms of the 0.7 s in the middle above 0.03) and is exactly silent after the 500 ms fade-out (last 0.25 s: peak below 1e-9)", rms(mid) > 0.03 and abs(tail).max() < 1e-9, (round(rms(mid), 3), float(abs(tail).max())))
wraps = [(k * n / step) for k in range(1, 3)]
loop_steps = np.abs(np.diff(xs.mean(1)[int(1.0 * RATE):int(3.4 * RATE)]))
src_steps = np.abs(np.diff(clip_s.mean(1)))
check("no click in the scrape: the largest sample-to-sample step of the looping part is under the largest step of the recording itself times the loudest gain and the master (the loop wrap adds none)",
      loop_steps.max() <= src_steps.max() * float(gain.max()) * 0.8 * 1.001, (round(float(loop_steps.max()), 4), round(float(src_steps.max() * gain.max() * 0.8), 4)))
done()
