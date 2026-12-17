# Credits

## Licensing

Released under **GPL-3.0-or-later** (see `LICENSE.txt`).
The complete source is in `source/`; build it with
`cargo build --release` in that folder.

## Upstream projects

This mod is built on the shoulders of the following open-source
projects. Their code and design choices carried forward here are
credited accordingly; each inherits the project's GPL-3.0-or-later
licensing as noted above.

### [npc-clothing-filter](https://github.com/schr5500/npc-clothing-filter) — by schr5500

The direct upstream of this fork. Supplies the overall hooking approach,
the three-layer filtering design (candidate-list filtering, wardrobe
substitution, live tailoring), the category-bitmask settings model, the
NPC-Audit offline pipeline, and the Rust codebase this repo modifies and
extends (e.g. stricter default policy and family-friendly presets
explored in this fork).

### [Mandy-love](https://github.com/Cosatal/Mandy-love) — by Cosatal

Referenced for outfit/wardrobe handling ideas; portions of the dress
approach and related tooling trace back to this project's approach.

### [vicki-mod](https://github.com/Sweet-Victory/vicki-mod) — by Sweet-Victory

"The Vicky Mod": everything in this mod outside the hook mechanism is
its own code, originally carried over from this project.

### [Darner](https://github.com/tyr0nsur/Darner) — by tyr0nsur (TrustNo1) and Darner's contributors

The hook mechanism (`callhook` in `src/hook.rs`) is ported from Darner's
loader code (GPL-3.0-or-later). Darner writes the game's code before any
game thread runs; this mod's adaptation handles a DLL arriving while the
game is already running (`write_live`).

### Specific code lineage

- Memory-read helpers (`mem.rs`) pattern after The Vicky Mod's
  (`Sweet-Victory/vicki-mod`) `playermodel.rs` approach (reads that fail
  instead of faulting).
- Hardcoded game addresses and prologue bytes in `wears.rs` were
  researched against the original game build; see `Validation.txt` for
  provenance.
- Generated binary tables under `src/*.bin` come from the offline
  NPC-Audit toolchain (`Developer/NPC-Audit/policy.py`), part of the
  upstream npc-clothing-filter project.

### Change history snapshot

Original upstream work by the authors credited above; the fork
maintained in this repository was last modified 14 December 2026,
adding NPC clothing selection, garment substitution, category controls
and a manual scene cover, while retaining the original loader filename
(`protagonist-swap.dll`).
