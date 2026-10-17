"""SPEC tools-3: where a `.params` file is parsed, how lines reach their nodes, and why nothing in the exe writes one.

  Parser = 0xabc460 (token loop) over the lexer 0xabb5e0; it calls typed slots 4..11 of an NServer::Loader
  (vtable 0xba48bc). Slot 4 (the `!directory:` line) is a `ret`. Slots 6..11 prefix the value name with the
  current group and offer it to every TweakSystem (0xd676c0). Run-time names come from objects that register
  nodes before the load. The only TweakInterface in the exe is the null one, so the export path has no sink.
"""
import collections
import csv
import glob
import re
import struct

from capstone import CS_ARCH_X86, CS_MODE_32, Cs
from common import GAME, ROOT, check, done

exe = open(GAME + "/SplitSecond.exe", "rb").read()
SECS = [(0x401000, 0x1000, 0x799F91), (0xB9B000, 0x79B000, 0x159837), (0xCF5000, 0x8F5000, 0x70000)]


def fo(va):
    return next(f + va - v for v, f, s in SECS if v <= va < v + s)


def u32s(va, n):
    return struct.unpack_from(f"<{n}I", exe, fo(va))


def code(va, n):
    return exe[fo(va):fo(va) + n]


def cstr(va):
    o = fo(va)
    return exe[o:exe.index(b"\0", o)].decode("latin1")


def disasm(va, n):
    return list(Cs(CS_ARCH_X86, CS_MODE_32).disasm(code(va, n), va))


SIZE = {int(r[0], 16): int(r[2]) for r in list(csv.reader(open(ROOT + "/analysis/functions.tsv"), delimiter="\t"))[1:] if re.fullmatch("[0-9a-f]+", r[0])}


def fn_body(va):
    return disasm(va, SIZE[va])


edges = [(int(a, 16), int(b, 16)) for a, b in list(csv.reader(open(ROOT + "/analysis/calls.tsv"), delimiter="\t"))[1:] if re.fullmatch("[0-9a-f]+", a + b)]
strings = {int(r[0], 16): (r[1], r[2].split(",") if r[2] else []) for r in list(csv.reader(open(ROOT + "/analysis/strings.tsv"), delimiter="\t"))[1:]}
callers = lambda t: sorted({a for a, b in edges if b == t})
callees = lambda s: {b for a, b in edges if a == s}
fns_of_str = lambda text: sorted({int(f, 16) for v, (t, fs) in strings.items() if t == text for f in fs})

# 1. Loader vtable and the directive slot
VT = 0xBA48BC
slots = u32s(VT, 12)
check("NServer::Loader slots 6..11 are the six typed callbacks of the chapter",
      list(slots[6:12]) == [0x41D2C0, 0x41D460, 0x41D630, 0x41D7D0, 0x41D9B0, 0x41DB10], [hex(s) for s in slots])
check("slot 4 (the `!directory:` handler) is the shared no-op `ret 8` (pops its two arguments, name and value)",
      slots[4] == 0x8881C0 and code(0x8881C0, 3) == b"\xc2\x08\x00", f"slot4={slots[4]:#x}")
check("slot 5 (group header, 0x41d1a0) skips leading '/' (cmp ..,0x2f) then copies the path to this+0x18",
      any(i.mnemonic == "cmp" and i.op_str.endswith("0x2f") for i in disasm(0x41D1A0, 0x30)) and any("0x18" in i.op_str for i in disasm(0x41D1A0, 0x30)))
check("the group/name separator used by slots 6..11 and by the group stack is the string '/'", cstr(0xBA38F4) == "/")

# 2. Parser and lexer
PARSER, LEXER = 0xABC460, 0xABB5E0
check("parser 0xabc460 calls the lexer, the int/float/array readers, strcmp and _atol/_atof",
      {0xABB5E0, 0xABBE00, 0xABBF20, 0xABC060, 0xABC200, 0x530970} <= callees(PARSER), sorted(hex(c) for c in callees(PARSER)))
