"""Golden vectors for the joint row handlers (element types 5 to 14) of the Havok solver 0x6bf460, same images as `solve_rows` of golden_island.py (one pair of bodies,
one to three elements in the stream, random floats)."""
import random

import golden_island as gi

SIZES = {23: 0x20, 24: 0x20, 5: 0x30, 6: 0x40, 7: 0x40, 8: 0x40, 9: 0x50, 10: 0x40, 11: 0x20, 12: 0x30, 13: 0x30, 14: 0x40}
TYPES = [5, 6, 7, 8, 9, 10, 11, 12, 13, 14]


def solve_joints(seed=925, n=80, types=None):
    r = random.Random(seed)
    saved = dict(gi.ELEM_SIZE)
    gi.ELEM_SIZE.update(SIZES)
    try:
        rows = []
        for ty in types or TYPES:
            for _ in range(n):
                tys = [ty] * r.randrange(1, 4)
                rows.append(gi._row_case(r, tys))
        return rows
    finally:
        gi.ELEM_SIZE.clear()
        gi.ELEM_SIZE.update(saved)


def solve_steps(seed=926, n=80):
    """Types 23 (copies inverse masses into the accumulators) and 24 (velocity kick weighted by the step index): three steps of two sweeps, so the step index matters."""
    r = random.Random(seed)
    saved, orig = dict(gi.ELEM_SIZE), gi._solver_env
    gi.ELEM_SIZE.update(SIZES)
    gi._solver_env = lambda rr, inp, nbody, steps, micro: orig(rr, inp, nbody, 3, 2)
    try:
        rows = []
        for ty in (23, 24):
            for _ in range(n):
                rows.append(gi._row_case(r, [ty] * r.randrange(1, 4)))
        return rows
    finally:
        gi._solver_env = orig
        gi.ELEM_SIZE.clear()
        gi.ELEM_SIZE.update(saved)
