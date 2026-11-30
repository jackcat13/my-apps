---
id: "04"
title: Spec Drill/Answer/Prompt mechanics
type: grilling
status: open
assignee:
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
