---
label: wayfinder:map
title: German Teacher — Vocabulary Drill Spec
status: closed
---

**Destination reached.** The compiled, implementation-ready spec has been handed off as
[German Teacher — Vocabulary Drill: implementation handoff spec](https://github.com/jackcat13/my-apps/issues/22).

## Destination

A written spec for the german-teacher app's endless vocabulary-translation exercise, covering
the minimal `gui` app shell needed to run it, ready to hand off to an implementation session.

## Notes

- New app: `apps/german-teacher`, kind `gui`, standalone Cargo project. Bootstrap happens at
  implementation handoff via `just new app german-teacher "<purpose>"` per
  `docs/workflows/new-app.md` — **not** inside this map (this map produces a spec, not code).
- GUI stack (dictated by `docs/stack.md` / `docs/stacks/gui.md`, matching `apps/life-dashboard`):
  `eframe`/`egui`, `tokio` + `poll-promise` for background async, `etcetera` for config/data dirs.
  If Mastery (see ticket 03) ends up needing persistence, life-dashboard's precedent is SQLite via
  `sqlx` — not decided, just the available precedent.
- Domain vocabulary for this effort: `VocabularyEntry` (German word, one or more acceptable
  English translations, CEFR `Level`, optionally part-of-speech), `Level` (A1–C2, scopes the
  eligible `VocabularyEntry` set), `Drill` (the endless session loop), `Prompt` (one
  `VocabularyEntry` shown in a `Direction`), `Direction` (German→English or English→German,
  chosen randomly per `Prompt`), `Answer` (user's response), `Outcome` (correct/incorrect
  judging), `Mastery` (tentative — per-`VocabularyEntry` learning-progress tracking; whether and
  how it persists is ticket 03), `Gender` (der/die/das for nouns, drives ticket 04's article
  validation).
- Language pair is hardcoded German/English only — not configurable, for this map.
- Answer judging: exact match against any acceptable translation, case-insensitive; full
  umlaut-insensitivity and the noun-article validation rule are specced by ticket 04 (superseding
  the earlier partial `ß≈ss, ü≈ue`-only mention here).
- App shell is settled as a direct spec decision: level picker screen (A1–C2) → Drill screen
  (endless loop, stop control). No settings/stats/history screens in this map's scope.
- Consult `docs/stacks/gui.md` and `docs/conventions.md` when resolving any ticket touching
  implementation shape.

## Decisions so far

- [Survey German/English vocabulary data sources with CEFR tagging](tickets/01-vocab-data-source-research.md):
  combine kaikki.org/wiktextract or OdeNet (translations) with goethe-institute-wordlist (A1–B1)
  and DAFlex/CEFRLex (B2–C2) for CEFR tags; `dict.cc` and live dictionary APIs ruled out
  (non-redistributable).
- [Survey lightweight spaced-repetition approaches for a single-user local app](tickets/02-spaced-repetition-research.md):
  recency/accuracy-weighted random selection (`times_wrong` + `last_seen_tick`) over full SM-2 or
  calendar-based Leitner — no wall-clock/due-date logic needed for an endless local-only Drill loop.
- [Decide Mastery persistence and algorithm](tickets/03-mastery-persistence-decision.md): session-only,
  no persistence this map; one combined `times_wrong`/`last_seen_tick` pair per `VocabularyEntry`
  (not per `Direction`), in memory, feeding ticket 02's weighted draw instead of plain random.
- [Spec Drill/Answer/Prompt mechanics](tickets/04-drill-answer-mechanics-spec.md): weighted
  Prompt selection (exclude last-shown, weight by `1 + times_wrong`); full umlaut-insensitive
  matching; nouns with a known `gender` require the correct article in `EnToDe` answers; Outcome
  always shows the full accepted-answer list; explicit "Next" action and a persistent "Stop"
  button; concrete `VocabularyEntry`/`Prompt`/`Answer`/`Outcome`/`Gender` types.
- [Prototype level-picker + Drill screen UI/behavior](tickets/05-level-picker-drill-ui-prototype.md):
  Grid & Card shape — level picker as a 2×3 grid of level tiles; Drill screen's Prompt/Answer in
  a centered card that tints green/red on Outcome, with a separate "Next ▸" button appearing
  only once answered, and an always-visible "Stop" button pinned top-left, independent of it.
- [Decide behavior for too-few or zero eligible words in a level](tickets/06-eligible-words-edge-cases.md):
  zero-word levels are disabled ("No words yet") at the picker, never reach the Drill screen;
  exclude-last-shown is waived only for exactly one eligible word; no other special-casing for
  small levels.
- [Decide accessibility / keyboard-only interaction for the GUI](tickets/07-accessibility-keyboard-interaction.md):
  keyboard-operability only (screen-reader support out of scope), resting on `egui`'s default
  Tab-order + Enter/Space-activates-focused-widget; dual-purpose Enter on the Drill screen's
  answer input (submit, then advance); no other dedicated shortcuts.

## Not yet specified

(empty — no open tickets remain.)

## Out of scope

- Other exercise types (grammar, listening, etc.) beyond the endless vocabulary-translation
  drill — ruled out when the destination was named; a separate effort if ever pursued.
- Configurable language pairs (anything beyond German/English) — ruled out when the destination
  was named.
