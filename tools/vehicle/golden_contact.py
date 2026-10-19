"""Golden vectors for the new-contact-point routine 0x65bbd0(world, context, constraint) of the Havok island solve (docs/25 section 18): for every point of the constraint
whose property record has flag bit 0, the approach speed along the normal sets the record's words `+0` (impulse scale), `+4` (restitution offset) and `+0x10` (state).
Synthetic images; the bytes are the executable's. The listener calls (0x63db00, 0x63d0d0, 0x65eb50, 0x63e4a0) are no-ops; the bounce path (0x65eb50) is not generated."""
import random

from emu import f32, bits
from golden import rnd_f
from vmem import Env

CT, ACCA, ACCB, BA, BB, C, OWN, ENT = 0x2A000000, 0x2A010000, 0x2A020000, 0x2A100000, 0x2A200000, 0x2A300000, 0x2A500000, 0x2A700000
W1, W2, W3 = 0x2A600000, 0x2A900000, 0x2A800000
CAP, STRIDE = 4, 0x14
HK_REAL_MAX = f32(3.4028234663852886e38)


def case(r, shipped=False):
    e = Env()
    inp = []
    e.wb(C, bytes([0xA5]) * 0x100)
    e.w32(CT + 0x30, ACCA)
    e.w32(CT + 0x34, ACCB)
    e.w32(CT + 0x48, OWN)
    e.w32(OWN + 0x28, ENT)
    ef = r.randrange(256)
    e.wb(ENT + 0x12, bytes([ef]))
    inp.append(("ient12", ef))
    e.w32(OWN + 0x14, BA)
    e.w32(OWN + 0x18, BB)
    for b in (BA, BB):
        e.wb(b + 0x1F4, bytes(2))
    e.w32(BA + 8, W1)
    e.w32(BB + 8, W1)
    e.w32(W1 + 0x6C, W2)
    e.w32(W2 + 0x64, W3)
    n = r.randrange(1, 5)
    e.wb(C + 4, n.to_bytes(2, "little"))
    e.wb(C + 6, CAP.to_bytes(2, "little"))
    e.wb(C + 0xA, bytes([STRIDE]))
    thr = HK_REAL_MAX if shipped or r.random() < 0.6 else r.choice([0.0, 0.5, 2.0, 10.0])
    e.wf(W3 + 0x70, thr)
    inp.append(("fthr", thr))
    dt = r.choice([f32(1 / 480), f32(1 / 60), rnd_f(r, 0.001, 0.05)])
    e.wf(CT, dt)
    inp.append(("fdt", dt))
    for name, base, acc in (("a", BA, ACCA), ("b", BB, ACCB)):
        v = [rnd_f(r, -8, 8) for _ in range(3)]
        w = [rnd_f(r, -5, 5) for _ in range(3)]
        im = r.choice([0.0, 1.0 / 1400, 0.01, rnd_f(r, 0, 1)])
        p = [rnd_f(r, -3, 3) for _ in range(3)]
        for k in range(3):
            e.wf(base + 0x1A0 + 4 * k, v[k])
            e.wf(base + 0x1B0 + 4 * k, w[k])
            e.wf(acc + 0x40 + 4 * k, p[k])
        e.wf(base + 0x19C, im)
        inp += [("fv" + name, v), ("fw" + name, w), ("fim" + name, im), ("fp" + name, p)]
    props = C + 0x30 + 32 * CAP
    for k in range(n):
        pt = [rnd_f(r, -3, 3) for _ in range(3)]
        nm = [rnd_f(r, -1, 1) for _ in range(3)]
        d = rnd_f(r, -0.2, 0.2)
        for j in range(3):
            e.wf(C + 0x30 + 32 * k + 4 * j, pt[j])
            e.wf(C + 0x40 + 32 * k + 4 * j, nm[j])
        e.wf(C + 0x4C + 32 * k, d)
        pr = props + STRIDE * k
        for off in range(0, STRIDE, 4):
            e.w32(pr + off, 0xA5A5A5A5)
        fr, rs, lim = r.randrange(256), r.choice([0, 1, 5, 20, 38, 40, 90, 127]), r.randrange(4)
        fl = r.choice([1, 1, 1, 0, 3, 0xFE])
        e.wb(pr + 0xC, bytes([fr, rs, lim, fl]))
        inp += [("fpt%d" % k, pt), ("fnm%d" % k, nm), ("fd%d" % k, d), ("ipr%d" % k, [fr, rs, lim, fl])]
    inp.append(("n", n))
    for h in (0x63DB00, 0x63D0D0, 0x65EB50, 0x63E4A0):
        e.hook(h, lambda em: None, pops=0)
    e.run_fn(0x65BBD0, args=(0, CT, C))
    out = [("p%d_%02x" % (k, off), e.r32(props + STRIDE * k + off)) for k in range(n) for off in range(0, STRIDE, 4)]
    out.append(("ent12", e.rb(ENT + 0x12, 1)[0]))
    return inp, out


def new_points(seed=923, n=300):
    r = random.Random(seed)
    return [case(r, shipped=True)] + [case(r) for _ in range(n)]
