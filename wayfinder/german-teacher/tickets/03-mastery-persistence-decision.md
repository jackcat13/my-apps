---
id: "03"
title: Decide Mastery persistence and algorithm
type: grilling
status: open
assignee:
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
