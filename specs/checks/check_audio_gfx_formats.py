"""SPEC formats-1: the audio and UI data formats parsed by the ss-audio-formats and ss-gfx-formats crates.

  - FSB4 sample banks: header and sample-header layout, SYNC extensions, 32-byte payload alignment, codec (all MPEG Layer II)
  - MPEG decode references (ffmpeg, when installed) for the Rust decoder tests
  - FEV1 event projects: banks, categories, groups, events, sound definitions, link to the FSB samples
  - DynamicMixer.xml and Engine_States.xml structure
  - GFX v8 containers: tags, sprites, ActionScript 1/2 bytecode  (second half of this file)
"""
import collections
import glob
import os
import re
import shutil
import struct
import subprocess
import sys
import xml.etree.ElementTree as ET

from common import GAME, ROOT, check, done, hash_path

AUDIO = GAME + "/data/audio/release"
OUT = ROOT + "/out/resident"
if not os.path.isdir(AUDIO) or not os.path.isdir(OUT):
    print("SKIP game data or out/ absent")
    sys.exit(0)

# --- 1. FSB4 -----------------------------------------------------------------------------------------------------
SHDR = "<H30sIIIIIIHhHHffiHh"


def read_fsb(path):
    f = open(path, "rb")
    h = f.read(0x30)
    magic, n, sh, dsz, ver, hmode = struct.unpack_from("<4sIIIII", h)
    hd = f.read(sh)
    samples, o, off = [], 0, 0
    for _ in range(n):
        size = struct.unpack_from("<H", hd, o)[0]
        s = struct.unpack_from(SHDR, hd, o)
        extra = hd[o + 0x50:o + size]
        sync = list(struct.unpack_from(f"<{struct.unpack_from('<I', extra, 4)[0]}I", extra, 8)) if extra else []
        samples.append(dict(size=size, name=s[1].split(b"\0")[0].decode("latin-1"), length=s[2], comp=s[3], ls=s[4], le=s[5],
                            mode=s[6], freq=s[7], vol=s[8], pan=s[9], pri=s[10], ch=s[11], dmin=s[12], dmax=s[13],
                            extra=extra, sync=sync, off=off))
        off += (s[3] + 31) // 32 * 32
        o += size
    return dict(path=path, magic=magic, n=n, sh=sh, dsz=dsz, ver=ver, hmode=hmode, link=h[0x18:0x20], samples=samples,
                fsize=os.path.getsize(path), hdr_end=o)


def payload(fsb, i, n=None):
    s = fsb["samples"][i]
    with open(fsb["path"], "rb") as f:
        f.seek(0x30 + fsb["sh"] + s["off"])
        return f.read(s["comp"] if n is None else n)


fsbs = {os.path.relpath(p, AUDIO): read_fsb(p) for p in sorted(glob.glob(AUDIO + "/**/*.fsb", recursive=True))}
allsamples = [(k, i, s) for k, f in fsbs.items() for i, s in enumerate(f["samples"])]
check("15 FSB4 banks, 422 samples", len(fsbs) == 15 and len(allsamples) == 422 and all(f["magic"] == b"FSB4" for f in fsbs.values()),
      f"{len(fsbs)} {len(allsamples)}")
check("every bank: 0x30 + sample-header block + data block == file size; version 0x40000, header mode 0x40",
      all(0x30 + f["sh"] + f["dsz"] == f["fsize"] and f["ver"] == 0x40000 and f["hmode"] == 0x40 for f in fsbs.values()), "")
def hdr_pad(f):
    with open(f["path"], "rb") as fh:
        fh.seek(0x30 + f["hdr_end"])
        return fh.read(f["sh"] - f["hdr_end"])


check("sample headers (variable size) fill the header block, then zero padding so that the data block starts on a 32-byte boundary (pad 0 for 8 banks, 12 for 2, 16 for 5)",
      all(0 <= f["sh"] - f["hdr_end"] < 32 and not any(hdr_pad(f)) and (0x30 + f["sh"]) % 32 == 0 for f in fsbs.values())
      and sorted(f["sh"] - f["hdr_end"] for f in fsbs.values()) == [0] * 8 + [12, 12, 16, 16, 16, 16, 16], "")
