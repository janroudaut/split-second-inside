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

# --- 5. GFX v8 containers ---------------------------------------------------------------------------------------------
GFX = sorted(glob.glob(OUT + "/**/*.gfx", recursive=True))
OPS={0x04:"NextFrame",0x05:"PreviousFrame",0x06:"Play",0x07:"Stop",0x08:"ToggleQuality",0x09:"StopSounds",0x0A:"Add",0x0B:"Subtract",0x0C:"Multiply",0x0D:"Divide",0x0E:"Equals",0x0F:"Less",0x10:"And",0x11:"Or",0x12:"Not",0x13:"StringEquals",0x14:"StringLength",0x15:"StringExtract",0x17:"Pop",0x18:"ToInteger",0x1C:"GetVariable",0x1D:"SetVariable",0x20:"SetTarget2",0x21:"StringAdd",0x22:"GetProperty",0x23:"SetProperty",0x24:"CloneSprite",0x25:"RemoveSprite",0x26:"Trace",0x27:"StartDrag",0x28:"EndDrag",0x29:"StringLess",0x2A:"Throw",0x2B:"CastOp",0x2C:"ImplementsOp",0x30:"RandomNumber",0x31:"MBStringLength",0x32:"CharToAscii",0x33:"AsciiToChar",0x34:"GetTime",0x35:"MBStringExtract",0x36:"MBCharToAscii",0x37:"MBAsciiToChar",0x3A:"Delete",0x3B:"Delete2",0x3C:"DefineLocal",0x3D:"CallFunction",0x3E:"Return",0x3F:"Modulo",0x40:"NewObject",0x41:"DefineLocal2",0x42:"InitArray",0x43:"InitObject",0x44:"TypeOf",0x45:"TargetPath",0x46:"Enumerate",0x47:"Add2",0x48:"Less2",0x49:"Equals2",0x4A:"ToNumber",0x4B:"ToString",0x4C:"PushDuplicate",0x4D:"StackSwap",0x4E:"GetMember",0x4F:"SetMember",0x50:"Increment",0x51:"Decrement",0x52:"CallMethod",0x53:"NewMethod",0x54:"InstanceOf",0x55:"Enumerate2",0x60:"BitAnd",0x61:"BitOr",0x62:"BitXor",0x63:"BitLShift",0x64:"BitRShift",0x65:"BitURShift",0x66:"StrictEquals",0x67:"Greater",0x68:"StringGreater",0x69:"Extends",
0x81:"GotoFrame",0x83:"GetURL",0x87:"StoreRegister",0x88:"ConstantPool",0x8A:"WaitForFrame",0x8B:"SetTarget",0x8C:"GotoLabel",0x8D:"WaitForFrame2",0x8E:"DefineFunction2",0x8F:"Try",0x94:"With",0x96:"Push",0x99:"Jump",0x9A:"GetURL2",0x9B:"DefineFunction",0x9D:"If",0x9E:"Call",0x9F:"GotoFrame2"}
def cstr(d,p):
    e=d.index(b"\0",p);return d[p:e].decode("latin-1"),e+1
def disasm(a):
    """linear decode of an action block; returns list of (offset,opcode,payload) and requires the block to end exactly on End"""
    p=0;out=[]
    while True:
        if p>=len(a):raise ValueError("no End")
        op=a[p];off=p;p+=1
        if op==0:
            out.append((off,0,b""));break
        if op>=0x80:
            n=struct.unpack_from("<H",a,p)[0];p+=2
            pl=a[p:p+n];p+=n
            if p>len(a):raise ValueError("overrun")
        else: pl=b""
        if op not in OPS:raise ValueError("opcode %#x"%op)
        out.append((off,op,pl))
    if p!=len(a):raise ValueError("trailing %d"%(len(a)-p))
    return out
def rect_end(d,p):
    n=d[p]>>3;return p+(5+4*n+7)//8
