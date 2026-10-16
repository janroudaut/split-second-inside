"""Orthographic wireframe render (3 views) of an r0108, for visual validation."""
import sys
import numpy as np
import matplotlib
matplotlib.use('Agg')
import matplotlib.pyplot as plt
from matplotlib.collections import LineCollection
import r0108
from export_obj import load


def render(path, out, max_tris=60000):
    d, r, stream = load(path)
    ms = r0108.meshes(d, r, stream)
    segs = []
    for m in ms:
        t = m['tris']
        if len(t) > max_tris:
            t = t[:: len(t) // max_tris + 1]
        segs.append(m['pos'][t])
    tri = np.concatenate(segs)
    fig, axs = plt.subplots(1, 3, figsize=(18, 6))
    for ax, (i, j, name) in zip(axs, [(0, 2, 'x-z (dessus)'), (0, 1, 'x-y (face)'), (2, 1, 'z-y (côté)')]):
        lines = np.concatenate([tri[:, [0, 1]][:, :, [i, j]], tri[:, [1, 2]][:, :, [i, j]]])
        ax.add_collection(LineCollection(lines, linewidths=0.2, colors='k'))
        ax.set_xlim(tri[:, :, i].min(), tri[:, :, i].max())
        ax.set_ylim(tri[:, :, j].min(), tri[:, :, j].max())
        ax.set_aspect('equal')
        ax.set_title(name)
    fig.savefig(out, dpi=80)


if __name__ == '__main__':
    render(sys.argv[1], sys.argv[2])
