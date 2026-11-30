---
label: wayfinder:map
title: German Teacher — Vocabulary Drill Spec
status: open
---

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
  how it persists is ticket 03).
- Language pair is hardcoded German/English only — not configurable, for this map.
- Answer judging is settled as a direct spec decision (not a ticket): exact match,
  case-insensitive, umlaut-insensitive (ß≈ss, ü≈ue optional input), and a `VocabularyEntry` may
  have multiple acceptable translations per direction.
- App shell is settled as a direct spec decision: level picker screen (A1–C2) → Drill screen
  (endless loop, stop control). No settings/stats/history screens in this map's scope.
- Consult `docs/stacks/gui.md` and `docs/conventions.md` when resolving any ticket touching
  implementation shape.

## Decisions so far

(none yet)

## Not yet specified

- How the ticket resolutions get compiled into one final handoff spec document — revisit once
  tickets 01–05 close.
- Edge cases: a CEFR level with too few eligible words, an empty vocabulary set.
- Accessibility / keyboard-only interaction for the GUI.

## Out of scope

- Other exercise types (grammar, listening, etc.) beyond the endless vocabulary-translation
  drill — ruled out when the destination was named; a separate effort if ever pursued.
- Configurable language pairs (anything beyond German/English) — ruled out when the destination
  was named.
