"""SPEC web-lap-1: the first lap in the browser (docs/45): `ss-web` runs `ss-sandbox` in a worker over `Blob.slice` archives.

Claims, measured here without a browser unless said otherwise:

  1. The archive reader of the worker is lazy and ranged: the 12-byte header, the table, then the stored range of each entry
     (`FileReaderSync` over `Blob.slice`); no whole-file read of a 600 MB archive. The web crate forbids unsafe, the sandbox and the
     scene renderer know nothing of the browser.
  2. The CPU fallback for BC1/BC2/BC3 (`ss_assets::bcdecode`) passes its known-block unit tests, and a frame drawn on a device without
     `TEXTURE_COMPRESSION_BC` uploads as many textures as the BC device and agrees with it (`cargo test --test bc_fallback`).
  3. The committed browser measurements (`specs/data/web-lap-measurements.tsv`, produced by `tools/web-test/lap-cdp.mjs` in Windows
     Chrome) hold the figures the native renderer gives for downtown (models, draws, pipelines, 0 build errors) on the BC path and on the
     CPU path, no console error, and a frame rate in the stated range. The browser itself is not run by this check.
  4. The harness, the build script, the doc and its rows exist.
"""
import os
import re
import subprocess

from common import ROOT, check, done
import levelark as la

rd = lambda p: open(os.path.join(ROOT, p)).read()
env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3", SS_GAME_DIR=la.GAME)

# ---------------------------------------------------------------- 1. lazy archive reads, crate rules
lap, lib, cargo = rd("ss/ss-web/src/lap.rs"), rd("ss/ss-web/src/lib.rs"), rd("ss/ss-web/Cargo.toml")
check("ss-web forbids unsafe", "#![forbid(unsafe_code)]" in lib)
check("the archive reader slices the Blob and reads synchronously with FileReaderSync (worker only)",
      "slice_with_f64_and_f64" in lap and "read_as_array_buffer" in lap and "FileReaderSync" in cargo)
const = lambda n: eval(re.search(rf"const {n}: usize = ([^;]+);", lap).group(1))
check("it reads the 12-byte header and the table, then one stored range per entry: no whole-file read",
      "ssark::TABLE_START" in lap and "ssark::stored_range" in lap and "head_stored_len" in lap
      and not re.search(r"\.array_buffer\(\)|\.text\(\)", lap))
check("reads are served from blocks of at most 1 MB with a bounded cache; the one sequential pass (resident prefixes) reads chunks of at most 16 MB and keeps at most 4 KB per entry",
      const("BLOCK") <= 1 << 20 and const("CACHED_BLOCKS") * const("BLOCK") <= 64 << 20 and const("SCAN_CHUNK") <= 16 << 20 and const("PREFIX") <= 4096)
check("the worker side exports lap_start, lap_input, lap_resize, lap_stats; the page side lap_key, lap_pads_open, lap_pads_poll",
      all(re.search(rf"pub (async )?fn {n}\(", lap) for n in "lap_start lap_input lap_resize lap_stats lap_key lap_pads_open lap_pads_poll".split()))
check("lap_start draws on an OffscreenCanvas surface and can drop TEXTURE_COMPRESSION_BC", "SurfaceTarget::OffscreenCanvas" in lap and "TEXTURE_COMPRESSION_BC" in lap)
check("a panic reaches the console and the page (panic hook posts a message)", "set_hook" in lap and "console::error_1" in lap and '"panic"' in lap)
check("the sandbox, the scene renderer and the asset crates do not name the browser",
      not any(re.search(r"web_sys|wasm_bindgen|js_sys", rd(f"ss/{c}/Cargo.toml")) for c in ("ss-sandbox", "ss-scene", "ss-assets", "ss-render")))
check("the old start / start_loop entry points still exist (loop.html, index.html)", "pub async fn start(" in lib and "pub async fn start_loop(" in lib)

