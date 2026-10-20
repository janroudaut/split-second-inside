"""Builds analysis/camera-knowledge.json from the unnamed Cameras/Data sections and the CameraDirector grammar."""
import collections, glob, json, os, statistics, sys

sys.path.insert(0, os.path.dirname(__file__))
import classes
import params

ROOT = os.path.join(os.path.dirname(__file__), "..", "..")
sys.path.append(os.path.join(ROOT, "specs", "checks"))
from common import out_glob  # noqa: E402

# First matching rule wins; labels are inferred from parameter names, the class (analysis/camera-classes.tsv) is the measured identity.
RULES = [
    ("rail", {"SplineID", "TimeToTraverse"}),
    ("look-at-spline", {"SplineID", "SplineTraversalTime"}),
    ("rail-position", {"PositionAlongSpline"}),
    ("proximity-shake", {"PositionAmplitude", "ProximityShake"}),
    ("timed-shake", {"MaxShakeDistance", "PositionAmplitude.x"}),
    ("impulse-shake", {"MaximumImpulse", "Decay"}),
    ("noise-scaled", {"Amplitude.x", "StartScale", "EndScale"}),
    ("noise", {"Amplitude.x", "Octaves"}),
    ("noise", {"Amplitude", "Frequency", "NumberOfOctaves", "Persistence"}),
    ("fov-ramp", {"StartTime", "EndTime", "FoVStart", "FoVEnd"}),
    ("fixed-camera", {"FieldOfView16To9", "Orientation.qs"}),
    ("free-camera", {"RotationSpeed", "TranslationSpeedMaximum"}),
    ("depth-of-field", {"DOFBlurAmount"}),
    ("subject", {"SubjectID"}),
    ("clip-planes", {"Far", "Near"}),
    ("blur-ramp", {"BlurStartAmount", "BlurEndAmount"}),
    ("blur-velocity", {"StartVelocityMultiplier"}),
    ("vignette", {"VignetteInnerDistance"}),
    ("screen-space-motion-blur", {"SSMotionBlurAmount"}),
    ("fade", {"FadeStartAmount"}),
    ("time-warp", {"GameVsCameraTime"}),
    ("drift", {"Direction.x", "MaxDistance", "Speed"}),
    ("roll", {"RollAngle"}),
    ("spin", {"Yaw", "Pitch", "Roll"}),
    ("track-height", {"MinHeight", "MaxHeight"}),
    ("overlay-flash", {"OverlayID"}),
    ("spring", {"Stiffness", "Damping", "Mass"}),
    ("orbit", {"OrbitSubjectID"}),
    ("stationary-offset", {"MinTimeStationary"}),
    ("chase", {"TimeAheadOfCar"}),
    ("collision-ellipsoid", {"EllipsoidDimensions.x"}),
]


def label(sig):
    return next((n for n, req in RULES if req <= sig), "other")


def sections():
    return sections_of("!directory: /Cameras/Data/")


def sections_of(prefix):
    prefix = prefix if prefix.startswith("!") else "!directory: " + prefix
    for f in sorted(out_glob(os.path.join(ROOT, "out/**/*.txt"))):
        with open(f, errors="replace") as fh:
            text = fh.read()
        if not text.startswith(prefix):
            continue
        for s in params.parse(text):
            yield f, s


def numeric(groups, key):
    return [v[0] for g in groups for k, v in g.items() if k == key and isinstance(v[0], (int, float)) and not isinstance(v[0], bool)]


def stats(xs):
    if not xs:
        return None
    return {"n": len(xs), "min": min(xs), "median": statistics.median(xs), "max": max(xs)}


def shot_stats(scen):
    plans, active, cut, styles, rewind = 0, 0, [], collections.Counter(), 0
    for shots in scen.values():
        for kv in shots.values():
            plans += 1
            if kv.get("|Enabled") is not True:
                continue
            active += 1
            styles[str(kv.get("|Primary Camera Style")).strip("'")] += 1
            if kv.get("Cut_Criteria|Cut After Specified Time") is True:
                cut.append(kv.get("Cut_Criteria|Time To Cut"))
            rewind += kv.get("Rewind_Time_Criteria|Use Rewind Time") is True
    return {"scenarios": len(scen), "plans": plans, "active_plans": active, "cut_time_s": stats([c for c in cut if isinstance(c, (int, float))]),
            "rewind_plans": rewind, "primary_styles": styles.most_common()}


