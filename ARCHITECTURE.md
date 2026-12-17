# Architecture Guide

How the NPC Clothing Filter works: file structure, data flow, and how the
pieces fit together. Read alongside `README.md` (user-facing) and
`CLEANUP.md` (technical debt).

## Overview

A single Rust DLL (`protagonist-swap.dll`) hooks into the game
(`game_scarlett_master.exe`, version 1.0.2.1) and filters NPC outfits
against a bitmask of "modesty" categories before the game applies them.
No game files are modified on disk; hooks are patched into memory at
runtime.

Three enforcement layers, in order of preference:

1. **Selection filtering** — remove disallowed outfits from the game's
   own candidate lists *before* the game randomizes among them.
   (`selection.rs`)
2. **Wardrobe substitution** — when the game still applies a blocked
   outfit, replace it with a different one from the same NPC's wardrobe,
   keeping similar style. (`npc.rs`)
3. **Live tailoring** — last resort for scripted/story characters:
   compose a brand-new outfit by swapping individual garments from donor
   NPCs, using the game's own outfit composer. (`tailor.rs`)

## Repository layout

```
npc-clothing-filter-main/
├── README.md               User documentation
├── BUILD.txt               Build instructions
├── LICENSE.txt, Validation.txt, SHA256.txt
├── ARCHITECTURE.md         This file
├── CLEANUP.md              Technical-debt backlog
├── ROADMAP.md              Feature plan (family-friendly default, VISE.NET)
├── CREDITS.md              Upstream project credits (see also Credits.txt)
├── *.png                   Screenshots
└── Developer/
    ├── NPC-Audit/          Offline Python toolchain + recorded fixtures
    │   ├── policy.py       THE brain: classifies outfits, writes data tables
    │   ├── population.py   Game model/population data extraction
    │   ├── wardrobes.py    Wardrobe catalogue loading
    │   ├── lookup.py, archive_index.py, check130.py   Support tooling
    │   └── *.bin           Recorded game sessions (regression fixtures)
    └── protagonist-swap-mod-main/source/   The actual DLL (Rust)
        ├── Cargo.toml      crate "protagonist-swap", cdylib
        ├── winmm.def       Proxy-mode export table (legacy)
        └── src/
            ├── lib.rs      Bootstrap / orchestration
            ├── wears.rs    Hook targets & dispatch
            ├── npc.rs      Core filter engine
            ├── selection.rs Candidate-list filtering (layer 1)
            ├── tailor.rs   Live re-composition (layer 3)
            ├── settings.rs INI persistence
            ├── ui.rs       F5 menu + Pause scene cover
            ├── hook.rs     Low-level code patching
            ├── mem.rs      Safe memory read/write
            ├── iat.rs      Input-table interception (hide menu keys)
            ├── exports.rs  Proxy-mode exports (legacy)
            ├── wardrobe_table.rs  Game hash-table reader
            └── *.bin       Generated data tables (from policy.py)
```

## Runtime flow

### Startup (lib.rs)

1. `DllMain` — if loaded as `winmm.dll` (proxy mode), immediately bind
   real winmm functions. Spawn the worker thread.
2. `worker` — polls memory every 250 ms (up to 5 min) looking for the
   game's mapped image by checking its PE header
   (machine / timestamp / image size). `find_game()` + `is_game_header()`.
3. Loads settings (`settings::reload` → `protagonist-swap.ini` next to
   the DLL).
4. Waits for the game's code at the hook sites to be byte-for-byte as
   expected (`wears::code_ready`), then installs hooks
   (`wears::install`).
5. Installs IAT hooks (`iat::install`) so the menu's keys are hidden
   from the game while the menu is open.
6. Spawns the menu thread (`ui::run`).
7. Enters a forever-loop re-reading the INI every second (hot reload).

### Hooks (wears.rs)

`wears.rs` knows four places in the game's code (addresses are relative
to the game image base):

| Hook | Triggers | Calls into |
|---|---|---|
| `APPLY_OUTFIT` | game tries to put an outfit on a ped | `npc::redress` |
| `BUILD_PED` | a ped is constructed | `npc::replace` |
| `CREATE_PLAYER` | new session | `npc::reset` |
| every-frame call site | each frame | `npc::prepare` + `npc::live_tick` |

It also calls directly into game functions it needs (`DEFAULT_LOOK`,
`LOAD_LOOK`, `DRESS`, the composer set), always on the game's own
threads.

### The filter engine (npc.rs)

Central data structure is `CACHE`, a global holding:

- `models: HashMap<u32, Wardrobe>` — one compiled wardrobe per NPC model
- `donors: [Vec<Look>; 2]` — up to 24 fully-covered fallback outfits per
  sex (female index 0, male index 1)
- `by_record` — maps a live ped's record pointer back to its model id

A `Wardrobe` holds:

- `slots: HashMap<outfit_id, restriction_mask>` — which of the 13 bits
  each outfit triggers
- `choices: Vec<Look>` — up to 64 pre-screened replacement outfits
  (those triggering no blocked bits)
- `blocked: [u64; 13]` — bitmask per category, marking which `choices`
  entries conflict with that category (fast rejection)
- `matching` — "similar-looking" alternatives grouped for style
  preservation

`Cache::choose(num, data, spawn, mask)` — the core decision. Walks the
blocked-bit union against the active mask; picks randomly among
survivors, weighted toward visually similar items. For story characters,
falls back to a per-outfit donor pool; for ambient NPCs, substitutes
directly from donor list.

