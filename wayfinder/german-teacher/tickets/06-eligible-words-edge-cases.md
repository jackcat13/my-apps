---
id: "06"
title: Decide behavior for too-few or zero eligible words in a level
type: grilling
status: closed
assignee: jackcat13
blocked_by: []
---

## Question

The Drill loop (ticket 04) draws a weighted-random `Prompt` from the eligible `VocabularyEntry`
set for the chosen `Level`, excluding the single most-recently-shown entry. What should happen
when that level's eligible set is too small to sustain the loop smoothly — specifically: a level
with exactly one word (the exclude-last-shown rule would otherwise stall it), a level with very
few words (the drill feels repetitive fast), and a level with zero words (no data loaded for it
at all)? Decide whether the level picker should prevent picking an empty level, how the
exclude-last-shown rule behaves at exactly one word, and whether any user-facing message is
needed.

## Resolution

**Zero eligible words.** Gated entirely at the level picker, never inside the Drill screen: a
`Level` tile with zero eligible words is disabled (greyed out) and labeled "No words yet," so
the Drill screen can assume a non-empty eligible set on every entry. No other threshold is
invented — any level with a non-zero count is pickable, however small.

**Exactly one eligible word.** The exclude-last-shown rule from ticket 04 is waived specifically
in this case: with only one eligible word, that word may immediately repeat as the next
`Prompt` rather than stalling the loop. Exclude-last-shown stays in force whenever 2+ words are
eligible.

**Very few words (2–10 or so).** No further special-casing beyond the one-word fix above — the
existing weighted draw (`1 + times_wrong`, ticket 04) plus exclude-last-shown is accepted as-is.
Repetitiveness at small levels is a known, accepted tradeoff for this map, not something this
map's scope addresses further (e.g. no cross-level fallback, no "level too small" warning beyond
the disabled-tile labeling above).
