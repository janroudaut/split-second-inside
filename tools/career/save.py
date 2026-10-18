"""Reference decoder of the original profile file `_<hex name>.sav` (docs/49): scramble, tagged tree, name hashes, typed leaves.

Usage: save.py dump FILE.sav      decoded tree, one field per line
       save.py census FILE.sav    counts used by specs/checks/check_career.py
The file is only read. Names come from the exe's serialisers (literals and sprintf formats) and the resident data
(vehicle ids, tracks, game modes); a hash with no name stays as `?xxxxxxxx`.
"""
import os
import re
import struct
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
RES = os.path.join(ROOT, "out/resident")
BEGIN, END = b"\xf0\x0d\xab\xcd", b"\xde\xad\xdc\xba"
KEY = (0x2A, 0x91, 0x24, 0x4C)


def crc(s):
    """Lookup table 0xbc53d8 of the exe: reflected CRC-32, seed 0xffffffff, no final xor (exe 0xa3a430 first maps ' :(),.<>' to '_' for node names)."""
    c = 0xFFFFFFFF
    for b in s.encode("latin1", "replace"):
        c ^= b
        for _ in range(8):
            c = (c >> 1) ^ (0xEDB88320 if c & 1 else 0)
    return c


def scramble(data):
    """Same function both ways: byte i is xored with (i & 0xff) and KEY[i & 3]. Recovered from the sample by known plaintext (the
    transform runs inside the protection layer, never read there)."""
    return bytes(b ^ (i & 0xFF) ^ KEY[i & 3] for i, b in enumerate(data))


TYPES = {}


def _t(kind, names):
    for n in names.split():
        TYPES[n] = kind


_t("f", "FileVersion Version ControlsVersionNumber AudioVolume MusicVolume Brightness RaceDCB ChopperDCB NemesisDCB TimeTrialDCB Time")
_t("b", "VibrationEnabled SplitScreenVertically HasPlayedTutorial HasPureSave ShownUnlockedAnim PlayedComingUpMovie RaceStartedMarker "
        "ESPF_UNLOCKED_QUICK_PLAY_TRACK ESPF_UNLOCKED_QUICK_PLAY_GAME_MODE ShownSeasonModeTutorialVideo ShownHelicopterRevengeTutorialVideo "
        "ShownHelicopterSurvivalTutorialVideo ShownDemolitionTutorialVideo ShownEliminationTutorialVideo ShownNemesisTutorialVide ShownTimeTrialTutorialVideo")
_t("s", "Control_Variation RVLogin RVPassword")
_t("u", "CurrentEpisode HudSlowMoFlags NumDisconnects FavouriteVehicle0 FavouriteVehicle1 FavouriteVehicle2 MaxElements Elements Size ControllersMap")
_t("a", "TakedownsTriggered")
_t("d", "Unlocked")
_t("L", "LH RS")
STATS = ("PowerplaysTriggered Crashes RouteChangersTriggered DistanceDriven NearMisses AirTime RivalsWrecked TotalDrift BestDrift TrucksPassed "
         "SuddenDeathTime TruckCombo ChopperWavesPassed ChopperPerfectWaves AirStrikeCombo MissilesReturned EliminationSurvived PlayTimeRace "
         "PlayTimeElimination PlayTimeSurvival PlayTimeAirStrike PlayTimeAirRevenge PlayTimeTimeTrial PlayTimeTotal TimeSpentWatchingYourselfGetWrecked").split()
INTS = STATS + ("OptionVersionNumber Difficulty GfxQuality NumTakedownsTrigged PlayOrder Position Score PaletteIndex RaceForm RaceFormGuide playerIndex "
                "championshipPoints").split() + [f"mLastEventsFinishingPositions[{i}]" for i in range(5)] + [f"reminder{i}" for i in range(15)]
_t("i", " ".join(INTS))
SHORTS = [f"episode{i}" for i in range(12)]
_t("h", " ".join(SHORTS))
_t("b", " ".join(f"Unlock{i:02d}" for i in range(16)))


def kind(name):
    n = name.replace(" ", "_")
    return "L" if re.match(r"(LH|RS)\d+$", n) else TYPES.get(n)


def attr_values(text, tag, attr):
    return re.findall(rf"<{tag}\b[^>]*\b{attr}\s*=\s*\"([^\"]*)\"", text)


