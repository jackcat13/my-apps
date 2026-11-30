---
id: "02"
title: Survey lightweight spaced-repetition approaches for a single-user local app
type: research
status: open
assignee:
blocked_by: []
---

## Question

Survey simple, well-understood approaches for tracking how well a single local user has learned
each `VocabularyEntry` and biasing which words resurface in the endless Drill loop — e.g.
Leitner-box systems, SM-2-style spaced repetition, or simpler recency/accuracy-weighted random
selection. Favor approaches that are easy to implement and reason about over maximal learning
efficiency. For each candidate, report: what state it needs to persist per word, how it decides
the next word to show, and how much implementation complexity it adds versus plain random
selection. Report a shortlist with tradeoffs and a recommendation to feed ticket 03.

## Findings

### Candidate 1 — Leitner box system

Sebastian Leitner's original method (*So lernt man lernen*, 1972): cards sit in numbered boxes;
a correct answer promotes a card to the next box, a wrong answer demotes it back to box 1. Review
frequency is tied to the box number. ([Leitner system – Wikipedia](https://en.wikipedia.org/wiki/Leitner_system))

- **Per-word state (weighted variant):** `box: u8`.
- **Per-word state (calendar variant):** `box: u8` + `last_reviewed: DateTime`.
- **Next-word rule (weighted variant):** weighted-random draw over all words, weight inversely
  proportional to box number (box 1 words drawn far more often than box 5 words) — no date logic
  at all.
- **Next-word rule (calendar variant):** pick among words whose box's review interval has elapsed
  since `last_reviewed`.
- **Complexity vs random:** Low for the weighted variant (one `u8` field, a small per-box weight
  table, increment/reset on answer, then a weighted draw instead of a uniform one — roughly
  +20–30 lines). Medium for the calendar variant (adds elapsed-time/due-date handling).

### Candidate 2 — SM-2 (SuperMemo 2)

Piotr Woźniak's algorithm from SuperMemo 1.0–3.0 (1987), ancestor of Anki's original scheduler.
Each item has an easiness factor `EF` (default 2.5, floor 1.3) updated from a 0–5 grade via
`EF' := EF + (0.1 − (5−q)(0.08 + (5−q)×0.02))`; intervals are `I(1)=1`, `I(2)=6`,
`I(n) = I(n-1) × EF`; a grade below 3 resets the repetition count.
([SM-2 description, archived from supermemo.com via gwern.net](https://www.gwern.net/docs/www/www.supermemo.com/89c4aa4e8e1fada3b52b9f6ceccda5a327f56037.html))
Anki's variant keeps the ease/interval core but uses a 4-button grade, fixed ease-adjustment steps,
and interval multipliers, and now also offers the more complex FSRS scheduler.
([Anki FAQ: What spaced repetition algorithm does Anki use?](https://docs.ankiweb.net/faqs/what-spaced-repetition-algorithm))

- **Per-word state:** `easiness_factor: f32` (≥1.3), `interval_days: u32`, `repetition_count: u32`,
  `due_date` (or `last_reviewed` + computed due).
- **Next-word rule:** pick from the subset of words currently "due" (`due_date <= now`); recompute
  `EF`/interval/repetition count on every grade. Needs a 0–5 (or richer-than-binary) grading scale
  to be meaningful.
- **Complexity vs random:** High. Floating-point per-word state, wall-clock/date-diff handling, a
  due-queue concept, and clamping logic — and the due-date model assumes scheduled daily sessions,
  which fits awkwardly with an endless, always-available drill loop (nothing is ever naturally "not
  due" in a single continuous session).

### Candidate 3 — Recency/accuracy-weighted random selection

Not a named historical algorithm, but a common lightweight pattern: keep a simple correctness and
recency signal per word and bias random selection toward words answered wrong more often and/or
not seen recently, instead of a hard box/interval model.

- **Per-word state:** `times_seen: u32`, `times_wrong: u32`, `last_seen_tick: u32` (a monotonic
  drill-round counter, not wall-clock time, to avoid timezone/clock-skew edge cases).
- **Next-word rule:** compute a weight per word, e.g.
  `weight = 1 + times_wrong * k` combined with a recency factor derived from
  `ticks_since_last_seen`, then do a standard weighted-random draw (e.g. `rand`'s
  `WeightedIndex`) over the whole vocabulary set each round.
- **Complexity vs random:** Very low — a couple of extra integer fields plus swapping a uniform
  `choose()` for a weighted draw. No date/time dependency at all.

### Comparison

| Candidate | Per-word state | Next-word rule | Complexity vs random |
|---|---|---|---|
| Leitner (weighted) | `box: u8` | weighted-random by box, weight ∝ 1/box | Low |
| Leitner (calendar) | `box: u8`, `last_reviewed` | pick among boxes "due" by elapsed time | Medium |
| SM-2 | `ef: f32`, `interval: u32`, `reps: u32`, `due_date` | pick from due queue; recompute EF/interval on grade | High |
| Recency/accuracy-weighted random | `times_seen`, `times_wrong`, `last_seen_tick` | weighted-random over whole set each draw | Very low |

### Shortlist & tradeoffs (single local user, no server, simplicity favored)

- **Weighted recency/accuracy random** — trivial state, no date/time dependency (tick-based,
  sidesteps clock-skew/timezone issues), easy to reason about and test, fits an endless loop
  perfectly since nothing is ever "not due." Cons: no formal spacing guarantee, and the weighting
  constants are tuned ad hoc rather than derived from a principled model.
- **Leitner (weighted-by-box variant)** — nearly as simple, and the box number gives a more
  intuitive mental model ("this word is in box 3") for the user than a raw weight. Cons: coarse
  granularity (few discrete boxes) versus continuous weighting, for only a small conceptual gain
  over the pure weighted-random approach.
- **SM-2** — most learning-efficient and well-studied, and matches expectations for users familiar
  with Anki. Cons: materially more state and logic, a due-date/calendar model that clashes with an
  always-on endless drill loop, and floating-point easiness-factor handling that needs careful
  clamping — significant overkill for a single casual local user.

### Recommendation

Use **recency/accuracy-weighted random selection** (Candidate 3), optionally presented to the user
with Leitner-style box language for intuition (a lightweight Leitner-weighted hybrid is a drop-in
upgrade path later if desired). It needs only a couple of extra integer fields per
`VocabularyEntry` (`times_wrong`, `last_seen_tick`, incremented every drill round), no wall-clock
dependency, and a single weighted-random draw per iteration — a small, easily testable delta over
plain `rand::choose()`. Full SM-2 is not worth its complexity here: its due-date/calendar model is
built for scheduled daily review sessions, not a continuous single-session loop, and its efficiency
gains matter far less for one hobbyist user than for a serious long-term retention tool like Anki.
This feeds ticket 03 as the chosen approach to implement.
