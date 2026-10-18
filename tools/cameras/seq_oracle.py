"""Oracle for the sequence-camera behaviors: runs the ORIGINAL update functions on the interpreter `tools/vehicle/emu.py`.

Covered: OffsetToSubject 0xa60d20, LookAt 0xa59280, LookAtThirds 0xa59950, Damping 0xa5bdf0, FixedToWorld base camera 0xa62e10 and
the spline evaluator 0xa54f20. Data objects are filled at the offsets the setters store at (`setters.py`, specs/checks/check_seq_camera.py).
Subjects are the executable's own `cVehicleSubject` (vtable 0xc5a15c), so the real getters (position slot 1, rotation slot 2) run.
"""
import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, os.path.join(ROOT, "tools/vehicle"))
import emu as _emu  # noqa: E402
from emu import Emu, bits, f32  # noqa: E402

_emu.ROUND_TRANSCENDENTALS = True  # the camera crates round every libm call to f32 (docs/review/06b section 4.1)

BEH = 0x40000000
CAM = 0x41000000
DATA = 0x42000000
SUBJ = 0x43000000
SUBJS = 0x44000000
SPL = 0x45000000
OUT = 0x46000000
SUBJ_VT = 0xC5A15C


class Rig(Emu):
    def __init__(self):
        super().__init__()
        self.hook(0x7D8120, lambda e: None, pops=0)
        self.hook(0x758980, lambda e: e.fpush(f32(math.asin(max(-1.0, min(1.0, e.fpop()))))), pops=0)
        self.hook(0x757E40, lambda e: e.fpush(f32(math.acos(max(-1.0, min(1.0, e.fpop()))))), pops=0)

    def vec(self, a, v):
        for i, x in enumerate(v):
            self.wf(a + 4 * i, x)

    def rdv(self, a, n=3):
        return [self.rf(a + 4 * i) for i in range(n)]

    def camera(self, pos, basis, fov=0.0):
        self.vec(CAM + 4, pos)
        for r, row in enumerate(basis):
            self.vec(CAM + 0x14 + 0x10 * r, row)
        self.wf(CAM + 0x44, fov)

    def read_camera(self):
        return {"pos": self.rdv(CAM + 4), "basis": [self.rdv(CAM + 0x14 + 0x10 * r) for r in range(3)], "fov": self.rf(CAM + 0x44)}

    def subjects(self, subs, array=SUBJS, vels=None):
        """subs: {id: (pos, rot rows)}; the other slots of the 16-entry array stay null. `vels` {id: velocity}."""
        for i in range(16):
            self.w32(array + 4 * i, 0)
        for i, (pos, rot) in subs.items():
            a = SUBJ + 0x200 * i
            self.w32(a, SUBJ_VT)
            self.vec(a + 4, pos)
            for r, row in enumerate(rot):
                self.vec(a + 0x14 + 0x10 * r, row)
            if vels and i in vels:
                self.vec(a + 0x44, vels[i])
            self.w32(array + 4 * i, a)

    def invoke(self, fn, ecx, args):
        self.regs["esp"] = 0x7FF00000
        self.call(fn, ecx=ecx, args=args)


def offset_to_subject(r, data, cam, subs, dt=0.0):
    r.w32(BEH + 0x54, DATA)
    r.w32(DATA + 0x4C, data["subject_id"] & 0xFFFFFFFF)
    r.wb(DATA + 0x50, bytes([data["ignore_orientation"]]))
    r.camera(**cam)
    r.subjects(subs)
    r.invoke(0xA60D20, BEH, [dt, CAM, SUBJS])
    return r.read_camera()


