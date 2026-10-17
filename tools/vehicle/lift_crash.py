"""SSA lifting of crash-state functions with the standard layout.

usage: lift_crash.py 0xFUNC [--state=N] [--path=0,1,...] [--ecx=st|own|none] [--args=ctx|...] [--kind=N]

Regions (symbolic floats): st (state record), own (crash-state object), ctx, body, ev. Pointers are wired as in the game:
[st]=own, [ctx+0x58]=body, [ctx+0x50]=ev, [body+0xd0]=motion vtable whose slots are recorded (not executed).
"""
import argparse
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import ssa  # noqa: E402

ST, OWN, CTX, BODY, EV, EXTRA = 0x30000000, 0x31000000, 0x32000000, 0x33000000, 0x34000000, 0x35000000
VT = 0x36000000


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("func")
    ap.add_argument("--state", type=int, default=3)
    ap.add_argument("--path", default="")
    ap.add_argument("--ecx", default="st")
    ap.add_argument("--args", default="ctx")
    ap.add_argument("--default", type=int, default=-1, help="decision used when --path is exhausted (-1: stop)")
    ap.add_argument("--hooks", default="", help="extra call hooks addr:pops:name,...")
    ns = ap.parse_args()
    regions = {"st": (ST, 0x140), "own": (OWN, 0x23D0), "ctx": (CTX, 0x80), "body": (BODY, 0x400), "ev": (EV, 0x100), "x": (EXTRA, 0x400)}
    class Sym(ssa.SymEmu):
        def fcmp(self, a, b):
            if ns.default >= 0 and not self.path and (isinstance(a, ssa.Ex) or isinstance(b, ssa.Ex)):
                self.path.append(ns.default)
            super().fcmp(a, b)
    em = Sym(regions, [int(x) for x in ns.path.split(",") if x])
    em.w32(ST, OWN)
    em.w32(ST + 0xC, ns.state)
    em.w32(CTX + 0x58, BODY)
    em.w32(CTX + 0x50, EV)
    em.w32(BODY + 0xD0, VT)
    calls = []
    for slot in range(0, 0x80, 4):
        em.w32(VT + slot, 0x70000000 + slot)

        def mk(s):
            def h(e):
                p = e.r32(e.regs["esp"])
                base = EXTRA + 0x20 * len(calls)
                for k in range(4):
                    e.wf(base + 4 * k, e.rf(p + 4 * k))
                calls.append(("slot+0x%x" % s, "-> x[0x%x..]" % (0x20 * len(calls))))
            return h
        em.hook(0x70000000 + slot, mk(slot), pops=4)
    em.hook(0x6345F0, lambda e: calls.append(("wake", [])), pops=0)
    for h in [x for x in ns.hooks.split(",") if x]:
        a, pops, name = h.split(":")

        def mk2(nm):
            def hh(e):
                calls.append((nm, [hex(e.r32(e.regs["esp"] + 4 * k)) for k in range(4)]))
            return hh
        em.hook(int(a, 16), mk2(name), pops=int(pops, 0))
    ecx = {"st": ST, "own": OWN, "none": None, "ctx": CTX, "body": BODY}[ns.ecx]
    args = [{"ctx": CTX, "st": ST, "own": OWN, "body": BODY}.get(a, None) for a in ns.args.split(",") if a]
    em.call(int(ns.func, 16), ecx=ecx, args=args)
    ssa.emit(em, regions)
    for c in calls:
        print("  call", c[0], c[1])


if __name__ == "__main__":
    main()
