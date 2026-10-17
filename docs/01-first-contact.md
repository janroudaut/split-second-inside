# 01 — First contact

**Starting goal**: port Split/Second (2010, Black Rock) to Rust on Windows, with recent Xbox controllers, high
resolutions, and eventually a level editor. The user's choice: rebuild the engine (rather than a simple DLL proxy,
which would have been enough for controllers + resolution).

## Inventory (WSL, `/mnt/c/Program Files (x86)/.../Split Second`)
- `SplitSecond.exe`: PE32 x86, 14 MB, built with MSVC 2005 (May 2010). 6.9 GB of data.
- Data: 9 `.ark` files in `data/` (42 in the installation, 4.30 GiB: `check_chapter2.py`), FMOD audio (`.fsb`/`.fev`), Bink videos, third-party DLLs (FMOD, Bink).
- Imports of the exe: `d3d9`, `DINPUT8`, `XINPUT1_3` (first reading: "the game already speaks XInput"; corrected, XInput is a single imported function used for vibration only, the gamepad is read through DirectInput 8: `check_input.py`, `docs/21` C6), Winsock, WinInet.
- Telling strings: Havok 5.5, Scaleform, zlib 1.2.3, Quazal (networking), FMOD.
- A `.secu` section with the entry point inside it: SecuROM protection (see 05).

## Method
`objdump -x`, `strings`, `xxd`, nothing exotic. The goal was to pick where to start: the `.ark` container is
unavoidable whatever the scenario (port, level editor, extraction).