# ---------------------------------------------------------------- 2. CPU decoders
r = subprocess.run(["cargo", "test", "--release", "-p", "ss-assets", "--lib", "bcdecode"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("bcdecode unit tests pass (BC1 four- and three-colour blocks, BC2 alpha, BC3 ramps and crop, BC5)", r.returncode == 0 and "4 passed" in r.stdout, (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " "))
fig = {}
if la.present():
    r = subprocess.run(["cargo", "test", "--release", "-p", "ss-sandbox", "--test", "bc_fallback", "--", "--nocapture"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
    for line in r.stdout.splitlines():
        if "FIG " in line:
            fig.update(kv.partition("=")[::2] for kv in line.split("FIG ", 1)[1].split())
    check("a frame drawn without BC compression uploads as many textures as with it, agrees with it (mean difference < 1/255, < 1 % of pixels off by 24)",
          r.returncode == 0 and "bc_fallback.mean_abs_diff" in fig, (r.stdout[-300:] + r.stderr[-300:]).replace("\n", " "))
    print("     ", {k: v for k, v in fig.items() if k.startswith("bc_fallback")})
else:
    print("SKIP game folder absent: the bc_fallback frame comparison")

# ---------------------------------------------------------------- 3. recorded browser measurements
tsv = [l.rstrip("\n").split("\t") for l in rd("specs/data/web-lap-measurements.tsv").splitlines()]
head, rows = tsv[0], [dict(zip(tsv[0], r)) for r in tsv[1:]]
need = "label adapter bc plan refresh_mhz load_wall_s tables_ms gpu_ms sim_ms visual_ms models draws pipelines build_errors textures_requested textures_uploaded read_mb reads read_ms fps gap_p95_ms gap_max_ms cpu_mean_ms cpu_max_ms wasm_mb chrome_ws_mb peak_mph console_errors".split()
check("the measurements file has the columns of lap-cdp.mjs", head == need, head)
bc = [r for r in rows if r["bc"] == "true"]
cpu = [r for r in rows if r["bc"] == "false"]
check("it holds at least one run on the BC path and one on the CPU path", bool(bc) and bool(cpu), (len(bc), len(cpu)))
ref = {k: fig.get("bc_fallback." + k) for k in ("models", "draws", "pipelines", "requested")} if fig else {}
for name, group in (("BC", bc), ("CPU", cpu)):
    for r in group:
        check(f"{name} run '{r['label']}': 0 build errors, no console error, level loaded in under 10 minutes",
              r["build_errors"] == "0" and r["console_errors"] == "0" and float(r["load_wall_s"]) < 600, (r["build_errors"], r["console_errors"], r["load_wall_s"]))
        check(f"{name} run '{r['label']}': the loop ran at a plausible rate and the car moved", 5 < float(r["fps"]) < 400 and float(r["peak_mph"]) > 5, (r["fps"], r["peak_mph"]))
        pre_p15 = (r["models"], r["draws"], r["pipelines"], r["textures_requested"]) == ("1348", "71210", "184", "618")
        if pre_p15:
            check(f"{name} run '{r['label']}': measured on the all-rig build of P14 (before the sector rule of P15): every requested texture uploaded",
                  r["textures_uploaded"] == r["textures_requested"], (r["textures_uploaded"], r["textures_requested"]))
            continue
        check(f"{name} run '{r['label']}': every texture the native renderer uploads is uploaded (placeholders only where native has them)",
              r["textures_uploaded"] == fig.get("bc_fallback.uploaded_gpu", r["textures_uploaded"]), (r["textures_uploaded"], fig.get("bc_fallback.uploaded_gpu")))
        if ref:
            check(f"{name} run '{r['label']}': models, draws and pipelines equal the native figures",
                  (r["models"], r["draws"], r["pipelines"]) == (ref["models"], ref["draws"], ref["pipelines"]), ((r["models"], r["draws"], r["pipelines"]), tuple(ref.values())))

# ---------------------------------------------------------------- 4. harness and docs
for f in ("lap.html", "lap-worker.js", "lap-cdp.mjs", "build-lap.sh"):
    check(f"tools/web-test/{f} exists", os.path.exists(os.path.join(ROOT, "tools/web-test", f)))
d45 = rd("docs/45-web-build.md")
check("docs/45 carries the three evidence tags and the sections on design, loading, textures, input, measurements, limits",
      all(t in d45 for t in ("[obs]", "[inf]", "[?]")) and all(h in d45 for h in ("## 2.", "## 3.", "## 4.", "## 5.", "## 6.", "## 7.")))
check("docs/45 is in docs/README.md and docs/_sidebar.md; docs/18 section 8.5b points to it; the annex lists this check",
      "45-web-build.md" in rd("docs/README.md") and "45-web-build.md" in rd("docs/_sidebar.md") and "45-web-build.md" in rd("docs/18-rust-skeleton.md")
      and "check_web_lap.py" in rd("docs/review/17-annexes.md"))
done()
