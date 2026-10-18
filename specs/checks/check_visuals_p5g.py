#!/usr/bin/env python3
"""P5g (docs/40 section 13): the final overlay shader (cube + gradient + vignette), the cube blend shader, the car paint constant c63.z, the colour cube files.

Facts: `ss_gradient_and_vignette` registers and formulas, `color_cube_blending` is a lerp of two slots, c63.z scales the paint albedo and picks the texture by
diffuse alpha, every colorcubes/<set>/<state>.textures is one 1024x32 BGRA image, the Start Grid state values.
"""
import os
import re
import struct
import sys

from common import ROOT, check, done
import levelark as la

sys.path.insert(0, os.path.join(ROOT, "tools/shaders"))
import d3d9dis as D

if not la.present():
    print("SKIP game folder absent")
    sys.exit(0)
p = f"{ROOT}/out/resident/global_shader_combos/global_shader_combos.fxc"
if not os.path.exists(p):
    print("SKIP out/resident/global_shader_combos missing")
    sys.exit(0)
fx = open(p, "rb").read()


def find(names):
    for _, c in D.scan(fx):
        if c[:4] == b"\x00\x03\xff\xff":
            _, ct = D.decode(c)
            ns = {a: r for a, _, r, _ in (D.ctab_consts(ct[0]) if ct else [])}
            if set(ns) == set(names):
                return c, ns


ov = find(["PosUVPassThru_texture", "color_cube_blending", "color_cube_color_cube_texture", "color_cube_half_texel_size", "color_cube_scaling", "color_cube_slice_width",
           "color_cube_slice_width_tex_coord", "ss_gradient_and_vignette_gradColour", "ss_gradient_and_vignette_gradParams", "ss_gradient_and_vignette_vigColour",
           "ss_gradient_and_vignette_vigParams", "sspostprocessing_uvOffsetAndScale"])
check("the cube + gradient + vignette overlay exists", ov is not None)
c, ns = ov
check("overlay registers: blend 101, slice 102/103, half texel 104, scale 105, gradient 106/107, vignette 108/109, viewport 110",
      [ns[k] for k in ("color_cube_blending", "color_cube_slice_width", "color_cube_slice_width_tex_coord", "color_cube_half_texel_size", "color_cube_scaling",
                       "ss_gradient_and_vignette_gradColour", "ss_gradient_and_vignette_gradParams", "ss_gradient_and_vignette_vigColour", "ss_gradient_and_vignette_vigParams",
                       "sspostprocessing_uvOffsetAndScale")] == [101, 102, 103, 104, 105, 106, 107, 108, 109, 110])
t = "\n".join(D.disasm(c)[0])
check("gradient: lerp to the tint by gradColour.w, smoothstep of the height ratio raised to the power c107.y",
      all(s in t for s in ("lrp_pp r1.xyz, c106.wwww, c106, r0", "rcp r0.w, c107.xxxx", "pow_pp r1.w, r0.wwww, c107.yyyy", "lrp_pp r4.xyz, r1.wwww, r0, r1")))
check("vignette: uv - 0.5 scaled by c109.xy, length against c109.z..w, smoothstep, mix to c108",
      all(s in t for s in ("mul_pp r1.xy, r1, c109", "add_pp r0.w, r0.wwww, -c109.zzzz", "mad_pp oC0.xyz, r0.wwww, r0, r4")))
blend = find(["color_cube_blending_color_cube_texture_slot1", "color_cube_blending_color_cube_texture_slot2", "color_cube_blending_color_cubes_blending"])
check("the cube blend shader lerps slot 1 to slot 2 by c100", blend is not None and "mad_pp oC0.xyz, c100.xxxx, r0, r1" in "\n".join(D.disasm(blend[0])[0]))

body = open(f"{ROOT}/scratchpad/P5e/car_f7748979_e505a7b4.ps", "rb").read() if os.path.exists(f"{ROOT}/scratchpad/P5e/car_f7748979_e505a7b4.ps") else None
if body:
    bt = "\n".join(D.disasm(body)[0])
    check("car paint: diffuse alpha * c63.z picks the texture over the paint, c63.z also scales the albedo",
          "mul_pp r2.z, r6.wwww, c63.zzzz" in bt and "mul_pp r5.xyz, r4.yzww, c63.zzzz" in bt and "lrp_pp r4.yzw, r2.zzzz, r6.xxyz, r5.xxyz" in bt)

res = la.Ark(la.DATA + "/resident.ark")
db = res.get("postprocessdatabase/postprocessdatabase.params").decode("latin1").replace("\r\n", "\n")
m = re.search(r"/PostProcessDatabase/Start Grid/ColorCube:\n(.*?)\n\n", db, re.S).group(1)
check("Start Grid: cube blending 0, input blending 0.85", "'b; Color Cube Blending' = 0.0" in m and "'c; Color Cube Input Blending' = 0.85" in m)
check("Start Grid overwrites tone mapping, bloom, colour cube, motion blur and nothing else",
      all(re.search(rf"/Start Grid:\n(?:.*\n)*?\t'{k}' = {v};", db) for k, v in (("d; Overwrite Tone Mapping Configuration", "true"), ("e; Overwrite Bloom Configuration", "true"),
          ("e; Overwrite Color Cube Configuration", "true"), ("g; Overwrite Motion Blur Configuration", "true"), ("h; Overwrite Gradient Configuration", "false"),
          ("i; Overwrite Vignette Configuration", "false"), ("f; Overwrite DOF Configuration", "false"))))

ok = n = 0
for lv in ("downtown", "airport_test_03", "docks", "graveyard"):
    a = la.Ark(f"{la.DATA}/environments/levels/{lv}.ark")
    for sdir in ("morning", "afternoon", "midday", "sunrise", "sunset"):
        for st in ("default", "start_grid", "pause_menu", "race_finished", "powerplay_takedown", "results_screen"):
            path = f"colorcubes/{sdir}/{st}.textures"
            if not a.has(path):
                continue
            n += 1
            d = a.get(path)
            i = d.find(b"DDS ")
            h, w = struct.unpack_from("<II", d, i + 12)
            masks = struct.unpack_from("<IIII", d, i + 92)
            ok += (w, h) == (1024, 32) and masks == (0xFF0000, 0xFF00, 0xFF, 0xFF000000) and struct.unpack_from("<I", d, i + 88)[0] == 32
check(f"every cube ({n}) is one 1024x32 A8R8G8B8 image", n >= 20 and ok == n, f"{ok}/{n}")
done()
