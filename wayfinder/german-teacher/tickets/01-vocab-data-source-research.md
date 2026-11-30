---
id: "01"
title: Survey German/English vocabulary data sources with CEFR tagging
type: research
status: closed
assignee:
blocked_by: []
---

## Question

Where should the german-teacher app's German→English vocabulary come from: a bundled dataset,
an external dictionary/API, or a hand-curated file? Survey realistic options for a dataset (or
combination of sources) that provides, per word: a German term, one or more acceptable English
translations, and a CEFR level (A1–C2) tag — or close enough that level-tagging could be derived
or hand-patched. Note licensing for any option (must be compatible with a personal app; flag
anything that would need attribution or isn't freely redistributable). Report the shortlist with
tradeoffs (coverage, data quality, format, licence, how multiple-translations-per-word are
represented) and a recommendation.

## Research

Findings captured on throwaway branch `research/vocab-data-source` (pushed, not merged, no PR).
No single free, redistributable, CEFR-tagged German↔English dataset exists. Recommendation:
combine sources — German→English translations with multiple senses from **kaikki.org/wiktextract**
(Wiktionary extract, CC BY-SA 4.0, JSONL) or OdeNet, seeded with CEFR levels from the
**goethe-institute-wordlist** GitHub TSVs (A1–B1) plus **DAFlex/CEFRLex** (B2–C2, CC BY-NC);
official Goethe-Institut PDF word lists for reference only, never bundling their text verbatim.
`dict.cc` and live dictionary APIs were ruled out as core sources (non-redistributable licence
terms). See the branch for the full writeup.