sizes = collections.Counter(s["size"] for _, _, s in allsamples)
check("sample header sizes: 0x50 for 292 samples, larger for the 130 with a SYNC extension (80 + 8 + 4n)",
      sizes[80] == 292 and all(s["size"] == 80 + (8 + 4 * len(s["sync"]) if s["sync"] else 0) for _, _, s in allsamples)
      and all(s["extra"][:4] == b"SYNC" for _, _, s in allsamples if s["extra"]), str(dict(sizes)))
check("payload offsets: cumulative sum of compressed sizes rounded up to 32 bytes; slack per bank < 32 bytes x samples, data block ends within 32 bytes of the last payload",
      all(0 <= f["dsz"] - (f["samples"][-1]["off"] + f["samples"][-1]["comp"]) < 32 for f in fsbs.values()), "")
check("constant fields: volume 255, pan 128, priority 128, distances 1.0 / 10000.0, variable freq/vol/pan 0",
      all((s["vol"], s["pan"], s["pri"], s["dmin"], s["dmax"]) == (255, 128, 128, 1.0, 10000.0) for _, _, s in allsamples), "")
check("channel count matches mode bit 0x40 (stereo) / 0x20 (mono); modes: 0x42220 mono 112, 0x42240 stereo 180, 0x80046240 stereo-or-mono looping 130",
      all(s["ch"] == (2 if s["mode"] & 0x40 else 1) and s["mode"] & 0x60 in (0x20, 0x40) for _, _, s in allsamples)
      and collections.Counter(s["mode"] for _, _, s in allsamples) == {0x42220: 112, 0x42240: 180, 0x80046240: 130}, "")
check("mode bit 31 (loop) <=> the sample has SYNC points (130 samples)",
      all(bool(s["mode"] >> 31) == bool(s["sync"]) for _, _, s in allsamples) and sum(1 for _, _, s in allsamples if s["sync"]) == 130, "")
check("loop end == length - 1 for 416 of 422 samples; loop start is 0 for every non-looping sample but one",
      sum(s["le"] == s["length"] - 1 for _, _, s in allsamples) == 416 and sum(s["ls"] != 0 for _, _, s in allsamples if not s["mode"] >> 31) == 5, str(sum(s["le"] == s["length"] - 1 for _, _, s in allsamples)))

# --- 2. codec: MPEG audio Layer II ------------------------------------------------------------------------------
BR1 = [0, 32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384]
BR2 = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160]


def mpeg_frames(b):
    p, out = 0, []
    while p + 4 <= len(b) and b[p] == 0xFF and b[p + 1] & 0xE0 == 0xE0:
        ver, lay = (b[p + 1] >> 3) & 3, (b[p + 1] >> 1) & 3
        bi, si = b[p + 2] >> 4, (b[p + 2] >> 2) & 3
        if lay != 2 or ver not in (2, 3) or bi in (0, 15) or si == 3:
            break
        sr = [44100, 48000, 32000][si] // (1 if ver == 3 else 2)
        n = 144 * (BR1 if ver == 3 else BR2)[bi] * 1000 // sr + ((b[p + 2] >> 1) & 1)
        if p + n > len(b):
            break
        out.append((ver, sr, p, n, b[p + 3] >> 6))
        p += n
    return out, p


codec = collections.Counter()
bad = []
for k, f in fsbs.items():
    for i, s in enumerate(f["samples"]):
        d = payload(f, i)
        fr, end = mpeg_frames(d)
        ok = fr and len(fr) * 1152 == s["length"] and fr[0][1] == s["freq"] and (fr[0][4] == 3) == (s["ch"] == 1) and end == len(d)
        codec[(fr[0][0], fr[0][1]) if fr else None] += 1
        if not ok:
            bad.append((k, i, s["name"], len(fr), s["length"], end, len(d)))