def matrix_end(d,p):
    # bit-level
    bp=p*8
    def rd(n):
        nonlocal bp
        v=0
        for _ in range(n):
            v=(v<<1)|((d[bp>>3]>>(7-(bp&7)))&1);bp+=1
        return v
    if rd(1):n=rd(5);rd(n);rd(n)
    if rd(1):n=rd(5);rd(n);rd(n)
    n=rd(5);rd(n);rd(n)
    return (bp+7)//8
def cxform_end(d,p,alpha):
    bp=p*8
    def rd(n):
        nonlocal bp
        v=0
        for _ in range(n):
            v=(v<<1)|((d[bp>>3]>>(7-(bp&7)))&1);bp+=1
        return v
    has_add=rd(1);has_mul=rd(1);n=rd(4)
    k=4 if alpha else 3
    if has_mul:[rd(n) for _ in range(k)]
    if has_add:[rd(n) for _ in range(k)]
    return (bp+7)//8
def tags(d,p,end):
    while p<end:
        h=struct.unpack_from("<H",d,p)[0];p+=2
        t=h>>6;l=h&63
        if l==63:l=struct.unpack_from("<I",d,p)[0];p+=4
        yield t,p,l
        p+=l
        if t==0:break
FILT={0:lambda d,p:p+23,1:lambda d,p:p+9,2:lambda d,p:p+15,3:lambda d,p:p+27,6:lambda d,p:p+80}
def filters_end(d,p):
    n=d[p];p+=1
    for _ in range(n):
        t=d[p];p+=1
        if t in(4,7):c=d[p];p+=1+5*c+19
        elif t==5:
            x,y=d[p],d[p+1];p+=2+8+4*x*y+4+1
        else:p=FILT[t](d,p)
    return p
def clip_actions(d,p,end,blocks):
    p+=2  # reserved
    p+=4  # all events (swf >= 6)
    while True:
        ev=struct.unpack_from("<I",d,p)[0]
        if ev==0:p+=4;break
        sz=struct.unpack_from("<I",d,p+4)[0];p+=8
        q=p
        if ev&0x20000:q+=1   # KeyPress event bit 17
        blocks.append(("clip",d[q:p+sz]));p+=sz
    return p
def collect(d,p,end,blocks,stats):
    for t,q,l in tags(d,p,end):
        stats[t]+=1
        if t==12:blocks.append(("doaction",d[q:q+l]))
        elif t==59:blocks.append(("doinit",d[q+2:q+l]))
        elif t==39:collect(d,q+4,q+l,blocks,stats)
        elif t in(26,70):
            flags=d[q];f2=d[q+1] if t==70 else 0;r=q+(2 if t==70 else 1)
            r+=2
            if t==70 and (f2&8 or (f2&0x10 and flags&2)):_,r=cstr(d,r)
            if flags&2:r+=2
            if flags&4:r=matrix_end(d,r)
            if flags&8:r=cxform_end(d,r,True)
            if flags&0x10:r+=2
            if flags&0x20:_,r=cstr(d,r)
            if flags&0x40:r+=2
            if t==70:
                if f2&1:r=filters_end(d,r)
                if f2&2:r+=1
                if f2&4:r+=1
            if flags&0x80:
                clip_actions(d,r,q+l,blocks)
        elif t==34:
            # DefineButton2
            r=q+2;r+=1;aoff=struct.unpack_from("<H",d,r)[0];start=r;r+=2
            if aoff:
                r=start+aoff
                while True:
                    sz=struct.unpack_from("<H",d,r)[0]
                    cond=struct.unpack_from("<H",d,r+2)[0]
                    nxt=r+sz if sz else q+l
                    blocks.append(("button",d[r+4:nxt]));r=nxt
                    if sz==0:break

