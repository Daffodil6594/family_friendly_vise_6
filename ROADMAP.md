# Roadmap

Goal: a family-friendly mod — NPCs **and the player** default to
minimum appropriate clothing (women: bra + panties; men: underwear),
with no NPCs removed or hidden — compatible with
[VISE.NET](https://github.com/gusxyz/VISE.NET) as the mod host.

## Where we are (baseline, Dec 2026)

- Filters and policies work: 13 category bits (8 women / 5 men),
  INI-driven mask, selection filtering + wardrobe substitution +
  live tailoring all functional on game 1.0.2.1.
- Default mask `0x1cff` is *not* yet family-friendly by our definition.
- Player characters (Lucia/Jason) are deliberately excluded from
  filtering (`player_record()` in `wears.rs`; test
  `protagonists_are_never_eligible`).
- Loader: winmm proxy or mods-folder DLL, "VODKA and compatible DLL
  mod loaders".

## Phase 0 — Define the family-friendly default

- [ ] Agree the target mask. Proposal: `0x15df`
      (women block all except bit 5 "underwear only";
      men block bits 10 "swim briefs" and 12 "missing bottoms").
      Rationale: bra + panties / men's underwear = acceptable minimum;
      shorts and tank tops (men) remain allowed as everyday wear.
- [ ] Decide policy question: should women's shorts (bit 2) be allowed
      as everyday wear too, or only underwear-level minimums?
- [ ] Implement: change `BASE_RULES` in `settings.rs`, update the
      default text in `text_now()`, and re-run the policy tests.
- [ ] Verify INI hot-reload round-trips the new default.

## Phase 1 — Include the player character (planned; deferred)

Status: **deferred by decision** — to be tackled later, after Phase 0
and the cutscene work. Kept here as the plan of record.

Currently blocked in three places, all of which must change:

- [ ] `wears.rs::player_record()` — stop returning true for
      `LUCIA_KEY` / `JASON_KEY` (or gate it behind a setting).
- [ ] `npc.rs::prepare()` / `scan()` — protagonist models are absent
      from `population.bin` by construction; they must either be added
      by `policy.py` (with correct kind bits) or compiled lazily like
      `early()` does.
- [ ] `npc.rs` tests — update `protagonists_are_never_eligible` and the
      population integrity test (`assert!(matches!(m[8] & 3, 1 | 2))`).
- [ ] Risks to handle: swapping the player's look must never leak into
      cutscene-fixed appearances; verify `settings::story()` interplay
      (story characters use donor substitution — the player should
      probably get wardrobe substitution only, never borrowed bodies).
- [ ] Add a dedicated `player_outfits` setting (on/off, default on) so
      users can opt out.

## Phase 2 — Cutscene handling: skip setting first, coverage second

Current state: in-engine/scripted cutscenes are largely covered by the
tailor; **pre-rendered cutscenes cannot be filtered** (baked video) and
some scripted appearances bypass filtering (README "Known limitations").
The codebase has no cutscene-related hook today (`cutscene`/`skip` have
zero references anywhere in the source).

### 2a — Auto-skip cutscenes (new, user-decided scope)

A setting toggle, **on by default**, that skips cutscenes
automatically. Can be turned off in the INI or the F5 menu. Respects
the existing fail-safe style: if the skip address can't be verified,
the mod stays passive and logs why.

- [ ] Research the skip routine's RVA + prologue bytes from a live
      capture (same method as `APPLY_OUTFIT`/`BUILD_PED`: `field-study`
      session, `Validation.txt` provenance record).
      Two candidate mechanisms:
      - **A) auto-press:** fire the game's own skip-cutscene routine the
        instant a cutscene starts (cleanest; needs the exact address).
      - **B) fast-forward:** hook the cutscene-update tick so it
        finishes in ~0.5 s (more robust to find, less instant).
      Decide which before coding.
- [ ] New module `src/cutscenes.rs` — mirrors the hook pattern of
      `selection.rs`: exported `install(base, &mut patches)` returning
      `Result`, called from `wears::install`; a `tick()`-style check
      fired from the every-frame hook to detect "a cutscene is playing"
      and fire the skip.
- [ ] New INI key `skip_cutscenes` in `settings.rs`
      (default `on`), mirroring the existing `STORY` pattern:
      `SKIP_CUTSCENES: AtomicBool`, `pub fn skip_cutscenes() -> bool`,
      parsed in `reload()`, written by `text_now()`/`save()`.
- [ ] New UI row in `ui.rs` (top-level, like "Clothing filter") with
      label "Cutscenes" and value "Auto-skip / Show", wired to
      `settings::toggle_skip_cutscenes()`.
- [ ] Log line at startup stating whether the skip hook was found and
      armed, or explicitly *"skip address not researched yet — setting
      stored but inactive"*.
- [ ] Test: INI round-trip for the new key (extend `saved_preferences`).

### 2b — Remaining coverage audit (unchanged goals, after 2a)

- [ ] Audit which story scenes still bypass filtering (capture a session
      with `field-study`, enumerate `MISSED`/`OTHER` during cutscenes).
      With auto-skip in place, most of this shrinks to "what plays
      before the skip lands" (a frame or two).
- [ ] Ensure the tailor's donor pool is populated *before* cutscene
      preload (cutscenes stream early; today `prepare()` warms the first
      five known wardrobes — verify story NPCs are among them).
- [ ] Document honestly in README: in-engine cutscenes filtered;
      pre-rendered (baked) cutscenes are not, by nature.
- [ ] Consider the scene-cover shortcut (already exists) as the
      mitigation for unfilterable content.

## Phase 3 — VISE.NET compatibility

VISE.NET is a native `.asi` + .NET 10 managed host for the VISE loader
(VISE v0.3.2+); it loads managed C# mods from `plugins/managed-mods/`
alongside native plugins. Gameplay invocation and hot reload are still
pending upstream.

- [ ] Confirm our DLL coexists with VISE as a native plugin
      (mods-folder load, not winmm proxy) — test load order, hook
      timing (`write_live` suspends threads; make sure VISE's own
      patches don't race ours).
- [ ] Decide the integration shape:
      - (a) keep the native DLL, just ensure it coexists; or
      - (b) longer-term: a thin C# `IViseMod` that talks to the native
        filter via exports, giving a managed UI/config surface.
- [ ] If (b): add a small exported API (get/set category mask, toggle,
      status) to the native DLL — `exports.rs` currently only carries
      winmm forwarding stubs; add a separate `.def`/export table.
- [ ] Test matrix: VISE alone, VISE + our DLL, VISE.NET + HelloWorld +
      our DLL; check `vise.log` and `protagonist-swap.log` for hook
      conflicts.

## Phase 4 — Polish

- [ ] Work through `CLEANUP.md` (drop `field-study` from release
      builds; resolve winmm-proxy vs mods-folder decision once VISE
      integration is settled).
- [ ] Update `README.md` filter table if categories change (Phase 1).
- [ ] Bump version, regenerate `SHA256.txt` / `Validation.txt`.

## Open questions

1. Exact acceptable-minimum definition per sex (Phase 0 mask).
2. New bit vs reusing bit 8 for male torso (Phase 1).
3. Which skip mechanism for Phase 3a — auto-press (A) or fast-forward
   (B)? Needs the RVA research session first.
4. Does the player get donor-based substitution in story scenes, or
   wardrobe-only? (Phase 2.)
5. Which VISE.NET integration shape — coexist first, managed UI later?
   (Phase 4.)

## Working agreement

- Documentation and code-change guidance are produced here; **the
  maintainer performs all code edits personally**. This file records
  what to change and why, not committed diffs.