check("all 422 payloads are MPEG Layer II streams: frames x 1152 == length, sample rate == default frequency, mono/stereo == channels, frames fill the payload",
      not bad, str(bad[:3]))
check("MPEG versions and rates: MPEG-1 44100 (369), 48000 (43), 32000 (2); MPEG-2 22050 (8)",
      codec == {(3, 44100): 369, (3, 48000): 43, (3, 32000): 2, (2, 22050): 8}, str(dict(codec)))
check("no IMA ADPCM / PCM sample: mode bit 0x400000 never set", not any(s["mode"] & 0x400000 for _, _, s in allsamples), "")

# decoder references (ffmpeg): (bank, sample index, frames, rms, peak) of the Rust test
REFS = [("genericpowerplays/debug_genericpowerplays.fsb", 7), ("genericpowerplays/debug_genericpowerplays.fsb", 11),
        ("genericpowerplays/debug_genericpowerplays.fsb", 29), ("genericpowerplays/debug_genericpowerplays.fsb", 14),
        ("particles/debug_particles.fsb", 10), ("collision/debug_collision.fsb", 21), ("global/global_streamed.fsb", 42),
        ("music/music.fsb", 32)]
check("decoder reference samples cover mono and stereo at 22050, 32000, 44100, 48000 Hz",
      sorted((fsbs[k]["samples"][i]["freq"], fsbs[k]["samples"][i]["ch"]) for k, i in REFS)
      == [(22050, 1), (22050, 2), (32000, 1), (32000, 2), (44100, 1), (44100, 2), (48000, 1), (48000, 2)], "")