loader_owners = callers(0x41D180)
parser_owners = callers(PARSER)
check("every caller of the parser also constructs an NServer::Loader (143 sites)",
      set(parser_owners) <= set(loader_owners) and len(parser_owners) == 143 and len(set(loader_owners)) >= 143,
      f"parser={len(parser_owners)} loader={len(set(loader_owners))}")


def vcalls(va):
    ins, out = fn_body(va), set()
    for k, i in enumerate(ins):
        d = re.fullmatch(r"dword ptr \[\w+ \+ (0x[0-9a-f]+)\]", i.op_str) if i.mnemonic == "call" else None
        if d:
            out.add(int(d.group(1), 16))
        m = re.fullmatch(r"(\w+), dword ptr \[\w+ \+ (0x[0-9a-f]+)\]", i.op_str) if i.mnemonic == "mov" else None
        if m and any(j.mnemonic == "call" and j.op_str == m.group(1) for j in ins[k + 1:k + 16]):
            out.add(int(m.group(2), 16))
    return sorted(out)


check("parser dispatches to Loader slots 4 (+0x10), 5 (+0x14), 10 (+0x28) and 11 (+0x2c)", vcalls(PARSER) == [0x10, 0x14, 0x28, 0x2C], [hex(x) for x in vcalls(PARSER)])
check("readers call slot 6 (int +0x18), 7 (int list +0x1c), 8 (float +0x20), 9 (float list +0x24)",
      [vcalls(a) for a in (0xABBE00, 0xABC060, 0xABBF20, 0xABC200)] == [[0x18], [0x1C], [0x20], [0x24]])
check("the strings compared with a bare word are 'true' and 'false' (a quoted 'true' is a boolean too)",
      cstr(0xBA2B3C) == "true" and cstr(0xBA2B34) == "false" and 0x530970 in callees(PARSER))

# lexer: punctuation -> token ids, read from the two-level switch (byte index table 0xabbdb8, target table 0xabbd84)
idx, tab = code(0xABBDB8, 0x3D), u32s(0xABBD84, 13)


def token_of(ch):
    body, base = disasm(tab[idx[ord(ch) - 0x21]], 60), None
    ops = [(i.mnemonic, i.op_str) for i in body]
    m = [int(o[1].split(", ")[1], 16) for o in ops if o[0] == "add" and o[1].startswith("eax, ") and not o[1].startswith("eax, -") and "esp" not in o[1]]
    if any(o[0] == "lea" and "eax*8" in o[1] for o in ops):
        return 7 if ch == "(" else None
    return m[0] if m else None


punct = {c: token_of(c) for c in "!,:;[]()="}
names = [cstr(p) for p in u32s(0xD5E608, 18)]
check("lexer maps '!' ',' ':' ';' '[' ']' '(' ')' '=' to token ids 1..9", punct == dict(zip("!,:;[]()=", range(1, 10))), str(punct))
check("those ids are the order of the 'dead' name table at 0xd5e608 (the enum is used, only the names are not)",
      [names[i] for i in range(1, 10)] == ["TOK_BANG", "TOK_COMMA", "TOK_COLON", "TOK_SEMICOLON", "TOK_SQUARE_OPEN", "TOK_SQUARE_CLOSE", "TOK_ROUND_OPEN", "TOK_ROUND_CLOSE", "TOK_EQUALS"], names)


def state_of(ch):
    return next(int(i.op_str.split(", ")[1], 16) for i in disasm(tab[idx[ord(ch) - 0x21]], 60) if i.mnemonic == "mov" and "[esp + 0x10]" in i.op_str)


check("'/' starts state 10 (TOK_DIRECTORY), quotes state 12 (QUOTED), '-' state 13 (INT)",
      (state_of("/"), state_of('"'), state_of("'"), state_of("-")) == (10, 12, 12, 13) and names[10] == "TOK_DIRECTORY" and names[11] == "TOK_STRING" and names[12] == "TOK_QUOTED_STRING" and names[13] == "TOK_INT")