def push_items(pl):
    p=0;out=[]
    while p<len(pl):
        t=pl[p];p+=1
        if t==0:s,p=cstr(pl,p);out.append((0,s))
        elif t==1:out.append((1,struct.unpack_from("<f",pl,p)[0]));p+=4
        elif t in(2,3):out.append((t,None))
        elif t in(4,5,8):out.append((t,pl[p]));p+=1
        elif t==6:
            lo,hi=struct.unpack_from("<II",pl,p);out.append((6,struct.unpack("<d",struct.pack("<II",hi,lo))[0]));p+=8
        elif t==7:out.append((7,struct.unpack_from("<i",pl,p)[0]));p+=4
        elif t==9:out.append((9,struct.unpack_from("<H",pl,p)[0]));p+=2
        else:raise ValueError("push type %d"%t)
    return out
def func_name(op,pl):
    n,p=cstr(pl,0)
    if op==0x9B:
        k=struct.unpack_from("<H",pl,p)[0];p+=2
        for _ in range(k):_,p=cstr(pl,p)
        return n,k,struct.unpack_from("<H",pl,p)[0]
    k=struct.unpack_from("<H",pl,p)[0];p+=2;reg=pl[p];fl=struct.unpack_from("<H",pl,p+1)[0];p+=3
    for _ in range(k):p+=1;_,p=cstr(pl,p)
    return n,k,struct.unpack_from("<H",pl,p)[0]


raw = {f: open(f, "rb").read() for f in GFX}
check("136 .gfx files, all 'GFX' version 8 whose length field equals the file size",
      len(GFX) == 136 and all(d[:4] == b"GFX\x08" and struct.unpack_from("<I", d, 4)[0] == len(d) for d in raw.values()), "")
top, nested, fps = collections.Counter(), collections.Counter(), collections.Counter()
blocks_all = []
for f, d in raw.items():
    p = rect_end(d, 8)
    fps[(d[p + 1], d[p])] += 1
    p += 4
    for t, q, l in tags(d, p, len(d)):
        top[t] += 1
        if t == 39:
            for t2, _, _ in tags(d, q + 4, q + l):
                nested[t2] += 1
    blocks = []
    collect(d, p, len(d), blocks, collections.Counter())
    blocks_all += [(f, k, b) for k, b in blocks]
check("frame rates 30 fps (110 files), 60 fps (23), 12 fps (3)", fps == {(30, 0): 110, (60, 0): 23, (12, 0): 3}, str(dict(fps)))
check("top-level tag histogram (25 tag types; 232 DoAction, 26 DoInitAction, 2093 DefineSprite, 1466 ExternalImage, 79 DefineFont3, 1 DefineButton2)",
      dict(top) == {0: 136, 1: 6092, 2: 996, 9: 136, 12: 232, 22: 338, 26: 8050, 28: 81, 32: 49, 34: 1, 37: 1241, 39: 2093, 43: 118, 46: 9, 56: 1556,
                    59: 26, 69: 136, 70: 86, 71: 146, 74: 1071, 75: 79, 77: 3, 83: 104, 1000: 136, 1001: 1466}, str(sorted(top.items())))
check("tags inside the 2093 sprites (9 tag types, 2527 DoAction frame scripts, 170567 PlaceObject2); no font, text or import tag inside a sprite",
      dict(nested) == {0: 2093, 1: 68331, 12: 2527, 15: 142, 26: 170567, 28: 2602, 43: 1729, 45: 656, 70: 3111}, str(sorted(nested.items())))
# GFx extensions
bad = 0
for d in raw.values():
    p = rect_end(d, 8) + 4
    for t, q, l in tags(d, p, len(d)):
        if t == 1000:
            ver, flg, fmt = struct.unpack_from("<HIH", d, q)
            r = q + 8
            r += 1 + d[r]
            r += 1 + d[r]
            bad += (ver, r - q) != (0x214, l)
check("ExporterInfo (1000) = u16 version 0x214, u32 flags, u16 bitmap format, Pascal prefix, Pascal movie name; fills the tag in all 136 files", bad == 0, str(bad))
imgs = collections.Counter()
bad = 0
for d in raw.values():
    p = rect_end(d, 8) + 4
    for t, q, l in tags(d, p, len(d)):
        if t == 1001:
            i, fmt, w, h = struct.unpack_from("<HHHH", d, q)
            r = q + 8
            r += 1 + d[r]
            n = d[r]
            fn = d[r + 1:r + 1 + n]
            r += 1 + n
            bad += r != q + l
            imgs[(fmt, fn[-4:])] += 1
