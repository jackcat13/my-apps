---
id: "03"
title: Decide Mastery persistence and algorithm
type: grilling
status: closed
assignee: jackcat13
blocked_by: ["02"]
---

## Question

Given ticket 02's survey of spaced-repetition approaches, decide: does `Mastery` (per-
`VocabularyEntry` learning progress) persist across app restarts, or is it session-only for this
map? If it persists, which approach from ticket 02 is used, what does it need to store, and
where (flat file vs. SQLite via `sqlx`, matching life-dashboard's precedent)? If session-only,
confirm the Drill loop's word-selection rule for this map (e.g. plain random among eligible
`Level` words, or lightly weighted away from recently-correct words) and note that persistence
is explicitly deferred to a future map.

## Resolution

Session-only: Mastery does **not** persist across app restarts for this map; persistence (flat
file vs. SQLite via `sqlx`) is deferred to a future map. One combined Mastery counter-pair per
`VocabularyEntry` (not split per `Direction`) — `times_wrong` + `last_seen_tick`, held in an
in-memory map scoped to the current session, reset on every restart. The Drill loop uses ticket
02's recency/accuracy-weighted random draw over the eligible `Level` words (not plain uniform
random), backed by that in-memory state. Ticket 04 specs the exact selection formula and
references this decision rather than re-deciding it.