if shutil.which("ffmpeg"):
    try:
        import numpy as np
    except ImportError:
        np = None
    if np is not None:
        got = []
        for k, i in REFS:
            r = subprocess.run(["ffmpeg", "-v", "error", "-f", "mp3", "-i", "-", "-f", "s16le", "-"], input=payload(fsbs[k], i), capture_output=True)
            a = np.frombuffer(r.stdout, dtype="<i2").astype(np.float64)
            ch = fsbs[k]["samples"][i]["ch"]
            got.append((len(a) // ch, round(float(np.sqrt((a ** 2).mean())), 3), int(np.abs(a).max())))
        print("REF", got)
        check("ffmpeg decodes the 8 reference samples to the frames/RMS/peak locked in ss-audio-formats/tests/real_data.rs",
              got == [(21888, 7477.233, 26158), (24192, 3626.246, 24895), (114048, 9592.304, 32585), (127872, 10832.845, 32768),
                      (11520, 6801.573, 32767), (16128, 9532.44, 32768), (240768, 5384.872, 32768), (387072, 8333.84, 32768)], str(got))
else:
    print("SKIP ffmpeg not installed: decoder references not re-measured")

# --- 3. FEV1 -------------------------------------------------------------------------------------------------------


class R:
    def __init__(s, d):
        s.d, s.p = d, 0

    def u32(s):
        s.p += 4
        return struct.unpack_from("<I", s.d, s.p - 4)[0]

    def f32(s):
        s.p += 4
        return struct.unpack_from("<f", s.d, s.p - 4)[0]

    def raw(s, n):
        s.p += n
        return s.d[s.p - n:s.p]

    def str(s):
        n = s.u32()
        b = s.raw(n)
        assert b[-1] == 0 and 0 not in b[:-1], (s.p, b)
        return b[:-1].decode("latin-1")


def read_fev(path):
    d = open(path, "rb").read()
    r = R(d)
    assert r.raw(4) == b"FEV1"
    version, ha, hb = r.u32(), r.u32(), r.u32()
    proj = r.str()
    banks = [dict(flags=r.u32(), maxs=r.u32(), link=r.raw(8), name=r.str()) for _ in range(r.u32())]
    cats = []

    def cat():
        n = r.str()
        cats.append(n)
        r.f32(), r.f32(), r.u32(), r.u32()
        for _ in range(r.u32()):
            cat()
    cat()
    pats = [(len(c) + 1).to_bytes(4, "little") + c.encode() + b"\0" for c in cats]
    groups = []

    def group(depth):
        name, res, nchild, nev = r.str(), r.u32(), r.u32(), r.u32()
        g = dict(name=name, res=res, events=[], children=[], depth=depth)
        for _ in range(nev):
            kind, ename, guid = r.u32(), r.str(), r.raw(16)
            props = struct.unpack("<34I", r.raw(0x88))
            hits = [(i, c) for c, pt in zip(cats, pats) if (i := d.find(pt, r.p)) >= 0]
            i, c = min(hits)
            tail = d[r.p:i]
            r.p = i
            r.str()
            g["events"].append(dict(kind=kind, name=ename, guid=guid, props=props, tail=tail, cat=c))
        for _ in range(nchild):
            g["children"].append(group(depth + 1))
        return g
    for _ in range(r.u32()):
        groups.append(group(0))
    n = r.u32()
    unk = [r.raw(64) for _ in range(n)]
    sds = []
    for _ in range(r.u32()):
        nm, pm, nw = r.str(), r.u32(), r.u32()
        ws = [dict(flags=r.u32(), weight=r.u32(), file=r.str(), bank=r.str(), idx=r.u32(), ms=r.u32()) for _ in range(nw)]
        sds.append(dict(name=nm, mode=pm, waves=ws))
    return dict(path=path, d=d, version=version, ha=ha, hb=hb, proj=proj, banks=banks, cats=cats, groups=groups, unk=unk, sds=sds,
                trailer=d[r.p:])


fevs = {os.path.relpath(p, AUDIO): read_fev(p) for p in sorted(glob.glob(AUDIO + "/*/*.fev"))}


def events(g):
    return g["events"] + [e for c in g["children"] for e in events(c)]


check("7 FEV1 files, version word 0x3d0000, one bank each", len(fevs) == 7 and all(f["version"] == 0x3D0000 and len(f["banks"]) == 1 for f in fevs.values()), "")
check("the structural parse (banks, categories, groups, events, 64-byte records, sound definitions) consumes each file up to a trailer of 12 or 28 bytes",
      all(len(f["trailer"]) in (12, 28) and f["trailer"][8:12] == b"comp" for f in fevs.values()),
      str({k: len(f["trailer"]) for k, f in fevs.items()}))
link = {f["link"]: k for k, f in fsbs.items()}
check("each FEV bank link (8 bytes) equals bytes 0x18..0x20 of exactly one FSB, 7 FEVs for 7 banks",
      all(f["banks"][0]["link"] in link for f in fevs.values()) and len({f["banks"][0]["link"] for f in fevs.values()}) == 7, "")
check("FEV project names", sorted(f["proj"] for f in fevs.values())
      == ["DEBUG_Collision", "DEBUG_GenericPowerPlays", "DEBUG_Surface", "DEBUG_particles", "FrontEndMenu", "Global_Streamed", "Music"], "")
nev = {k.split("/")[1]: sum(len(events(g)) for g in f["groups"]) for k, f in fevs.items()}
print("EVENTS", nev)
check("event counts per file (255 in all, nested groups included; locked in real_data.rs)",
      nev == {"debug_collision.fev": 14, "debug_genericpowerplays.fev": 18, "global_streamed.fev": 73, "frontendmenu.fev": 28,
              "music.fev": 109, "debug_particles.fev": 9, "debug_surface.fev": 4}, str(nev))
check("event kinds are 8 (complex, 41 events) or 0x10 (simple, 214); simple events have a 62-byte tail starting with a u16 sound-definition index and ending with u32 1",
      collections.Counter(e["kind"] for f in fevs.values() for g in f["groups"] for e in events(g)) == {8: 41, 0x10: 214}
      and all(len(e["tail"]) == 62 and e["tail"][-4:] == b"\1\0\0\0" and struct.unpack_from("<H", e["tail"])[0] < len(f["sds"])
              for f in fevs.values() for g in f["groups"] for e in events(g) if e["kind"] == 0x10), "")
check("middle section: u32 N then N x 64 bytes, N = 4, 3, 2, 2, 3, 7, 4 in file-name order",
      {k.split("/")[1]: len(f["unk"]) for k, f in fevs.items()} == {"debug_collision.fev": 4, "debug_genericpowerplays.fev": 3, "global_streamed.fev": 2,
                                                                  "frontendmenu.fev": 2, "music.fev": 3, "debug_particles.fev": 7, "debug_surface.fev": 4}, "")
nsd = {k.split("/")[1]: (len(f["sds"]), sum(len(s["waves"]) for s in f["sds"])) for k, f in fevs.items()}
print("SOUNDDEFS", nsd)
check("sound definitions and waves per file locked", nsd == {"debug_collision.fev": (11, 31), "debug_genericpowerplays.fev": (17, 31),
                                                           "global_streamed.fev": (68, 79), "frontendmenu.fev": (20, 32), "music.fev": (92, 156),
                                                           "debug_particles.fev": (11, 47), "debug_surface.fev": (13, 27)}, str(nsd))
# waves against the FSB samples
tot = nm_ok = ms_ok = oob = 0
for k, f in fevs.items():
    b = fsbs[link[f["banks"][0]["link"]]]
    for sd in f["sds"]:
        for w in sd["waves"]:
            tot += 1
            if w["idx"] >= b["n"]:
                oob += 1
                continue
            s = b["samples"][w["idx"]]
            nm_ok += os.path.basename(w["file"]).lower() == s["name"].lower()
            ms = s["length"] * 1000 / s["freq"]
            ms_ok += abs(ms - w["ms"]) <= 0.05 * ms + 3
print("WAVES", tot, nm_ok, ms_ok, oob)
check("waves: 403 entries, 379 name the FSB sample at their index (basename), 375 within 5% of its duration, 3 index one past the end (stale)",
      (tot, nm_ok, ms_ok, oob) == (403, 379, 375, 3), str((tot, nm_ok, ms_ok, oob)))

# --- 4. XML --------------------------------------------------------------------------------------------------------
mix = ET.parse(OUT + "/audio/xml/dynamicmixer.xml").getroot()
check("DynamicMixer.xml: sections Global, AudioGroups, DefaultPresets, Stacks, PresetPriorities, Presets; 16 groups x 7 DSP slots; 9 stacks, 4 default presets, 67 presets",
      [c.tag for c in mix] == ["Global", "AudioGroups", "DefaultPresets", "Stacks", "PresetPriorities", "Presets"]
      and len(mix.find("AudioGroups")) == 16 and all(len(g.find("DSP")) == 7 for g in mix.find("AudioGroups"))
      and (len(mix.find("Stacks")), len(mix.find("DefaultPresets")), len(mix.find("Presets"))) == (9, 4, 67), "")
es_text = open(f"{OUT}/_unnamed/{hash_path('audio/tonic/_cartypespecific/engine_states.xml'):08x}.txt", encoding="latin-1").read()
nocomment = re.sub(r"<!--.*?-->", "", es_text, flags=re.S)
check("Engine_States.xml has `--` inside a comment (not well-formed XML) but is well-formed once comments are removed",
      "--" in "".join(re.findall(r"<!--(.*?)-->", es_text, flags=re.S)) and ET.fromstring(nocomment) is not None, "")
es = ET.fromstring(nocomment)
st = es.find("AudioStates")
check("Engine_States.xml: 6 states (NormalDriving + 5 sub-states); 345 float parameters",
      [c.tag for c in st] == ["NormalDriving"] and [c.tag for c in st[0].find("SubStates")] == ["Skidding", "RevLimiter", "GearUpWobble", "GearChangeUp", "GearChangeDown"]
      and len(st[0].find("FloatParameters")) == 345, str(len(st[0].find("FloatParameters"))))

# {GFX PART}
done()