check("an over-long token returns 15 (TOK_TOO_LONG) and the parser's switch has cases 1 (BANG), 10 (DIRECTORY), 11 (STRING) and 16 (ERROR, a bare return) only",
      names[15] == "TOK_TOO_LONG" and names[16] == "TOK_ERROR"
      and list(code(0xABC7C0, 16)) == [0, 4, 4, 4, 4, 4, 4, 4, 4, 1, 2, 4, 4, 4, 4, 3]
      and u32s(0xABC7AC, 4) == (0xABC4DD, 0xABC561, 0xABC5B2, 0xABC78F)
      and any(i.mnemonic == "ret" for i in disasm(0xABC78F, 64)))
check("';' has no parser case: its id 4 is never compared in the parser (it is skipped)",
      not any(i.mnemonic == "cmp" and re.search(r", 4$", i.op_str) for i in fn_body(PARSER)))

# 3. Run-time names: nodes registered by objects before the load
OBJ = [0xA9A970, 0xA797C0, 0xA7F9E0, 0xA9C4B0]
check("CameraDirector objects (4 methods) push the group 'CameraDirector' on a group stack (0x841670 / 0x425330)",
      all(fns_of_str("CameraDirector").count(a) >= 1 for a in OBJ) and all(callees(a) & {0x841670, 0x425330} for a in OBJ))
fmt = [v for v, (t, _) in strings.items() if t == "%s/%03d;%s"][0]
check("the stack's name builder has an 'ordered' mode that emits '%03d;' before the variable name (0x8415d0, 0x425290)",
      {0x8415D0, 0x425290} <= set(int(f, 16) for f in strings[fmt][1]), strings[fmt][1])
ordered = collections.Counter()
for p in glob.glob(ROOT + "/out/resident/**/*.txt", recursive=True):
    for m in re.finditer(rb"\n\t'(\d{2,3});", open(p, "rb").read()):
        ordered[len(m.group(1))] += 1
check("file names start with 'NNN;' 34,081 times and with 'NN;' (cSerialiseTweakVar, '%02d;') 133 times",
      ordered[3] == 34081 and ordered[2] == 133, dict(ordered))
check("the ordered form comes from the builders, not from the parser (no '%03d' in 0xabc460's callees)", not (callees(PARSER) & {0x8415D0, 0x425290}))
check("the vehicle colour palette (0x41e810) registers nodes by sprintf names, then constructs a Loader and parses",
      {0x488990, 0x41D180, 0xABC460} <= callees(0x41E810))

# 4. Cameras: three TweakSystem managers with the prefix 'Cameras'
check("the pointer at 0xd5a268 is the string 'Cameras'", cstr(u32s(0xD5A268, 1)[0]) == "Cameras")
ptr = struct.pack("<I", 0xD5A268)
text = exe[0x1000:0x1000 + 0x799F91]
pos, owners = 0, set()
while (pos := text.find(ptr, pos)) >= 0:
    owners.add(0x401000 + pos)
    pos += 1
ctor_fns = {0xA73980, 0xA73280, 0xA568B0, 0xA7E2D0}
fn_sorted = sorted({a for a, _ in edges} | {b for _, b in edges})
own = lambda ad: max(f for f in fn_sorted if f <= ad)
check("the managers cCameraDataManager, cBehaviorDataManager, cCameraSplineDataManager and cCameraDirector load that pointer in their constructors",
      ctor_fns <= {own(o) for o in owners}, sorted(hex(own(o)) for o in owners))
vt = u32s(0xC57B94, 14)
check("cCameraDataManager's TweakSystem slots +0x14 / +0x20 / +0x2c (int, float, bool) are the only non-default ones",
      (vt[5], vt[8], vt[11]) == (0xA73BA0, 0xA73B00, 0xA73B50), [hex(x) for x in vt])
check("each of the three looks the second path segment up in the resource manager (0xa736f0) and forwards to the resource",
      all({0xA736F0, 0x7FE1A0} <= callees(a) for a in (0xA73BA0, 0xA73B00, 0xA73B50)))