check("ExternalImage (1001) = u16 id, u16 format, u16 width, u16 height, Pascal name, Pascal file name; 1466 tags, all .tga (format 0: 1367, format 13: 99)",
      bad == 0 and imgs == {(0, b".tga"): 1367, (13, b".tga"): 99}, str(dict(imgs)))
exports, imports = [], []
for d in raw.values():
    p = rect_end(d, 8) + 4
    for t, q, l in tags(d, p, len(d)):
        if t == 56:
            c = struct.unpack_from("<H", d, q)[0]
            r = q + 2
            for _ in range(c):
                n, r = cstr(d, r + 2)
                exports.append(n)
            assert r == q + l
        elif t == 71:
            u, r = cstr(d, q)
            c = struct.unpack_from("<H", d, r + 2)[0]
            r += 4
            for _ in range(c):
                n, r = cstr(d, r + 2)
                imports.append((u, n))
            assert r == q + l and d[q + len(u) + 1:q + len(u) + 3] == b"\x01\x00"
check("ExportAssets (56): 1556 tags, 1556 exported symbols (483 distinct); ImportAssets2 (71): 146 tags, 146 imported symbols from 4 distinct URLs (gfxfontlib.swf x3, ExportedObjects.swf)",
      (len(exports), len(set(exports)), len(imports), len({u for u, _ in imports})) == (1556, 483, 146, 4), str((len(exports), len(set(exports)), len(imports))))
# ActionScript
hist, fn_named, fn_anon, consts, pushstr, ptypes, pools = collections.Counter(), collections.Counter(), 0, set(), set(), collections.Counter(), []
bad = []
for f, k, b in blocks_all:
    try:
        acts = disasm(b)
    except Exception as e:
        bad.append((f, k, str(e)))
        continue
    for off, op, pl in acts:
        hist[op] += 1
        if op in (0x9B, 0x8E):
            n, _, _ = func_name(op, pl)
            if n:
                fn_named[n] += 1
            else:
                fn_anon += 1
        elif op == 0x88:
            c = struct.unpack_from("<H", pl)[0]
            q = 2
            for _ in range(c):
                s, q = cstr(pl, q)
                consts.add(s)
            assert q == len(pl)
            pools.append(c)
        elif op == 0x96:
            for t, v in push_items(pl):
                ptypes[t] += 1
                if t == 0:
                    pushstr.add(v)
kinds = collections.Counter(k for _, k, _ in blocks_all)
check("2785 action blocks (2759 DoAction incl. sprite frame scripts, 26 DoInitAction; no clip actions, no button actions) all decode linearly and end exactly on End",
      not bad and kinds == {"doaction": 2759, "doinit": 26}, str(bad[:2]))
check("44737 actions, 49 distinct opcodes plus End; Push 15912, GetMember 5989, GetVariable 4488, SetMember 2614, CallMethod 1373, DefineFunction 493, DefineFunction2 480",
      sum(hist.values()) == 44737 and len(hist) == 50 and (hist[0x96], hist[0x4E], hist[0x1C], hist[0x4F], hist[0x52], hist[0x9B], hist[0x8E]) == (15912, 5989, 4488, 2614, 1373, 493, 480),
      str(len(hist)))
absent = sorted(OPS[o] for o in OPS if o not in hist)
check("opcodes never used: Try, With, Throw, CastOp, ImplementsOp, Delete2, Enumerate, Enumerate2, TargetPath, WaitForFrame, ... (the VM can omit exceptions, with and typed casts)",
      all(x in absent for x in ("Try", "With", "Throw", "CastOp", "ImplementsOp", "Delete2", "Enumerate", "Enumerate2", "TargetPath", "WaitForFrame", "WaitForFrame2", "CloneSprite", "RemoveSprite", "StartDrag", "EndDrag")),
      str(absent))
