# A trainer for this branch: gta6master as a mod

[oakboat/gta6master](https://github.com/oakboat/gta6master) (MIT; tested at `c274e4d`) is a single-player trainer:
cash (set, or add through the game's own reward transaction), weapons by name, 329 vehicle models, teleport to the
waypoint and to saved places, time of day, slow motion, weather, invincibility, wanted level, character progress.
Its menu is a Dear ImGui window of its own over the game (Insert opens and closes it).

As published it is injected by its own loader into a running VIctory. Here it is loaded by xmem instead:
`VICTORY_MODS=1` (this branch) loads every DLL of `%LOCALAPPDATA%\victory\mods` before the game starts, as
VIctory-NVIDIA does. [`gta6master-as-mod.patch`](gta6master-as-mod.patch) (against `src/app.cpp` at `c274e4d`)
makes the module work that way and under Wine's Wayland driver:

- **Start as a mod.** Without the loader's IPC objects the module finds this process's VIctory window itself, waits
  for it, and runs until the window closes.
- **Keys.** Under Wine's Wayland driver the menu window (a popup owned by the game window) gets no keyboard input:
  the mouse works, typing into a field did nothing. While the menu is shown, keys are read with `GetAsyncKeyState`
  (as the module already reads Insert) and handed to Dear ImGui on the menu's thread: navigation keys, Latin letters,
  digits, space and a few signs. The game still receives the keys too (typing W moves the character).
  The patch also holds an earlier attempt (passing the game window's key messages on), which is left uninstalled.

## Build and install

Only the module (`gta6master.dll`) is needed, not the loader. Build it as its CMakeLists does (Dear ImGui 1.92.6,
MinHook 1.3.4, Lua 5.4.8, checked by SHA-256 there; C++20, `/utf-8`) after `git apply gta6master-as-mod.patch`.
We build it on Linux with clang-cl, lld-link and the Windows SDK that `cargo xwin` downloads; MinHook then needs a
plain `__movsb` (clang-cl leaves the intrinsic as an external symbol), and `sdk/include/winrt` must be on the include
path for `wrl/client.h`.

Copy `gta6master.dll` into `%LOCALAPPDATA%\victory\mods` of the game's prefix and run with `VICTORY_MODS=1`. Its log:
`%LOCALAPPDATA%\gta6master\logs`. Use one trainer at a time: they hook the same natives.

**DXVK's d3d10core and d3d11.** With a mod that draws through Wine's own d2d1 or D3D10 (0x000NULL/vicehook's
overlay did), Wine's builtin d3d10core asks dxgi for `DXGID3D10CreateDevice`, which DXVK's dxgi does not have, and
the process aborts at start. Load DXVK's `d3d10core` and `d3d11` (`WINEDLLOVERRIDES` with `d3d10core,d3d11=n`, the
same DXVK build as the dxgi in use).

## Seen on an RX 9070 XT (01.12.2026)

The module found the game (build 1794606036), bound 6818 natives and hooked the script update. Cash was set from the
menu; the keyboard works with the patch. Not every feature was tried.
