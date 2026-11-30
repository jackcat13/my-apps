---
id: "02"
title: Survey lightweight spaced-repetition approaches for a single-user local app
type: research
status: closed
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

## Research

Findings captured on throwaway branch `research/spaced-repetition` (pushed, not merged, no PR).
Recommendation: a lightweight recency/accuracy-weighted random selection (per-word `times_wrong`
and `last_seen_tick` counters feeding a weighted draw), over full SM-2 or calendar-based Leitner —
no wall-clock/due-date logic needed for an endless local-only Drill loop, with Leitner "box"
language kept as a possible future user-facing upgrade path. See the branch for the full writeup.