def collect(scen, s, skip):
    for g, kv in s["groups"].items():
        parts = g.split("/")[skip:]
        if len(parts) > 1 and parts[1].startswith("Shot"):
            scen[parts[0]][parts[1]].update({(parts[2] if len(parts) > 2 else "") + "|" + k: v[0] for k, v in kv.items()})


def director():
    scen = collections.defaultdict(lambda: collections.defaultdict(dict))
    for f, s in sections_of("/CameraDirector/"):
        root = s["root"].split("/")
        if len(root) < 4 or "Sequence" not in root[2]:
            continue
        sub = collections.defaultdict(lambda: collections.defaultdict(dict))
        for g, kv in s["groups"].items():
            parts = g.split("/")[4:]
            if parts and parts[0].startswith("Shot"):
                sub[(root[2], root[3])][parts[0]].update({(parts[1] if len(parts) > 1 else "") + "|" + k: v[0] for k, v in kv.items()})
        for key, shots in sub.items():
            for sh, kv in shots.items():
                scen[key][sh].update(kv)
    return shot_stats(scen)


def crashmode():
    """CrashMode scenarios (resident params, no level copy): same shot grammar one level deeper, plus scenario-level settings."""
    scen = collections.defaultdict(lambda: collections.defaultdict(dict))
    extra = {}
    path = os.path.join(ROOT, "out/resident/cameras/params/crashmode.params")
    with open(path, errors="replace") as fh:
        secs = params.parse(fh.read())
    for s in secs:
        collect(scen, s, 4)
        for g, kv in s["groups"].items():
            parts = g.split("/")[4:]
            if len(parts) == 1:
                extra[parts[0]] = {k: v[0] for k, v in kv.items()}
    res = shot_stats(scen)
    res["shots_per_scenario"] = sorted({len(v) for v in scen.values()})
    res["scenario_names"] = sorted(scen)
    res["scenario_settings"] = extra
    return res


def main():
    by_sig = collections.defaultdict(list)
    ids = set()
    for f, s in sections():
        sid = s["root"].rsplit("/", 1)[-1]
        if sid in ids:
            continue
        ids.add(sid)
        groups = list(s["groups"].values())
        sig = frozenset(k for g in groups for k in g)
        by_sig[sig].append((sid, groups))
    out = {"sections": len(ids), "signatures": []}
    table = classes.class_table()
    sigs = sorted(by_sig.items(), key=lambda kv: -len(kv[1]))
    matched = classes.match([sig for sig, _ in sigs], table)
    for (sig, items), cls in zip(sigs, matched):
        groups = [g for _, gs in items for g in gs]
        out["signatures"].append({
            "label": label(sig),
            "params": sorted(sig),
            "count": len(items),
            "classes": cls,
            "examples": [i for i, _ in items[:3]],
            "stats": {k: stats(numeric(groups, k)) for k in sorted(sig) if numeric(groups, k)},
        })
    out["labels"] = dict(collections.Counter({l: sum(s["count"] for s in out["signatures"] if s["label"] == l) for l in {s["label"] for s in out["signatures"]}}))
    used = {c for cls in matched for c in cls}
    out["classes_without_data"] = sorted(set(table) - used)
    with open(os.path.join(ROOT, "analysis/camera-classes.tsv"), "w") as fh:
        fh.write("class\tvtable\tslots\tparameters\n")
        for c, (vt, sl, nm) in sorted(table.items()):
            fh.write(f"{c}\t{vt:#x}\t{' '.join(f'{x:x}' for x in sl)}\t{' '.join(sorted(nm))}\n")
    out["director"] = director()
    out["crashmode"] = crashmode()
    with open(os.path.join(ROOT, "analysis/camera-knowledge.json"), "w") as fh:
        json.dump(out, fh, indent=1)
    print(out["director"], out["crashmode"]["scenarios"], out["crashmode"]["plans"], out["sections"], len(out["signatures"]), out["labels"])


if __name__ == "__main__":
    main()
