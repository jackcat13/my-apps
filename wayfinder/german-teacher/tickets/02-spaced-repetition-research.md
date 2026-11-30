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