def look_at(r, data, cam, subs, timer, dt):
    """One LookAt update (0xa59280); `timer` is the behavior's own clock before the call. Returns (camera, new timer)."""
    r.w32(BEH + 0x54, DATA)
    r.wf(BEH + 0x58, timer)
    r.wf(DATA + 0x4C, data["delay"])
    r.wf(DATA + 0x50, data["transition"])
    r.w32(DATA + 0x54, data["subject_id"] & 0xFFFFFFFF)
    r.wf(DATA + 0x58, data.get("offset", 0.0))
    r.wb(DATA + 0x5C, bytes([data.get("enable_limits", 0)]))
    r.wf(DATA + 0x60, data.get("horizontal_limit", 180.0))
    r.wf(DATA + 0x64, data.get("vertical_limit", 180.0))
    r.camera(**cam)
    r.subjects(subs)
    r.invoke(0xA59280, BEH, [dt, CAM, SUBJS])
    return r.read_camera(), r.rf(BEH + 0x58)


def look_at_thirds(r, data, cam, subs):
    r.w32(BEH + 0x54, DATA)
    r.w32(DATA + 0x4C, data["subject_id"] & 0xFFFFFFFF)
    r.wb(DATA + 0x50, bytes([data.get("enable_limits", 0)]))
    r.w32(DATA + 0x54, data["third"])
    r.camera(**cam)
    r.subjects(subs)
    r.invoke(0xA59950, BEH, [0.0, CAM, SUBJS])
    return r.read_camera()


def spline_eval(r, cps, length, dist, fn=0xA54F20, xform=None):
    """0xa54f20 (or `fn`, 0xa53760 takes a fraction): transform (3 rows + position) at `dist` along a spline of control points
    [(pos, rows, segment_length)]."""
    obj = SPL + 0x100
    r.w32(SPL, obj)
    r.wb(SPL + 8, b"\x01")
    r.w32(obj + 4, len(cps))
    r.w32(obj + 8, SPL + 0x1000)
    r.wf(obj + 0x4C, length)
    xrows, xpos = xform if xform else ([[1.0 if j == k else 0.0 for j in range(3)] for k in range(3)], [0.0, 0.0, 0.0])
    for k in range(3):
        r.vec(obj + 0xC + 0x10 * k, xrows[k])
    r.vec(obj + 0x3C, xpos)
    for i, (pos, rows, seg) in enumerate(cps):
        a = SPL + 0x1000 + 0x48 * i
        for k in range(3):
            r.vec(a + 0x10 * k, rows[k])
        r.vec(a + 0x30, pos)
        r.wf(a + 0x44, seg)
    r.invoke(fn, SPL, [OUT, dist])
    return {"rows": [r.rdv(OUT + 0x10 * k) for k in range(3)], "pos": r.rdv(OUT + 0x30)}


def damping_sequence(r, data, frames, subs):
    """Damping (0xa5bdf0) over successive frames; `frames` = [(dt, camera)], state lives in the behavior object between calls."""
    r.w32(BEH + 0x54, DATA)
    r.w32(DATA + 0x4C, data["subject_id"] & 0xFFFFFFFF)
    r.wf(DATA + 0x50, data["pos_tau"])
    r.wb(DATA + 0x54, bytes([data["pos"]]))
    r.wf(DATA + 0x58, data["orientation_tau"])
    r.wb(DATA + 0x5C, bytes([data["orientation"]]))
    r.wf(DATA + 0x60, data["fov_tau"])
    r.wb(DATA + 0x64, bytes([data["fov"]]))
    r.wb(DATA + 0x65, bytes([0]))
    r.wb(BEH + 0x58, bytes([1]))
    out = []
    for dt, cam in frames:
        r.camera(**cam)
        r.subjects(subs)
        r.invoke(0xA5BDF0, BEH, [dt, CAM, SUBJS])
        out.append(r.read_camera())
    return out


FAKE_VT = 0x47000000
STUB = 0x47000100


def camera_vtable(r):
    """The output camera's slot 1 (called first by both base updates) is a no-op for the golden runs."""
    r.w32(CAM, FAKE_VT)
    r.w32(FAKE_VT + 4, STUB)
    r.hook(STUB, lambda e: None, pops=0)


def read_camera_full(r):
    c = r.read_camera()
    c.update({"fov43": r.rf(CAM + 0x48), "aux0": r.rf(CAM + 0x4C), "range": r.rf(CAM + 0x54), "progress": r.rf(CAM + 0x6C), "ttt": r.rf(CAM + 0x70)})
    return c


