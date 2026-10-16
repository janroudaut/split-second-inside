"""Builds analysis/camera-knowledge.json from the unnamed Cameras/Data sections and the CameraDirector grammar."""
import collections, glob, json, os, statistics, sys

sys.path.insert(0, os.path.dirname(__file__))
import params

ROOT = os.path.join(os.path.dirname(__file__), "..", "..")

# First matching rule wins; labels are inferred from parameter names only.
RULES = [
    ("rail", {"SplineID", "TimeToTraverse"}),
    ("rail-timed", {"SplineID", "SplineTraversalTime"}),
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
    ("subject", {"SubjectID"}),
    ("depth-of-field", {"Far", "Near"}),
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
    for f in sorted(glob.glob(os.path.join(ROOT, "out/**/*.txt"), recursive=True)):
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


def director():
    scen = collections.defaultdict(lambda: collections.defaultdict(dict))
    for f, s in sections_of("/CameraDirector/"):
        s["root"] = s["root"]
        root = s["root"].split("/")
        if len(root) < 4 or "Sequence" not in root[2]:
            continue
        kind, name = root[2:4]
        for g, kv in s["groups"].items():
            parts = g.split("/")[4:]
            if parts and parts[0].startswith("Shot"):
                scen[(kind, name)][parts[0]].update({(parts[1] if len(parts) > 1 else "") + "|" + k: v[0] for k, v in kv.items()})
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
    for sig, items in sorted(by_sig.items(), key=lambda kv: -len(kv[1])):
        groups = [g for _, gs in items for g in gs]
        out["signatures"].append({
            "label": label(sig),
            "params": sorted(sig),
            "count": len(items),
            "examples": [i for i, _ in items[:3]],
            "stats": {k: stats(numeric(groups, k)) for k in sorted(sig) if numeric(groups, k)},
        })
    out["labels"] = dict(collections.Counter({l: sum(s["count"] for s in out["signatures"] if s["label"] == l) for l in {s["label"] for s in out["signatures"]}}))
    out["director"] = director()
    with open(os.path.join(ROOT, "analysis/camera-knowledge.json"), "w") as fh:
        json.dump(out, fh, indent=1)
    print(out["director"], out["sections"], len(out["signatures"]), out["labels"])


if __name__ == "__main__":
    main()