# 5. Post-processing: per-slot group paths built before the load
ppd = ["PostProcessDatabase/", "PostProcessDatabaseStatic/", "UI/Frontend/PostProcessingDatabase/"]
check("0x48ba40 builds the three per-slot prefixes of the post-processing nodes",
      all(0x48BA40 in fns_of_str(p) for p in ppd))
check("0x48bd00 builds the prefixes (0x48ba40) before it constructs the Loader and parses",
      {0x48BA40, 0x41D180, 0xABC460} <= callees(0x48BD00))

check("0x48ba40 calls 0x54d350 / 0x54d700, which register / unregister string, float and bool nodes at 'prefix/a; Name', 'prefix/b; Fade In Time'...",
      {0x54D350, 0x54D700} <= callees(0x48BA40) and {0x487C50, 0x487AE0, 0x487B40} <= callees(0x54D350)
      and all(struct.pack("<I", 0xB9B000 + exe.index(b"\0" + t + b"\0", 0x79B000) + 1 - 0x79B000) in code(0x54D350, SIZE[0x54D350]) for t in (b"/a; Name", b"/b; Fade In Time")))
slashless, ppd_names = collections.Counter(), 0
for p in glob.glob(ROOT + "/out/**/*.txt", recursive=True):
    data = open(p, "rb").read()
    if not data.startswith(b"!directory:"):
        continue
    for ln in data.decode("latin1").split("\r\n"):
        if ln.endswith(":") and not ln.startswith(("/", "\t", " ")):
            slashless[ln.split("/")[0]] += 1
    ppd_names += data.count(b"\t'b; Fade In Time' = ")
check("group headers without a leading '/' start with 'Cameras/' (prefix of the camera managers) or 'CameraDirector/' only",
      set(slashless) == {"Cameras", "CameraDirector"}, dict(slashless))
check("the post-processing files carry the names registered by 0x54d350 ('b; Fade In Time')", ppd_names > 100, f"lines={ppd_names}")

# 6. Write path
tw = [l.split("\t") for l in open(ROOT + "/analysis/rtti-hierarchy.tsv").read().split("\n") if "TweakInterface@NServer" in l]
check("the only class deriving from NServer::TweakInterface is NullTweakInterface",
      [l[0] for l in tw if "TweakInterface@NServer" in l[1:]] == ["NullTweakInterface@NServer"], tw)
nv = u32s(0xBA494C, 14)
stubs = set(nv[1:14])
check("every NullTweakInterface slot after the destructor is a bare `ret N` (no body, nothing is written anywhere)",
      all(code(s, 1) == b"\xc2" for s in stubs), [hex(s) for s in sorted(stubs)])
check("a float node's export (0x4874f0) hands (min, max, value) to visitor slot +0x24; Blimey slot 1 (0x489c30) walks a group",
      "mov edx, dword ptr [edx + 0x24]" in {f"{i.mnemonic} {i.op_str}" for i in disasm(0x4874F0, 0x20)} and u32s(0xBB261C, 3)[1] == 0x489C30)
raw = exe
check("no standalone string of the exe is '!directory' or 'directory' (the lexer needs no keyword, the writer's text is absent)",
      all(raw.find(b"\0" + t + b"\0") < 0 for t in (b"!directory", b"directory")))
check("Oats::cSerialiseTweakVar registers or unregisters nodes (0xae3190 calls 0x487a00 / 0x487b40), it does not format text",
      {0x487A00, 0x487B40} <= callees(0xAE3190))
xml = [a for a in callers(0xA3D6F0) if a < 0xB00000]
read_names = {t for a in xml for t, fs in strings.values() if f"{a:08x}" in fs and t.endswith((".xml", ".xml%s"))} | {t for t, fs in strings.values() if t.endswith(".xml") and any(int(f, 16) in xml for f in fs)}
check("the 37 game-side cSerialiseXML sites read .xml data files (frontend cameras, map, vehicle database, timelines)",
      len(xml) == 37 and "Resident|UI/Frontend/Cameras/Cameras.xml" in read_names and "Vehicles/VehicleDatabase.xml" in read_names, f"sites={len(xml)}")
done()
