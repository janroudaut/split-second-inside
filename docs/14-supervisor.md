# 14 — The supervisor: working without a human nudge

Request: "add a supervisor agent so that work continues alone, without regular prompting, and so that errors are recovered
from without waiting for feedback".

## Design
Two pieces, deliberately simple:
1. **`SUPERVISOR.md`** (project root): the source of truth. It holds the mission, the guardrails, the protocol for one pass, error
   handling, the stop condition, the **backlog** (T1…T10 at the time, T1…T22 now) with status/attempts/notes, and the supervisor's journal.
2. **A scheduled wake-up** (a session cron, every ~30 min) whose prompt says only: "read
   `SUPERVISOR.md` and run its protocol". All the logic lives in the file, not in the cron: the behaviour
   changes by editing the file, without touching the schedule.
A script, `tools/supervisor/health.sh`, gives the state summary in one command (analysis files, Ghidra project,
memory, backlog), so that decisions need no expensive calls.

## Why not a "real" separate agent
An isolated sub-agent would lose the context (formats, addresses, past mistakes) and would need a new briefing on every
pass. Here the state persists in readable files (backlog, `docs/`, memory), so any pass can
pick up where the last one stopped, even after a restart of Claude Code.

```mermaid
flowchart TD
  C(["Scheduled wake-up ~30 min"]) --> H["health.sh: state"]
  H --> T{"Task doing?"}
  T -- yes --> W
  T -- no --> TD["first todo"] --> W
  W["Short slice<br/>q.py / TSV first, REA next"] --> R{Result?}
  R -- useful --> D["docs/ + memory"] --> U["backlog + journal"] --> S([End of pass])
  R -- error --> E["mistakes.md"] --> A{"≤ 2 attempts<br/>≤ 3 approaches?"}
  A -- yes --> W
  A -- no --> B["blocked + QUESTIONS.md<br/>next task"] --> U
```

## Error recovery (without waiting)
Log everything systematically → change method (max 2 attempts per approach, 3 approaches) → status `blocked` +
question in `docs/QUESTIONS.md` → **move on to the next task**. Tool fallbacks are documented (Python/TSV, the saved
Ghidra project without re-analysis, objdump).

## Limits to know about
- The wake-up is **session-only**: it exists only as long as this Claude session runs, and it expires after 7 days.
  If Claude Code is closed, a new session must be started (it re-reads `SUPERVISOR.md`) and the wake-up recreated.
- It fires only when the session is **idle** (not during a request in progress).
- Guardrails are written into the file (SecuROM, no publishing, no modification of the game or of the Claude
  config, shared machine). The supervisor cannot loosen them on its own: it writes a question and carries on.

## Safety net: local git repository
A git repository was requested as a "safety net". It is **strictly local** (no remote, no push,
see `SUPERVISOR.md`, guardrail 3).
- **Tracked** (112 files, 8.7 MB in the first commit): `docs/`, `specs/`, `tools/`, the crates `ssark/`, `hkx/`, `ss/`,
  `SUPERVISOR.md`, `FORMATS.md` and the text exports of `analysis/`.
- **Ignored** (`.gitignore`): `out/` (6.6 GB of data extracted from the game), `tools/dds_out/` (textures), the Rust `target/`
  directories (nearly 3 GB), the Ghidra project (regenerable in ≈ 8 min), the Python caches and `.claude/`.
- **`tools/supervisor/snapshot.sh "<message>"`**: `git add -A`, **refuses** to commit a file larger than 5 MB (a sign
  that game data was about to be committed: it unstages and exits with an error), otherwise makes a local commit with the attribution
  lines. To be run at the end of a pass.
- **`specs/checks/check_git_safety.py`** locks these guarantees in: repository not empty, no remote, no tracked file larger
  than 5 MB, nothing tracked under `out/`, `tools/dds_out/` or the Ghidra project.
- An empty repository created by `cargo new` inside `ssark/` blocked tracking of that folder. It was **moved** (not deleted)
  to `analysis/ssark-nested-git.bak/`; it contained no commits.
- Limit: this repository protects against a slip inside the project, **not** against losing the disk (there is no copy
  off the machine, on purpose). The game data and Claude's memory (`~/.claude/projects/…/memory`) are not in it.