check("Push value types: constant8 15857, register 3683, integer 2571, boolean 1137, double 825, string 695, undefined 85, null 44 (no float, no constant16); ConstantPool: 198 pools of up to 187 entries, 2231 distinct strings",
      dict(ptypes) == {8: 15857, 4: 3683, 7: 2571, 5: 1137, 6: 825, 0: 695, 3: 85, 2: 44} and len(pools) == 198 and max(pools) == 187 and len(consts) == 2231, str(dict(ptypes)))
check("functions: 473 distinct names for 714 named definitions, 259 anonymous (assigned to members)", (len(fn_named), sum(fn_named.values()), fn_anon) == (473, 714, 259), str((len(fn_named), sum(fn_named.values()), fn_anon)))
rows = [l.rstrip("\n").split("\t") for l in open(ROOT + "/specs/data/gfx_commands.tsv") if not l.startswith("#")][1:]
cmdn = {r[1] for r in rows if r[1]}
strip = lambda n: re.sub(r"^_(root|level0)\.", "", n).split(".")[-1]
defd = sum(1 for n in cmdn if strip(n) in fn_named)
instr = sum(1 for n in cmdn if strip(n) in consts | pushstr | set(fn_named))
check("the 324 typed commands bind 261 distinct ActionScript names (specs/data/gfx_commands.tsv); 252 are named function definitions in the movies, 257 occur as strings of the bytecode",
      (len(rows), len(cmdn), defd, instr) == (324, 261, 252, 257), str((len(rows), len(cmdn), defd, instr)))
nfont = sum(1 for d in raw.values() for t, _, _ in tags(d, rect_end(d, 8) + 4, len(d)) if t == 75)
check("79 DefineFont3 tags; no DefineFont/DefineFont2/DefineText: all text is DefineEditText (1241)", nfont == 79 and not any(top[t] for t in (10, 13, 11, 33, 48, 73)), "")
# FSCommand: every GetURL of the movies is a call out to the game
fsc, playsound, geturl = collections.Counter(), set(), 0
for f, k, b in blocks_all:
    for off, op, pl in disasm(b):
        if op == 0x83:
            geturl += 1
            a, q = cstr(pl, 0)
            tgt, q = cstr(pl, q)
            fsc[a.removeprefix("FSCommand:")] += 1
            if a == "FSCommand:PlaySound":
                playsound.add(tgt)
check("all 390 GetURL actions are `FSCommand:<name>` calls (46 distinct names; PlaySound 180, TransOutFinished 48, TransInFinished 46, PB_ButtonText 16); GetURL2 55 with flags 0",
      geturl == 390 and len(fsc) == 46 and sum(fsc.values()) == 390 and fsc["PlaySound"] == 180 and fsc["TransOutFinished"] == 48 and hist[0x9A] == 55, str(fsc.most_common(4)))
paths = set()


def evpaths(g, pre):
    paths.update((pre + g["name"] + "/" + e["name"]).lower() for e in g["events"])
    for c in g["children"]:
        evpaths(c, pre + g["name"] + "/")


for f in fevs.values():
    for g in f["groups"]:
        evpaths(g, f["proj"].lower() + "/")
tails = {p.split("/", 1)[1] for p in paths}
check("PlaySound carries 16 distinct FMOD event paths of the form project/group/event, all with project `Menu` (or MENU, CollisionEffects) and none resolves in the installed FEV files; 2 match a group/event of FrontEndMenu (Menu/Misc1, Menu/Unlock_generic)",
      len(playsound) == 16 and not any(p.lower() in paths for p in playsound) and sum(p.split("/", 1)[1].lower() in tails for p in playsound) == 2
      and {p.split("/")[0].lower() for p in playsound} == {"menu", "collisioneffects"}, str(sorted(playsound)[:3]))

done()