`restrictions()` binary-searches `rules.bin` (a sorted array of
`(set_hash, 16-bit category mask)` pairs generated offline) and ANDs with
a sex mask: women use bits 0–7, men use bits 8–12. Unknown/out-of-table
sets fall back to `0x1080 & sex`.

### Selection layer (selection.rs)

Hooks two spots inside the game's own outfit-selection routine:

- `LIST` — after the game has built an array of candidate outfit
  indices, compact the array in-place, dropping disallowed entries.
- `BITS` — after the game computes a 256-bit candidate bitmask,
  clear the disallowed bits.

Both bail out gracefully if frames/registers don't match expectations
(defensive — different call paths may arrive).

### Tailor (tailor.rs)

For scripted characters whose outfits aren't freely substitutable (e.g.
Shirley), `tailor.rs` runs on a background tick:

1. `observe` — on every dress attempt, records the actor's ped, original
   outfit, and which bits are blocked.
2. `tick` — for each pending actor, tries to compose a modified outfit:
   - `read_pieces` reads the original and donor outfit's garment list
     via the game's composer state machinery
   - `clothing()` computes a minimal swap: remove offending garments,
     borrow replacements from a donor outfit (same library only, matched
     by `parts.bin` slot codes)
   - `compose()` drives the game's own composer (`alloc`, `clear`,
     `add`, `recompute`, `make`) to build the new look — never mutating
     game-owned tables
   - if successful, caches the result keyed by `(model, wardrobe,
     outfit, blocked_bits)` so it's reused; applies with `dress_now`
3. Failures retry up to 3 times, then mark the combination as failed so
   it isn't retried this session (original outfit retained).

### Data tables (generated by NPC-Audit/policy.py)

Six files in `src/`, all binary little-endian, regeneratable offline:

| File | Contents |
|---|---|
| `rules.bin` | `(u32 set_hash, u16 category_mask)` sorted pairs — which categories an outfit violates |
| `style.bin` | `(u32 set_hash, u8 style_flags)` — used for style-matching |
| `shared.bin` | `(u32 set_hash, u32 top_anchor, u32 bottom_anchor)` — shared garment anchors |
| `parts.bin` | `(u32 item, u32 library, u8 slot_code)` — garment piece classification (tops=1-3, bottoms=4-6/11, dresses=7, bras=8, underwear=9, jackets=10) |
| `coverage.bin` | `(u32 set_hash, u8 flags)` — test fixture: positive controls for each menu category |
| `population.bin` | `(u64 model_key, u8 kind)` — every NPC model, sex flag (1=F, 2=M), ambient bit (4), donor-eligibility bit (16) |

Category bits (see `ui.rs::LABELS`):

```
bits 0-7  (women): tank, crop, shorts, bikini, skirt/dress,
                   underwear-only, missing garment, unverified
bits 8-12 (men):   tank, shorts, swim briefs, underwear-only,
                   missing bottoms
```

### Settings (settings.rs)

INI file next to the DLL (`protagonist-swap.ini`), auto-created with the
default `blocked_categories = 1cff` on first run. Hot-reloaded every
second. Bitmask semantics:

- `npc_clothing = off` → mask forced to 0 (everything allowed)
- `npc_clothing = on` + `blocked_categories = <4-hex>` → active mask

`ALL_RULES = 0x1fff` (all categories), `BASE_RULES = 0x1cff` (factory
default: women allow skirts/dresses and underwear-only; men allow tank
tops and shorts).

### Menu (ui.rs)

Overlay window (F5 or configurable), driven by keyboard or Xbox pad.
Items map 1:1 to the 13 category bits, plus an on/off master toggle.
Manual "scene cover" (Pause or Ctrl+End) puts a black fullscreen window
over the game without pausing it.

### Input hiding (iat.rs)

Hooks `GetAsyncKeyState`, `XInputGetState`, `GetRawInputData` in the
game's import table so that while the F5 menu is open, the menu's keys
(arrows / Enter / menu key) never reach the game.

## Threading model

- **Worker thread** (lib.rs) — startup polling, hook install, settings
  reload loop.
- **Game threads** — run the hooks; they touch `CACHE` (RwLock) and the
  tailor session (Mutex), both heavily guarded with `try_*` /
  epoch checks so a hook never blocks the game.
- **Menu thread** (ui.rs) — owns the overlay window; communicates via
  atomics (`OPEN`, `ROW`, `EXPANDED`) and calls `settings::toggle_*`.

Concurrency discipline worth noting: `EPOCH` (incremented on session
reset) is checked after every cross-lock hop, invalidating stale
wardrobe work; `IN_TICK` guards reentrancy of the every-frame hook.

## Fail-safe design

- Wrong game version → mod stays off (PE header + code-bytes checks).
- Unreadable memory → `mem.rs` returns `Option` instead of crashing.
- No eligible outfit → keep original (counted in `MISSED`/`EMPTY`
  counters, surfaced in the periodic log summary).
- Settings unreadable → defaults; log truncates itself past 4 MB.

## Documentation added by this fork

- `ARCHITECTURE.md` — this guide.
- `CLEANUP.md` — technical-debt backlog (diagnostic feature, proxy
  loading, legacy remnants, duplication, magic constants).
- `ROADMAP.md` — plan for the family-friendly default, player-character
  coverage, cutscene audit, and VISE.NET compatibility.
- `CREDITS.md` — upstream credits (npc-clothing-filter, Mandy-love,
  vicki-mod, Darner), integrating the original `Credits.txt`.