def fixed_to_world(r, data, set_pos, set_basis, set_fov, cam_in):
    """cFixedToWorldCamera base update 0xa62e10; `data` keys follow the setter offsets 0x4c..0x7a."""
    camera_vtable(r)
    r.camera(**cam_in)
    r.w32(BEH + 4, CAM)
    r.w32(BEH + 0x12C, DATA)
    r.vec(DATA + 0x4C, data["pos"])
    r.vec(DATA + 0x5C, data["quat"])
    r.wf(DATA + 0x6C, data["fov169"])
    r.wf(DATA + 0x70, data["fov43"])
    r.wf(DATA + 0x74, data["range"])
    r.wb(DATA + 0x78, bytes([data["init"]]))
    r.wb(DATA + 0x79, bytes([data["use_pos"]]))
    r.wb(DATA + 0x7A, bytes([data["use_ori"]]))
    r.vec(BEH + 0x160, set_pos)
    for k in range(3):
        r.vec(BEH + 0x130 + 0x10 * k, set_basis[k])
    r.wf(BEH + 0x170, set_fov)
    r.invoke(0xA62E10, BEH, [0.0])
    return read_camera_full(r)


def fixed_to_spline_sequence(r, data, cps, length, dts):
    """cFixedToSplineCamera base update 0xa630e0 over successive frames (state: clock at +0x174)."""
    r.hook(0xA52DE0, lambda e: None, pops=4)
    camera_vtable(r)
    r.w32(BEH + 4, CAM)
    r.w32(BEH + 0x12C, DATA)
    r.w32(BEH + 0x130, SPL)
    r.wf(BEH + 0x174, 0.0)
    r.w32(DATA + 0x4C, data["spline_id"] & 0xFFFFFFFF)
    r.wf(DATA + 0x50, data["fov169"])
    r.wf(DATA + 0x54, data["fov43"])
    r.wf(DATA + 0x58, data["range"])
    r.wb(DATA + 0x5C, bytes([data["use_pos"]]))
    r.wf(DATA + 0x60, data["pos_on"])
    r.wb(DATA + 0x64, bytes([data["animate"]]))
    r.wf(DATA + 0x68, data["ttt"])
    r.wb(DATA + 0x6C, bytes([0]))
    r.wb(DATA + 0x88, bytes([0]))
    r.wb(DATA + 0x89, bytes([data["loop"]]))
    obj = SPL + 0x100
    r.w32(SPL, obj)
    r.wb(SPL + 8, b"\x01")
    r.w32(obj + 4, len(cps))
    r.w32(obj + 8, SPL + 0x1000)
    r.wf(obj + 0x4C, length)
    for k in range(3):
        r.vec(obj + 0xC + 0x10 * k, [1.0 if j == k else 0.0 for j in range(3)])
    r.vec(obj + 0x3C, [0.0, 0.0, 0.0])
    for i, (pos, rows, seg) in enumerate(cps):
        a = SPL + 0x1000 + 0x48 * i
        for k in range(3):
            r.vec(a + 0x10 * k, rows[k])
        r.vec(a + 0x30, pos)
        r.wf(a + 0x44, seg)
    r.camera([0, 0, 0], [[1, 0, 0], [0, 1, 0], [0, 0, 1]])
    out = []
    for dt in dts:
        r.invoke(0xA630E0, BEH, [dt])
        out.append(read_camera_full(r))
    return out


def curve_object(r, addr, samples, xmax, scale):
    """The uniform-sample curve object read by 0x579220 (layout as tools/cameras/chase_oracle.py)."""
    n = len(samples)
    r.w32(addr + 8, n)
    r.w32(addr + 0xC, addr + 0x20)
    for k, v in enumerate(samples):
        r.wf(addr + 0x20 + 4 * k, v)
    step = f32(xmax / (n - 1))
    r.wf(addr + 0x10, xmax)
    r.wf(addr + 0x14, step)
    r.wf(addr + 0x18, f32(1.0 / step))
    r.wf(addr + 0x1C, scale)


