"""SPEC data-2: only 6 of the 25 `Mods/Collisions` parameter names of the handling file exist as strings in the exe.

  The six are the CarToWallLikeGeometry angular velocity limits (also referenced by FUN_008df100); the other 19
  (CarToCar, CarToEnvironment, CarToKeyframedObject, CarToSmallObjects, WheelRaycast) are absent, so the code does not
  look them up by name. They belong to the second tree (the Havok vehicle kit data plus game modifiers, see
  check_vehicle_configs.py), not to the name-bound game config. This check pins the measurement.
"""
import re
from common import GAME, ROOT, check, done

lines = open(ROOT + "/out/resident/_unnamed/90cdaf0b.txt", encoding="latin1").read().split("\n")
exe = open(GAME + "/SplitSecond.exe", "rb").read()
group, names = None, []
for line in lines:
    if re.match(r"^/Vehicles/Handling/Default/Mods/Collisions/[^:]*:$", line):
        group = line[:-1].split("/")[-1]
        continue
    if line.startswith("/"):
        group = None
        continue
    m = re.match(r"^\t'?(\d+;)?([^'=]+?)'? = ", line)
    if group and m:
        names.append((group, m.group(2).strip()))
present = sorted(n for g, n in names if b"\x00" + n.encode() + b"\x00" in exe)
expected = sorted(f"{a}AngularVelocityLimit{b}" for a in ("Pitch", "Roll", "Yaw") for b in ("", "CrashState"))
check("the handling file has 25 parameters under Mods/Collisions", len(names) == 25, f"count={len(names)}")
check("exactly the 6 wall-like-geometry limits exist as exact strings in the exe", present == expected, f"present={present}")
done()
