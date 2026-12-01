---
id: "04"
title: Spec Drill/Answer/Prompt mechanics
type: grilling
status: closed
assignee: jackcat13
blocked_by: ["01"]
---

## Question

Given ticket 01's chosen vocabulary data source and shape, spec the endless Drill loop in
detail: how a `Prompt` is picked (level filter + random `Direction` per prompt — see ticket 03
for any Mastery weighting, which this ticket should reference but not re-decide), how an
`Answer` is judged against a `VocabularyEntry`'s acceptable translations (exact match,
case-insensitive, umlaut-insensitive per the map's Notes), how an `Outcome` is surfaced to the
user, and how the loop continues indefinitely until the user stops it. Cover the shape of
`VocabularyEntry`/`Level`/`Direction`/`Answer`/`Outcome` as concrete data structures (fields and
types) precise enough to hand to an implementation session.

## Resolution

**Tick / recency.** `Drill` holds a monotonic `tick: usize` counter, incremented once per
`Prompt` shown (not wall-clock). `VocabularyEntry` carries a synthetic `id: usize` assigned at
vocabulary-load time; Mastery (`times_wrong`/`last_seen_tick`, per ticket 03) is keyed by that id
and lives for the app process's lifetime — created once at startup, **not** reset by stopping a
`Drill` and returning to the level picker (only an app restart clears it).

**Prompt selection.** Among the eligible `Level` words, exclude the single most-recently-shown
entry outright, then draw uniformly at random weighted by `1 + times_wrong` over the rest.
`Direction` is chosen uniformly at random per `Prompt` (German/English hardcoded pair, per the
map's Notes).

**Answer judging.** Case-insensitive and umlaut-insensitive on all four pairs — `ä≈ae`, `ö≈oe`,
`ü≈ue`, `ß≈ss` — in addition to the map's settled exact-match-against-any-acceptable-translation
rule (this supersedes the map Notes' partial `ß≈ss, ü≈ue`-only mention). **New:** for a noun
`VocabularyEntry` with a known `gender`, an `EnToDe` answer must include the correct article
(`der`/`die`/`das` + noun, e.g. "das Haus") to be marked correct — `gender` comes from ticket
01's chosen source (kaikki.org/wiktextract tags German noun gender via its `tags`/
`head_templates` fields). A noun with `gender: None` (source gap) skips article validation,
falling back to matching the noun alone. `DeToEn` is never subject to article validation — the
`Prompt` already shows the article, and the user answers in English.

`VocabularyEntry.german` always holds the fixed German headword regardless of which `Direction`
is drawn; `Direction` only decides which side (`german` vs. one of `translations`) is the prompt
and which is the judged answer for a given `Prompt`.

**Outcome.** Always shows correct/incorrect plus the full accepted-answer list for that
`Direction` (including the article, where it applies), whether or not the user was right.

**Loop / stop.** Waits for an explicit "Next" action (Enter/button) after showing the `Outcome`
before drawing the next `Prompt`. A persistent, always-visible "Stop" button on the Drill screen
returns to the level picker.

**Types:**

```rust
enum Direction { DeToEn, EnToDe }
enum Gender { Der, Die, Das }

struct VocabularyEntry {
    id: usize,
    german: String,                  // always the German headword, any Direction
    translations: Vec<String>,       // acceptable English translations
    level: Level,
    part_of_speech: Option<String>,  // free-form, unused this map
    gender: Option<Gender>,          // nouns only, when tagged by the source
}

struct Prompt { entry_id: usize, direction: Direction }
struct Answer(String);               // raw user input, trimmed before normalization
struct Outcome { correct: bool, accepted: Vec<String> }
```