def dictionary():
    """hash -> name for every name the serialisers can produce."""
    names = set(TYPES) | set(SHORTS) | set(STATS) | set(INTS)
    names |= {"Root", "Settings", "QuickRace", "GameProgression", "SeasonMode", "Unlockables", "Garage", "Online", "TrackRecords", "Decals",
              "Controls", "Total", "Best", "DLC", "RVData", "progFlags", "newQuickPlayTracks", "newQuickPlayGameModes", "playedGameModesStr",
              "championship", "championshipTable", "leaderboard", "oldLeaderboard", "Episode", "DecalAnchoviesPC", "Control Variation"}
    names |= {f"Episode{i}" for i in range(12)} | {f"Event{i}" for i in range(6)} | {f"{i}PLAYER" for i in range(2)}
    names |= {f"player{i}" for i in range(8)} | {f"index{i}" for i in range(8)} | {f"LH{i}" for i in range(100)} | {f"RS{i}" for i in range(100)}
    names |= {f"FavouriteVehicle{i}" for i in range(3)}
    tf = open(os.path.join(RES, "ui/logic/trackfiltration.xml")).read()
    tracks = set(attr_values(tf, "Track", "Name")) | {"end_sequence", "nem_training"}
    for t in tracks:
        for s in "ABCD":
            names.add(f"{t}{s}")
    modes = set(attr_values(tf, "GameMode", "Name")) | {"ChampRace", "Demolition", "Development", "EndSequence", "FinalChampRace", "NemesisMulti", "NemesisSplitScreen",
                                                         "TimeTrialNoPowerplays", "Tutorial", "UnlockVid", "AISkillTests", "CarCapture1", "CarCapture2", "CarCapture3",
                                                         "CarCapture4", "LearningAll", "LearningDrift", "LearningHazzards", "LearningJustRecord"}
    names |= modes | {m.lower() for m in modes}
    names |= set(attr_values(open(os.path.join(RES, "vehicles/vehicledatabase.xml")).read(), "Car", "ID"))
    out = {}
    for n in names:
        out[crc(n)] = n
        out.setdefault(crc(re.sub(r"[ :(),.<>]", "_", n)), n)
    return out


def parse(plain):
    """Events: ('B', hash) begin, ('E',) end, ('D', bytes) leaf data between markers; the first 4 bytes are the header (version 4, bin version 3)."""
    ev, i, n = [], 4, len(plain)
    while i < n:
        if plain[i:i + 4] == BEGIN:
            ev.append(("B", struct.unpack_from("<I", plain, i + 4)[0]))
            i += 8
        elif plain[i:i + 4] == END:
            ev.append(("E",))
            i += 4
        else:
            j = i
            while j < n and plain[j:j + 4] not in (BEGIN, END):
                j += 1
            ev.append(("D", plain[i:j]))
            i = j
    return ev


BOOL_LISTS = ("newQuickPlayTracks", "newQuickPlayGameModes", "0PLAYER", "1PLAYER")


def leaf(data, names, parent=""):
    """Fields of one leaf: sequence of (name hash, value); returns (fields, remaining bytes). The children of the quick-play lists are named bools."""
    out, k = [], 0
    while k + 4 <= len(data):
        h = struct.unpack_from("<I", data, k)[0]
        nm = names.get(h)
        t = "b" if parent in BOOL_LISTS else (kind(nm) if nm else None)
        if nm is None or t is None:
            break
        k += 4
        if t == "f":
            v = struct.unpack_from("<f", data, k)[0]; k += 4
        elif t == "b":
            v = data[k]; k += 1
        elif t == "s":
            ln = struct.unpack_from("<H", data, k)[0]; v = data[k + 2:k + 2 + ln].decode("latin1"); k += 2 + ln
        elif t == "h":
            v = struct.unpack_from("<h", data, k)[0]; k += 2
        elif t == "u":
            v = struct.unpack_from("<I", data, k)[0]; k += 4
        elif t == "a":
            v = data[k:k + 32].hex(); k += 32
        elif t == "L":
            v = data[k:k + 8].hex(); k += 8
        elif t == "d":
            v = data[k:k + 100].hex(); k += 100
        else:
            v = struct.unpack_from("<i", data, k)[0]; k += 4
        out.append((nm, v))
    return out, data[k:]


def decode(raw):
    plain = scramble(raw)
    names = dictionary()
    return plain, names, parse(plain)


def walk(ev, names):
    """Yields (depth, event, parent name, decoded leaf or None)."""
    stack = []
    for e in ev:
        if e[0] == "B":
            yield len(stack), e, names.get(e[1], f"?{e[1]:08x}"), None
            stack.append(names.get(e[1], f"?{e[1]:08x}"))
        elif e[0] == "E":
            stack.pop()
        else:
            yield len(stack), e, stack[-1] if stack else "", leaf(e[1], names, stack[-1] if stack else "")


def census(raw):
    plain, names, ev = decode(raw)
    begins = [e for e in ev if e[0] == "B"]
    hashes = {e[1] for e in begins}
    fields = rest = 0
    for _, e, _, lf in walk(ev, names):
        if lf:
            fields += len(lf[0])
            rest += len(lf[1])
    return dict(size=len(raw), version=struct.unpack_from("<HH", plain, 0), begins=len(begins), ends=sum(1 for e in ev if e[0] == "E"), node_hashes=len(hashes),
                node_hashes_named=sum(1 for h in hashes if h in names), fields=fields, unparsed_bytes=rest)


def dump(raw):
    plain, names, ev = decode(raw)
    for d, e, nm, lf in walk(ev, names):
        if e[0] == "B":
            print("  " * d + "{ " + nm)
        else:
            for n, v in lf[0]:
                print("  " * (d + 1) + f"{n} = {v}")
            if lf[1]:
                print("  " * (d + 1) + f"<{len(lf[1])} opaque bytes>")


if __name__ == "__main__":
    cmd, path = sys.argv[1], sys.argv[2]
    raw = open(path, "rb").read()
    if cmd == "dump":
        dump(raw)
    else:
        for k, v in census(raw).items():
            print(f"{k} = {v}")
