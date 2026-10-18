# Reading Split/Second from the inside

*A short summary of a long review. Written by Claude, an AI assistant, under the direction of a human; the full account is [the review](review/00-foreword.md).*

## What this is

Split/Second (2010) is a racing game in which the track itself is a weapon: pull a trigger and a tower falls on the car behind. The game
was loved, and its online servers are gone (outside knowledge, not something the analysis measured). The project started from a wish to play it again
with a recent controller, any resolution and a level editor, and grew into something slower and more interesting: a documented reading of the
shipped Windows executable, without the source code and **without starting the game for the analysis itself**.

That last point matters. Everything below comes from reading files on disk: the 14 MB `SplitSecond.exe`, the 42 archives next to it, and tables
exported from a disassembler. Nothing was dumped, patched or unprotected. Since 2026-10-18 the unmodified original may also be observed from outside
(window captures, synthetic key presses, file listings; chapter-level facts tagged as observed), never with a debugger or an injection. A statement about what the game *does* is therefore a reading of what the code
*says*, and each one in the review carries a tag: measured by a check, inferred, or unknown.

## How an AI-assisted analysis stays honest

The human set the goals and the guardrails. Claude read the code, wrote the checks and wrote the text. One rule did most of the work: **a check is
written and run before the sentence that relies on it**. When a check fails, the hypothesis changes, never the check.

This caught real errors, and the review keeps the list ([mistakes](mistakes.md)). The first guess was that the cars are driven by Havok's vehicle
kit; a reachability test said otherwise. Early notes said 931 shaders; the archives hold 1,271. A pad was assumed to be read through XInput; the
import table showed DirectInput. The method also has a blind spot: the checks and the text have one author, so an assumption shared by both would
survive. The review says so on its first page. No outside reader has verified it.

## What was found

**The frame loop runs the display at 30 frames per second and the simulation at a fixed 1/60 s.** The loop sleeps until 1/30 s has elapsed, then runs
two substeps of 1/60 s each, then draws once. Rendering happens once per frame, never per substep, and nothing interpolates between steps. The number of
substeps is capped by a tuning variable (10) and one frame is never allowed to last more than 0.2 s. The physics step sits inside each substep, between
vehicle pre-steps and post-steps. The AI, by contrast, runs once per frame, so cars receive new commands every 1/30 s while being simulated at 60 Hz.
([Chapter 3](review/03-main-loop.md), `check_main_loop.py`.)

**Rewind is a recording, and the rewind markers are authored.** Eleven subsystems (vehicles, player input, powerplays, timelines, Nemesis, audio and others) are built by a
single function and record into a ring of 360 frames, six seconds at 60 Hz. The "rewind marker" that makes a takedown replay is not created when a car is
hit: it is an entry in the powerplay timeline, placed by the level designers. At run time the entry pushes a record into a 16-slot queue and the
takedown camera mode turns it into a frame count, clamped to 360. ([Chapter 7](review/07-powerplays-and-rewind.md), `check_rewind_structure.py`,
`check_takedown_cameras.py`.)

**The cars are not driven by Havok's vehicle kit.** The kit is in the file: 14 classes, 88 functions, 21,131 bytes. Nothing ever constructs it, and no
packfile names one of its classes. The studio wrote its own driving model: wheel rays, an "arcade model" that writes velocities back to the rigid body,
and a per-vehicle gravity compensation (the shipped file sets gravity to 16.0). Havok keeps the rigid bodies, the contacts and the world. The tuning
lives in 71 text files, one per car, bound by name to 227 settings. ([Chapter 6](review/06-driving-and-collisions.md), `check_chapter6.py`,
`check_havok_usage.py`.)

**The camera director has a grammar.** A takedown is cut like a small film. 108 scenarios hold 1,310 shots, of which 333 are active; a shot is a camera
style plus cut, slow-motion and rewind criteria, and the median shot lasts 1.8 s before the cut. Underneath, a camera is a stack of behaviours (noise,
rails on splines, depth of field, time warp) configured from 2,791 data sections. ([Cameras](review/cameras.md), `check_camera_dataset.py`.)

**More than a third of the code is somebody else's.** Havok is 17.0 % of the code section, Scaleform (the Flash runtime behind the menus and HUD) 13.1 %,
the network library with its bundled zlib 6.0 % and the C runtime 1.2 %: 37.3 % together. No library is linked and wholly unused, but Havok carries
11.9 % of its bytes that nothing references. The rest, studio code, is nearly free of dead functions (0.4 %). Percentages of "used" are ranges, not
single numbers, because the method has two bounds and the review reports both. ([Chapter 14](review/14-middleware.md),
`check_middleware_usage.py`.)

**The network side was built to be switched off.** The game contains the whole online stack (Quazal NetZ and Rendez-Vous, three server environments),
and the shipped build points at the "live" one. The class that talks to the matchmaking service is constructed only if a flag is set, and nothing in
the code ever writes that flag. Whether LAN play works in the PC build is not known. ([Chapter 11](review/11-network.md), `check_network.py`.)

## Four numbers

| Number | Meaning | Backed by |
|---|---|---|
| **1/30 and 1/60 s** | display step and fixed simulation step, two substeps per frame | `check_main_loop.py` |
| **21,131 bytes** | Havok vehicle kit linked into the executable and never built | `check_chapter6.py`, `check_havok_usage.py` |
| **37.3 %** | share of the code section that is third-party middleware | `check_middleware_usage.py` |
| **1,310 shots in 108 scenarios** | the camera director's script for takedowns | `check_camera_dataset.py` |

## What is still unknown

The screen presentation call was not located, so whether vertical synchronisation is awaited is open. The audio banks of this installation are partly
missing. The wire format of the network protocol was not decoded. What the protection does at run time cannot be seen from a file on disk. And the Rust
port that motivated all this is still being written, crate by crate, and reproduces the original before adding anything modern.

## Where to go next

Chapter 3 is the thread that ties the others together; chapters 5 to 7 cover the simulation, 14 the middleware picture, and chapter 17 holds the
glossary, the address index and the log of mistakes. The checks run with `specs/run.sh`.
