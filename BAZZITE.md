# xmem on Bazzite with an RX 9070 XT — the `bazzite` branch

This branch is [lobomfz/VIctory-xmem](https://github.com/lobomfz/VIctory-xmem) (`main` at `97c995c`, merged in on
3 December, plus two later upstream changes picked on 4 December; before that `6dbc3e7` and `37bb30f`) with the changes below. Several rows below were upstream PRs we carried and that
upstream has since merged (#31, #38, #43, #44, #45, #47, #67, #87/#100, #28, and since 3 December #193, #194, #195); upstream's own versions are used for them now. The changes are used and measured on one PC. **No game files, game data, logs, saves or binaries are included.** Bring your own
dump. License: GPL-3.0-or-later, as upstream; every change keeps its author and names where it came from.

| | |
|---|---|
| PC | Ryzen 7 9700X, 32 GB, Radeon RX 9070 XT 16 GB (Resizable BAR), two 1920×1080 screens (165 Hz, 75 Hz) |
| OS | Bazzite (Fedora atomic), kernel 7.3 |
| Driver | Mesa 26.3.1 + this branch's `patches/mesa.patch`, only for the game's process (`VK_DRIVER_FILES`) |
| Runtime | GE-Proton 11-11 with a wineserver that keeps mapped views in a tree (as upstream's `patches/wine.patch`) |
| Profile | Series X, ray tracing off |

## What this branch adds

Everything new is off by default unless the switch column says "on".

| Change | Switch | Where it comes from |
|---|---|---|
| **Near-shore sand and terrain drawn again**: the terrain tessellation's indirect mesh records are `(n, 0, 0)` (the console's `DISPATCH_MESH_X` layout); both indirect clamps multiplied them out to zero groups, so the ground next to the water was not drawn at all (black and glossy at night, teal by day, with a jagged edge). A record with a nonzero first count now runs as `(n, 1, 1)` | on; `VICTORY_MESH_ONE_DIM=0` for the old way | zeex64, [ReVIctory](https://github.com/ReTerryDavis/ReVIctory) `f165475` (also in VKtory), via upstream PR [#45](https://github.com/lobomfz/VIctory-xmem/pull/45) by PedroRBC; authorship kept |
| **AMD frame generation presented by a thread of ours**: AMD's frame generation context alone (no AMD swap chain), the made frame shown at the midpoint between real frames, the interface laid over both frames (not interpolated). Through AMD's own swap chain under Proton the made frame left 0–1 ms after the real one, so it was never seen. Slots live until the card and the presenting thread are done with them, and only one thread calls into AMD's context at a time | `VICTORY_FRAMEGEN=1` + `VICTORY_FRAMEGEN_DIRECT=1` | Design after [claude-enjoyer-6205](https://github.com/claude-enjoyer-6205/claude-enjoyer-6205-victory)'s `direct` mode (`docs/frame-generation.md`); code written for xmem (`crates/victory-gpu/src/framegen/direct.rs`, `host/fgdirect.rs`) |
| Frame generation through AMD's swap chain, fed by the host's FSR serving the title's own upscale | `VICTORY_FRAMEGEN=1` | Port of MrSkelee/VIctory-MrSkele-AMD's `ffx.rs` through our earlier fork; FSR provider 4.1.2, else the newest 3.1 |
| Pacing switches for that swap chain (none helped under Proton) | `VICTORY_FRAMEGEN_VSYNC`, `_ASYNC`, `_PACING` | Ours |
| The panel says `FG:ON n` (frames shown a second) instead of a fixed `FG:OFF` | — | Ours |
| (Until 2 December) the interface laid out on the 4K stage and scaled: without it Series X's interface is huge at a 1080p output. Since the merge of upstream `6dbc3e7` upstream's own interface plane does this (`VICTORY_UI_PLANE`, on at 1080p) and this route is gone | was `VICTORY_LEGACY_UI=1` | v.victory and [zocram4cc/victory-linux-perf](https://github.com/zocram4cc/victory-linux-perf) (4 commits) |
| The title's two deliberate stores to address 0 (hang handler of a cross-queue wait, heartbeat watchdog) made no-ops: under Wine a slow frame or a stall in the menus ended the game there | on; `VICTORY_TITLE_WATCHDOG=1` keeps them | zocram4cc `932517f`, `2cc75b4` |
| What a GPU copy wrote into a texture is kept from an upload of title memory asked for by a list recorded before it but submitted after it, per level: no more garbage ("confetti") on baked decorations (faces, necks, shirts, prints) | on; `VICTORY_KEEP_GPU_WRITTEN=0` for the old way | upstream PR [#47](https://github.com/lobomfz/VIctory-xmem/pull/47), Unverifiedd; authorship kept |
| Small textures written only through unordered access (the terrain's virtual-texture page table among them) get their host copy when a view of them is written into a view heap, not on a first use that may never come | on, up to 1024 KiB; `VICTORY_UNORDERED_NOW_KB=0` for the old way | SlaktarnVI `1afad58b7` |
| Textures in use moved out of texture-pool blocks being emptied | `VICTORY_POOL_MOVE=1` | upstream PR [#31](https://github.com/lobomfz/VIctory-xmem/pull/31), Jenslee Dsouza |
| A frame that takes seconds on the card (a cutscene cutting between two places) is no longer taken for a lost device by our frame generation: the waits look at the fence every two seconds for up to a minute, and an event whose registration may still fire is not closed (frame generation had stayed off for the rest of the run) | on | ours |
| Mods: the DLLs of a folder are loaded before the title starts, as VIctory-NVIDIA does (for script hooks and trainers; see [bazzite-trainer](bazzite-trainer/README.md)) | `VICTORY_MODS=1` (`%LOCALAPPDATA%\victory\mods`) or a folder | ours |
| Pages the card was shown and the CPU never touched can be left where they are (#40 moves them up) | `VICTORY_PAGES_SEEN=0` | after PedroRBC/RDNA2-proton-cherrypick `322722a` |
| A slot whose texture is let go while still shown reads the neutral gray texture instead of a null view (black, or green in two-channel and YCoCg formats) | `VICTORY_UNMAKE_NEUTRAL=1` | idea from upstream issue [#37](https://github.com/lobomfz/VIctory-xmem/issues/37) |
| The card memory the host keeps for itself (12 GiB by default, which leaves the title about 4 GB of a 16 GB card) | `VICTORY_CARD_KEPT_MB` | ours |
| DirectStorage workers (at most 8 by default; zlib and BCPack are unpacked on the CPU) | `VICTORY_DSTORAGE_WORKERS` | ours |
| The F3 panel names the title's upscale served by the PC's FSR (`VICTORY_FFX_HOST`) with its real render size. Since 4 December also with `VICTORY_FSR_HOST=1` and no `VICTORY_FFX_SCALE`, where the title picks its own render size (1440×810 at a 1080p output) and the panel showed an estimate of 2/3 of the output (1280×720): FidelityFX reports the context's largest render size, then each dispatch's own | — | ours |
| Hardware BVH64 node test: canonical 64-bit node address and a zero-based full-range descriptor (lazy pages are not hidden from it, here only while ray tracing runs); translator version 11 | with ray tracing | upstream PR [#38](https://github.com/lobomfz/VIctory-xmem/pull/38), HeroOfOlympus (ported) |
| `memory_ready` and a UAV barrier before hardware BVH64 reads | with ray tracing | upstream PR [#43](https://github.com/lobomfz/VIctory-xmem/pull/43) `8b6e7df`, Austin; authorship kept |
| Pool: tightest free range; the page mover no longer holds the title back; page-pool pages in the driver's tally | (see the PR) | upstream PR [#44](https://github.com/lobomfz/VIctory-xmem/pull/44), k-qno1 |
| Mesa: `image_heap_*` / `bindless_image_*` in `nir_lower_memory_model` (faces) | — | upstream PR [#43](https://github.com/lobomfz/VIctory-xmem/pull/43) `5c2d1e9`, Austin |
| Pixel quad reads guarded from lanes that did not run the block (glass `b37565055f2f7d3b`); in the shader cache key only when set | `VICTORY_QUAD_GUARD=1` | upstream PR [#28](https://github.com/lobomfz/VIctory-xmem/pull/28), ramc1312 |
| **BC7 textures read as BCPack.dll reads them**: every entry of the BC7 dictionary has 32 index words; entries 1-254 were read as 31 after a skipped word, so their indices and every block predicted from them landed one pixel early (2,101,646 of the title's 2,866,176 BC7 blocks, checked against BCPack.dll). In play the picture is visibly sharper and more exact | on; `VICTORY_BC7_DICTIONARY=0` for the old reading | upstream PR [#67](https://github.com/lobomfz/VIctory-xmem/pull/67), psychonaut0 (after BrayanOfficiel, trustno1-coder, ubiquitarianism); authorship kept |
| A GPU copy into a title texture also reaches the views placed over it before | `VICTORY_PLACED_COPIED=1` | upstream PR [#67](https://github.com/lobomfz/VIctory-xmem/pull/67), psychonaut0 |
| Pipeline cache writes no longer wait on the disk during play (first-use pipelines written by a thread of their own, lists saved less often and only when changed) | on | upstream PR [#87](https://github.com/lobomfz/VIctory-xmem/pull/87), luniiya; authorship kept |
| Small placed textures next to each other no longer invalidate each other; a deferred texture flip is pinned to the upload it was made for | on | YuKongA/VIctory-xmem `be5607f` (after LloydNicholson `0a46d83`), `2f60e67` (after trustno1-coder/VIctory-NVIDIA `3d65cbe`); authorship kept |
| Flicker fixes: every shader-visible heap flips its uploaded slots; a flip is not dropped when our own unmaking cleared the slot meanwhile; an integer view is never kept shown for a float one (or the reverse), nor a render target across a switch to or from a placed texture. **Off by default**: in play (ray tracing off) the bushes in one place stopped flickering with them, but elsewhere the shadows of everything (bushes, palms, all of it) flickered; with them off they did not | `VICTORY_ANTI_FLICKER=1` | Slaktarn700/SlaktarnVI `dd0bd32` (ported) |
| The alpha of the gray stand-in shown while a texture uploads | `VICTORY_NEUTRAL_ALPHA` (default 128; 0 hides what waits, as YuKongA `8cd5555` does, but here it made the shadows of bushes flicker hard: waiting foliage left the shadow map; 255 is SlaktarnVI's gray card) | ours |
| **Range guard** for the long-session hang ([#57](https://github.com/lobomfz/VIctory-xmem/issues/57)): a thread of ours copies the title's range allocator nodes every 100 ms (`ReadProcessMemory`, read only, without the title's lock) and checks both of its doubly linked, 0xffff-ended lists: every link named back, no closed loop. Damage seen three reads in a row is logged once with the damaged nodes, their bytes in the last whole read and every node changed since, so the next hang shows whether the list links went wrong (a race) or other bytes landed there (a stray write). Allocator of this title build: node array `[+0x908f020]`, count `[+0x908f01c]` (5603 here), free-slot search start `[+0x908f02e]` (0xaf0); 20-byte nodes `u16 prev, next, prev2, next2, u32 start, size`. No cost seen in play | `VICTORY_RANGE_GUARD=1` | ours |
| Our AMD frame generation on the host is the module `hostfg` (upstream brought its own `framegen`, `VICTORY_FIDELITYFX_FRAMEGEN`, which presents through AMD's proxy swap chain): the presenter makes ours when asked, else upstream's proxy, else the window's own. `VICTORY_FFX_HOST` and `VICTORY_FRAMEGEN` load the PC FidelityFX as upstream's `VICTORY_FSR_HOST` does | as before | ours (merge of 2 December) |
| Opus packets decode on a worker of the connection, off the title's thread (about 30% of a game thread before) | on; `VICTORY_APU_ASYNC=0` for the old way | upstream PR [#155](https://github.com/lobomfz/VIctory-xmem/pull/155), Arvi23; authorship kept |
| **#47's guard on by default again**: upstream's #83 made `VICTORY_KEEP_GPU_WRITTEN` opt-in. On this PC the merged build then made the shadows of vegetation flicker (ray tracing off); with it on they did not. `VICTORY_CARD_PULL=0` and `VICTORY_CARD_POOL=0` changed nothing there | on; `VICTORY_KEEP_GPU_WRITTEN=0` for upstream's default | ours (2 December) |
| A launcher window for `./run.sh play` (GTK 4 / libadwaita, Russian and English): the last game's FPS and how it ended, Play, switches and advanced settings, logs; see [bazzite-launcher](bazzite-launcher/README.md) | — | ours |
| **Page moving only in write-combined pools** (`VICTORY_PAGES=wc`: with every pool moving, the CPU pulled 92 % of moved pages back), cold pages yield above 78 % VRAM, `VICTORY_UM_CARD_MB` | `VICTORY_PAGES=wc` | upstream PR [#165](https://github.com/lobomfz/VIctory-xmem/pull/165), eirik200 (merged with our `VICTORY_CARD_KEPT_MB`) |
| Card reads by the card's own copies only where the CPU reads card memory slowly (here it reads 2-3 GB/s, so the CPU reads) | `VICTORY_CARD_PULL=auto` (or 0/1) | upstream PR [#173](https://github.com/lobomfz/VIctory-xmem/pull/173), EdouardSence |
| Textures on the card without a write watch are not re-read every frame; in-block texture eviction by net occupancy | on | upstream PRs [#163](https://github.com/lobomfz/VIctory-xmem/pull/163), victorizando-byte; [#164](https://github.com/lobomfz/VIctory-xmem/pull/164), eirik200 |
| Pages our copies read kept off the card for a while | `VICTORY_PAGES_CPU_QUIET=75` | upstream PR [#126](https://github.com/lobomfz/VIctory-xmem/pull/126), AndreRese |
| Waits for scopes that only read flush nothing | `VICTORY_SMART_BARRIERS=1` | zocram4cc/victory-linux-perf `c55765e` (GPL-3.0) |
| **Range guard mends the hang**: it also checks the allocator's second ring (`next2` from `[+0x908f032]` back to the sentinel `[+0x908f030]`, the walk at `+0x2626977`), and with `=heal`, once the same damage held 2 s and no frame began for 3 s, closes the ring on the sentinel (and cuts a first-list loop with 0xffff), word by word only where the word still holds what was read | `VICTORY_RANGE_GUARD=heal` | ours |
| **The long-session hang fixed where it starts** ([#142](https://github.com/lobomfz/VIctory-xmem/issues/142)): the title's `+0xbc0380` (its only caller is `+0x82cd41`) checks a slot's sizes without the range allocator's lock and then frees and allocates its ranges. Two workers in it for the same slot both allocate, and the second overwrites the first's live node. The `call` now goes to a stub that holds the allocator's own lock (`[+0x76b8e70]`, recursive) across the whole function. Also, `is_free_node` (`+0xad52d0`) took `0xffff` for a free node (the crash at `+0xad533c`); its `je` at `+0xad52e2` becomes `jbe`. Both sites are compared byte for byte first and left alone if they differ | on; `VICTORY_ALLOC_LOCK=0` for the old way | after Lightje's analysis and fix in #142 (their capture found the race); code written for this branch (`crates/victory-loader/src/alloc_race.rs`) |
| Window glass: no dark stripes every other frame (the light-grid dither read the lane number of 64-lane waves); no grey drips (the dirt opacity held at a constant, 0.4 keeps the panes' brightness) | `VICTORY_GLASS_DITHER_OFF=1`, `VICTORY_GLASS_DIRT_OPACITY=0.4` (shader cache key) | upstream PRs (merged upstream since) [#193](https://github.com/lobomfz/VIctory-xmem/pull/193), [#194](https://github.com/lobomfz/VIctory-xmem/pull/194), kyle41313; authorship kept |
| A per-pixel kill continues as a helper lane (glass speckle). **Not used here**: with it the shadows of bushes, palms and everything else flickered; without it at once they did not | `VICTORY_KILL_CONTINUE=1` | upstream PR [#195](https://github.com/lobomfz/VIctory-xmem/pull/195) (merged upstream since), kyle41313; authorship kept |
| #165 follow-up: the early yield of cold pages is opt-in, pages the card has seen are skipped, and the GTT room is checked first | `VICTORY_PAGE_YIELD_PCT` | upstream PR [#165](https://github.com/lobomfz/VIctory-xmem/pull/165), eirik200 |
| Our frame generation makes a frame only once the frame before last has landed on the card (a checked wait of up to 2 s; a pair that does not land is skipped and counted in the log), so AMD's context never reads resources still being written | on with `VICTORY_FRAMEGEN_DIRECT=1` | ours, after a review by Codex |
| **Upstream `main` `97c995c` merged in** (3 December: #253 to #266, #166, #188, #211 and others). Upstream's own direct frame generation ([#253](https://github.com/lobomfz/VIctory-xmem/pull/253), `VICTORY_FIDELITYFX_FRAMEGEN_DIRECT=1`) sits beside ours: ours is `Presenter::fg_direct` and `Host::present_fg_direct` now, and its composer draws over the whole back buffer (upstream's `compose::record` takes a rectangle since `ed52726`). The swap chain is ours when ours is on, else upstream's direct or proxy one, else the window's own | — | merge, ours |
| The card's frame clock kept at 10 ms: upstream [#261](https://github.com/lobomfz/VIctory-xmem/pull/261) makes it follow the title's interval when the switch is unset (30 a second in the world), while the loader still tells the title 10 ms. With 10 ms set, pacing is as it was before the merge | `VICTORY_FRAME_INTERVAL_MS=10` (in our settings) | ours |
| Bench input from a file (`VICTORY_KEYS_FILE`: a duration in ms and virtual key codes), scripted keys also move a real pad's sticks, with or without focus | — | Adapted from edsuuu/VI-BR-PORT `cf3394b6` |
| Texture queue: the slots waiting for an upload are kept ordered by the frame they are due, and the census counts change as slots come, go and change, so a frame reads only the slots that are due instead of walking every slot under the queue's lock (upstream measured 1.9 ms a frame with about 27,000 slots waiting, 1.5 µs after). The result is the same; a randomized test checks it against the full walk | on | upstream `00e353f` (after `97c995c`), TreXito; authorship kept |
| Pipeline library loads of different names no longer wait for each other: only loads of one exact name exclude each other, and different names share only a brief bookkeeping lock, never the driver's load call (before, names shared 64 locks by a hash) | on | upstream PR [#335](https://github.com/lobomfz/VIctory-xmem/pull/335) `1d234cc`, loyodea; authorship kept |

## Measured

Same PC, MangoHud log of every present, standing on a porch unless said otherwise. "Seen" counts frames that reach the
screen at least 5 ms after the one before (a made frame shown right after a real one is seen as one).

| Setup | Shown / s | Seen / s | Back to back | p99 |
|---|---:|---:|---:|---:|
| Output 1080p, FSR 4.1.2 from 1440×810, no frame generation | 43.8 | 43.8 | 0 % | 36 ms |
| The same, frame generation through AMD's swap chain | 62.5 | 36.8 | 41 % | 39 ms |
| The same, frame generation presented by us | 68.5 | 67.1 | 2 % | 27 ms |

| Walk around the house, 140 s | Median | p99 | Frames over 100 ms |
|---|---:|---:|---:|
| xmem, Series X, 2560×1440 output | 36.6 fps | 47 ms | 0 |
| A copy-based VIctory fork, Series S, 1080p, same PC | 25.1 fps | 129 ms | 70 |

3 December, after merging upstream `97c995c`, the same walk with the settings below (1080p output, FSR at 0.67, our
frame generation; the log's medians in scenes of 1,500 draws or more): real frames 40.4 a second (38.1 on the line of
2 December), shown 65 (61); MangoHud: frames over 50 ms 0 (33), over 100 ms 0 (9), the longest 50 ms (362), the 1 %
low 29.7 fps (16.2). One walk each.

Long play sessions, with frames a second over time, memory and what was seen:
[one hour, 1 December](bazzite-sessions/2026-12-01-one-hour.md) (no crash; real frames median 36.5, shown 71.7).

## Settings we play with

```sh
./run.sh play VICTORY_OUTPUT=1920x1080 VICTORY_UPSCALER=7 VICTORY_FSR_HOST=1 VICTORY_FFX_SCALE=0.67 \
  VICTORY_FRAMEGEN=1 VICTORY_FRAMEGEN_DIRECT=1 VICTORY_FULLSCREEN=1 VICTORY_BVH_BUILDER=0 VICTORY_MODS=1 \
  VICTORY_KEEP_GPU_WRITTEN=1 VICTORY_CARD_PULL=auto VICTORY_CARD_POOL=1 VICTORY_LOD_SCALE=0.7 VICTORY_SMART_BARRIERS=1 \
  VICTORY_PAGES=wc VICTORY_PAGES_CPU_QUIET=75 VICTORY_PAGE_ADAPTIVE=1 VICTORY_NEUTRAL_ALPHA=128 VICTORY_RANGE_GUARD=heal \
  VICTORY_GLASS_DITHER_OFF=1 VICTORY_GLASS_DIRT_OPACITY=0.4 VICTORY_FRAME_INTERVAL_MS=10
```

The range allocator fix (`VICTORY_ALLOC_LOCK`) is on without a setting.

Since 1 December without `VICTORY_POOL_MOVE` and with `VICTORY_PAGES=0`: with both moves on, the shadows on bushes
and hedges jumped from frame to frame (ray tracing off); with both off they stay, frame generation on or off. Which of
the two causes it is not known yet. Ray tracing (`VICTORY_BVH_BUILDER=1`) is off for now (see below).

Since 2 December evening the main line is the former test line (above): pages move again, but only in the
write-combined pools (#165), and #173 picks the CPU for card reads here (with `VICTORY_PAGES=0`, #93's GPU copies had
cost 11 ms a frame). On the same walk: p99 49-53 ms instead of 66, a quarter of the frames over 50 ms. A two-hour game
is in [bazzite-sessions/2026-12-02-two-hours.md](bazzite-sessions/2026-12-02-two-hours.md).

The BC7 fix, the pipeline-cache writes and YuKongA's texture fixes are on by default and need no setting (1 December,
evening: a sharper picture). SlaktarnVI's flicker fixes are off by default since the same evening (with them the
shadows of everything flickered in other places). We also play with `VICTORY_RANGE_GUARD=1` (see above).

vkd3d-proton must carry upstream's `patches/vkd3d.patch` and `patches/vkd3d.dxil-spirv.patch` (`./setup.sh` builds
it so): without the second, dxil-spirv refuses the RADV BVH64 opcode, the node-test probe fails with `E_INVALIDARG`
and ray tracing runs its node test as inline code (we had carried an unpatched vkd3d by mistake).

`VICTORY_FFX_HOST` and frame generation need `VICTORY_FIDELITYFX_DIR` pointing at AMD's signed FidelityFX SDK 2.4.0
DLLs (`amd_fidelityfx_loader_dx12.dll`, `amd_fidelityfx_upscaler_dx12.dll`, `amd_fidelityfx_framegeneration_dx12.dll`,
from the SDK's `signedbin`), not included here.

## Known issues

- **Frame generation presented by us** crashed in earlier versions on the same staircase: the card read address 0
  (slots reused before the card and the presenting thread had finished with them), and two command lists failed to
  close at once (`E_INVALIDARG`: two threads in AMD's context). Both are fixed in this branch; the staircase, driving
  and shooting then ran without a crash for the sessions tried so far (minutes, not hours).
- **Near-shore sand** is drawn since the `VICTORY_MESH_ONE_DIM` change; at night it still looks darker than one might
  expect, most likely lighting with ray tracing off.
- **Textures** go black or flicker for a moment while the world streams in, most in the city and right after entering a
  shop; standing still they settle. PR #31/#44 help partly; on RX 9070 XT cards see also upstream issue
  [#69](https://github.com/lobomfz/VIctory-xmem/issues/69) (a GPU write path into textures the host copy does not see).
- **Nights** are very dark at times: with ray tracing off, xmem's stand-in for the indirect light (`VICTORY_AMBIENT`,
  0.8 of what the visible surfaces send out) has little to work from when everything on screen is dark.
- **A hang, then a stop, after an hour or more** (1 December, a car chase mission, 85 minutes in): one title thread
  walked a linked list of 20-byte nodes with 16-bit links (`+0xad522d`) that had a loop, frames stopped, and after
  20 s the title's own watchdog stopped the game (`int3` at `+0x2215c40`). Upstream issue
  [#57](https://github.com/lobomfz/VIctory-xmem/issues/57) shows the same watchdog on an RX 6800 XT after 10-24
  minutes; others have since seen it on RDNA 3 and RDNA 4, ray tracing on and off, and one report has it far more
  often in `diagnostics` builds (ours is a release build). On 2 December it came back after 2 h 11 min, in the
  second list (`+0x2626977`). Since then Lightje found the cause in [#142](https://github.com/lobomfz/VIctory-xmem/issues/142):
  a race in the title's own code, not a stray write. `VICTORY_ALLOC_LOCK` (above, on) closes it. On 3 December it ran in three
  sessions (58 min, 1 h 48 min, 3 h 17 min) with both patch sites applied and no damaged list; the longest ended with
  a lost device (`0x887A0005`), cause not known. The range guard stays on to catch anything left.
- **Ray tracing** with the hardware node test: the shadows of palm trees appeared and vanished from frame to frame.
  The #43 barrier above is the first candidate; not tried in play yet. Off for now.
- **Long evening shadows** of bushes and palms flicker or are missing (the shadow on the road is there one moment and
  gone the next), ray tracing off; with ray tracing on every shadow of the vegetation flickers. No switch here changes
  it (build, page moving, barriers, frame generation, render scale, card pool: ten runs). Upstream
  [#23](https://github.com/lobomfz/VIctory-xmem/issues/23) found bad top-level nodes in the title's distant shadow
  trace, and the author of [#204](https://github.com/lobomfz/VIctory-xmem/pull/204) (same card) traced flickering ray
  traced shadows to the order lists are translated in. Waiting for a fix.
- **Wine's wait-on-address wake race** (upstream [#266](https://github.com/lobomfz/VIctory-xmem/pull/266): a random
  crash in `RtlWakeAddressSingle`, or a freeze): GE-Proton 11-11, used here, already has Wine's fix (checked in its
  `ntdll.dll`: both wake functions unlink the waiter before clearing its address); GE-Proton 11-7 does not.
- **Series S** with xmem: the world stays black on this PC (only the interface shows).
- In the city the title's own processor work (traffic, crowds) holds frames to ~30 at times.

## Credits

[VIctory](https://github.com/Marvisak/VIctory) by Marvisak and contributors; [xmem](https://github.com/lobomfz/VIctory-xmem)
by lobomfz and its contributors; zeex64 (ReVIctory), PedroRBC, Unverifiedd, HeroOfOlympus, SlaktarnVI, psychonaut0, BrayanOfficiel, luniiya, YuKongA, LloydNicholson, trustno1-coder, oakboat (gta6master), zocram4cc, v.victory, claude-enjoyer-6205,
MrSkelee, edsuuu, Jenslee Dsouza, k-qno1, Austin, ramc1312, eirik200, EdouardSence, victorizando-byte, AndreRese, Arvi23,
Lightje, kyle41313. Code in this branch was written with Claude (Anthropic) and
reviewed with Codex (OpenAI).