def follow_spline_sequence(r, data, cps, length, dts):
    """cFollowSplineBehavior 0xa609b0 over successive frames (clock at this+0x9c)."""
    r.hook(0xA52DE0, lambda e: None, pops=4)
    r.w32(BEH + 0x54, DATA)
    r.w32(BEH + 0x58, SPL)
    r.wf(BEH + 0x9C, 0.0)
    r.w32(DATA + 0x4C, 7)
    r.wb(DATA + 0x50, bytes([data["use_pos"]]))
    r.wf(DATA + 0x54, data["pos_on"])
    r.wb(DATA + 0x58, bytes([data["animate"]]))
    r.wf(DATA + 0x5C, data["ttt"])
    r.wb(DATA + 0x60, bytes([0]))
    curve_object(r, DATA + 0x64, data["curve"], data["curve_max"], data["curve_scale"])
    obj = SPL + 0x100
    r.w32(SPL, obj)
    r.wb(SPL + 8, b"\x01")
    r.w32(obj + 4, len(cps))
    r.w32(obj + 8, SPL + 0x1000)
    r.wf(obj + 0x4C, length)
    for k in range(3):
        r.vec(obj + 0xC + 0x10 * k, [1.0 if j == k else 0.0 for j in range(3)])
    r.vec(obj + 0x3C, [0.0, 0.0, 0.0])
    for i, (pos, rows, seg) in enumerate(cps):
        a = SPL + 0x1000 + 0x48 * i
        for k in range(3):
            r.vec(a + 0x10 * k, rows[k])
        r.vec(a + 0x30, pos)
        r.wf(a + 0x44, seg)
    r.camera([0, 0, 0], [[1, 0, 0], [0, 1, 0], [0, 0, 1]])
    out = []
    for dt in dts:
        r.invoke(0xA609B0, BEH, [dt, CAM])
        out.append(read_camera_full(r))
    return out


def fixed_to_subject_sequence(r, data, subs, vels, frames, set_pos=(0, 0, 0), set_basis=((1, 0, 0), (0, 1, 0), (0, 0, 1)), set_fov=0.0, set_fov43=0.0):
    """cFixedToSubjectCamera base update 0xa63a40 (subjects live in the camera object at +0xac); `frames` = [(dt, subs, vels)]."""
    camera_vtable(r)
    r.w32(BEH + 4, CAM)
    r.w32(BEH + 0x12C, DATA)
    r.vec(DATA + 0x4C, data["offset"])
    r.wf(DATA + 0x5C, data["scale"])
    r.wf(DATA + 0x60, data["fov169"])
    r.wf(DATA + 0x64, data["fov43"])
    r.wf(DATA + 0x68, data["range"])
    r.w32(DATA + 0x6C, data["subject_id"] & 0xFFFFFFFF)
    r.vec(DATA + 0x70, data["quat"])
    for off, key in ((0x80, "init"), (0x81, "fix_world"), (0x82, "ignore"), (0x83, "lock_up"), (0x84, "use_vel"), (0x85, "just_y")):
        r.wb(DATA + off, bytes([data[key]]))
    r.vec(BEH + 0x160, set_pos)
    for k in range(3):
        r.vec(BEH + 0x130 + 0x10 * k, set_basis[k])
    r.wf(BEH + 0x170, set_fov)
    r.wf(BEH + 0x174, set_fov43)
    r.wb(BEH + 0x178, bytes([1]))
    out = []
    for dt, subs_f, vels_f in frames:
        r.subjects(subs_f, array=BEH + 0xAC, vels=vels_f)
        r.camera([0, 0, 0], [[1, 0, 0], [0, 1, 0], [0, 0, 1]])
        r.invoke(0xA63A40, BEH, [dt])
        c = read_camera_full(r)
        c["set_pos"] = r.rdv(BEH + 0x160)
        out.append(c)
    return out
