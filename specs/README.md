# specs/ — verifiable hypotheses before the code

Working rule: **a statement about a format, a structure or a behaviour is tagged `[obs]` only if an executable check
measures it on the real data.** The check is written first and run, and code is written (or kept) only if the hypothesis
holds. A failing check is information: it corrects the spec.

| Check | Statement measured |
|---|---|
| `check_ark_header.py` | identical header skeleton and consistent table across the 42 archives (37,113 entries); prefix = table size, except in the `.stream.ark` files |
| `check_ark_decode.py` | every entry of every archive decodes (via `ssark verify`) |
| `check_ark_hash.py` | path hash `h*31 + c`: the 19 paths of `frontendpowerplays.ark` find their entries |
| `check_collision_matrix.py` | replaying `0x7d9b20` yields the documented collision matrix (symmetric, 30 pairs, 17 types) |
| `check_rewind_structure.py` | 11 rewind subsystems, a single caller (`0x4ab900`), 4 virtual slots each |
| `check_render_chain.py` | projection (`0x4513e0`, `0x50aaf0`), `.fxc` containers (394 + 294 combinations), 16 tone-mapper shaders = formula, luminance, 75,262 bytecodes without an sRGB constant, rendering RTTI (50 checks) |
| `check_params_format.py` | grammar of the 1,302 `.params` files (492,992 rows, 0 deviations) |
| `check_irds_format.py` | 3,899 IRDS files, 42,947 records: structure and invariants (agent B) |
| `check_rdhs_format.py` | 1,274 RDHS files, 36,987 blocks, 4,650 distinct names (agent B) |
| `check_r0108_format.py` | r0108 variant A (11,385 files): `.stream` naming rule, nodes, geometry inside the boxes (agent B) |
| `check_formats_links.py` | links between files: IRDS→RDHS, textures→SXET, r0108 material keys→IRDS (agent B) |
| `check_vehicle_configs.py` | two vehicle-settings trees: game config linked by name (71 files), Havok vehicle kit data (13 linked classes, 6/7 identical member names) |
| `check_vehicle_registry.py` | registry `0x8df100`: 2,053 occurrences in the registered group, data ranges = code ranges, values within range; 9 consecutive mass slots `+0x60…+0x80` |
| `check_main_loop.py` | startup (CRT → WinMain → Init::Main → states), frame loop `0x558880` (1/30 s, 2 ticks, `TickRateMax`), fixed 1/60 timestep, substep order of `0x4b2670`, `Bootup` priming (63 assertions) |
| `check_params_exe_names.py` | only 6 of the 25 `Mods/Collisions` settings exist as strings in the exe (the other 19 are linked differently) |
| `check_git_safety.py` | local git repository: no remote, no tracked file over 5 MB, nothing tracked under `out/`, `tools/dds_out/`, the Ghidra project |
| `check_no_unsafe.py` | `#![forbid(unsafe_code)]` in every crate, no `unsafe`, and a negative test proving the rule bites |
| `check_chapters_0_15_16_17.py` | console traces of the executable and data (strings, reference sites, data names), the foreword numbers, the Rust workspace, the mistakes-family partition, and the tables and cross references of chapters 0, 15, 16, 17 |

Run everything: `specs/run.sh` (about 1 min 30 s; checks, wasm32 builds, Rust tests). Non-zero exit if anything fails.

## Writing a check
1. State the claim in one sentence in the docstring (`SPEC <domain>-<n>: ...`).
2. Use `specs/checks/common.py`: `check(claim, ok, detail)` prints PASS/FAIL with the figures, `done()` sets the exit code.
3. Measure on **all** the relevant data, not on a hand-picked sample; print the counts.
4. Add a row to the table above. If the check fails, do not weaken it to make it pass: correct the hypothesis and
   keep the history in the docstring.
