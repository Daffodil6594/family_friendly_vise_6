# Cleanup Candidates

Things worth investigating for removal, simplification, or tidying later.
None of these are blocking — they are a backlog, roughly in order of payoff.

## 1. The `field-study` diagnostic feature

- `src/study.rs` and `src/mandy.rs` are compiled only under the optional
  `field-study` cargo feature (see `Cargo.toml`).
- Supporting bits live inside shared files: the `observations` module in
  `wears.rs`, `MANDY_OPTIONS` / `MANDY` in `settings.rs`, and many
  `#[cfg(feature = "field-study")]` blocks sprinkled through `wears.rs`,
  `npc.rs`, `tailor.rs` hot paths.
- Options: extract to a separate branch, delete entirely, or keep but
  consolidate so the `#[cfg]` noise stops invading production code.

## 2. winmm proxy loading mode

- The "load as winmm.dll" path: `bind_real()`, `AS_PROXY`, `SELF_PATH`
  plumbing in `lib.rs`, plus `winmm.def`, `exports.rs` (the export table),
  `tools/gen-exports.ps1` and `tools/winmm-exports.json`.
- This is legacy from the original protagonist-swap loader scheme. If the
  mod is only ever loaded from a runner's mods folder, this whole path is
  dead weight (exports.rs exists solely for proxy mode).
- Note: verify the runner documentation before deleting; the "Easy ZIP"
  install flow may rely on it.

## 3. Legacy swap-era remnants

- Naming: crate is still `protagonist-swap`, log file is
  `protagonist-swap.log`, menu window class `ProtagonistSwapMenu`.
- Dead INI keys from swap days (`jason = `, `lucia = `,
  `swap_places =`) survive only in the menu roundtrip test, which writes
  them just to assert they are stripped. Fine, but the test files should
  eventually migrate to only the keys that remain.
- Renaming user-facing artifacts (log filename, DLL name) breaks
  installations of prior releases — decide whether compatibility matters.

## 4. Duplication between `read_pieces` and `Composer`

- `npc.rs::read_pieces` and `wears.rs::composer()` both fetch
  `alloc` / `release` / `clear` / `entry_of` / `lock` / `unlock` from the
  same hardcoded addresses and share the composer lock at `0x0789_5ab8`.
- Merge into one shared accessor (probably on `Composer`) so the address
  list exists in exactly one place.

## 5. Unexplained magic constants

- `0x078a9640` — wardrobe table root, read in `npc.rs::prepare()` and
  `early()` without a comment (contrast with `wears.rs`, which names every
  RVA).
- `record + 0x3d8` in `dress_now` (outfit token location).
- `record + 0x60` (model key location) — used in several files; deserves a
  named constant like `RECORD_WARDROBE`.
- Special-cased warm-start key `0x1004a37eaecc10a3` in `prepare()`.
- Hardcoded Lucia/Jason hashes (`LUCIA_KEY`, `JASON_KEY`) in `wears.rs` —
  brittle across game patches; consider moving to the generated tables.

## 6. Menu/UI inconsistencies

- `ui.rs` special-cases help text for `Item::Rule(2)` and `Item::Rule(9)`
  ("Includes swim shorts.") — only shorts rules get an extra blurb.
- Filter categories are documented in three places: `ui.rs::LABELS`,
  `README.md`'s filter table, and implicitly `policy.py`. Risk of drift;
  pick one canonical source.

## 7. Test suite scope

- `npc.rs` tests are extensive; several depend on recorded fixtures
  (`coverage.bin`, `population.bin`, replay bins) which is good, but parts
  are marked `#[ignore]` requiring the local game image (`selector_sites`,
  `menu_roundtrip`). Worth separating "portable regression tests" from
  "requires local install" so CI results are clean.

## 8. Stray files

- `.portwatch` at the repository root — purpose unclear; candidate for
  deletion (verify nothing reads it first).
- `Developer/NPC-Audit/*.bin` recordings are large git artifacts; consider
  an external location or slimming to regression fixtures only
  (`BUILD.txt` implies only numeric fixtures are needed to build).
