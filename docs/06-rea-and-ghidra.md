# 06 — REA and Ghidra

## Installing the skill
Initial request: "reverse engineer anything". The `morluto/rea` repository returned 404 on the `SKILL.md` path and
the direct copy into `~/.claude/skills/` was blocked by the auto-mode guardrail. The guardrail was not worked
around; the user then ran `npx rea-agents@latest setup` himself.

## Plan, then installation (on approval)
1. `npm view` + download of the archive into an isolated folder: no `preinstall/postinstall` script
   (only `prepare`, which installs husky for developing the package).
2. `setup --dry-run` without a filter: **detects Claude Code, Gemini CLI and Hermes**, so a risk of configuring
   three agents. Restricted to `--client claude_code`.
3. Real actions: `rea` MCP entry in `~/.claude.json` (backup `.rea.backup`) + skill in `~/.claude/skills/`.
4. Checks: `claude mcp list` (connected), `mcp doctor` (207 tools, catalog fingerprint identical).

## Ghidra
- Java 21 already present. Ghidra 12.1.4 downloaded from the official repository, SHA-256 compared with the release notes.
- No `--provider` option in `setup`: Ghidra is declared through the `GHIDRA_INSTALL_DIR` variable in the MCP
  server's env. The first `claude mcp add -e KEY=val rea -- …` failed (the `-e` swallowed the name `rea`) **after**
  the old entry was removed; the entry was added back right away with the name first.

## Timeouts
First opening of the exe: `binary_overview` and `xrefs` timed out at 330 s (`provider_timeout`) during the Ghidra
auto-analysis, and REA killed the process. Cause: `REA_GHIDRA_STARTUP_TIMEOUT_MS` defaults to 330,000.
Set to 3,600,000 (1 h) in the MCP server's env, then Claude Code restarted (the MCP config is only read at
startup). Reopening launched; the first analysis is expected to be long (10–30 min).
