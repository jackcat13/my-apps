---
id: "01"
title: Survey German/English vocabulary data sources with CEFR tagging
type: research
status: open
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

## Findings

For a bundled-into-source-control, personal (non-commercial, non-distributed) Rust GUI app, the real options split
into three families: **free multilingual lexical databases** (good translations, no CEFR), **official CEFR word
lists** (have levels, bad licences), and **frequency corpora** (neither translations nor CEFR, useful only as a
level-approximation signal). No single free, redistributable, CEFR-tagged German↔English dataset exists — every
realistic path combines at least two sources.

### Dictionary / translation sources

- **FreeDict `deu-eng`** — modest headword count (tens of thousands), community-maintained, TEI-XML/dictd format.
  Licensing is murky: FreeDict's general stance is free use/modify/redistribution "given licensing terms are met,"
  but the Debian packaging for `deu-eng` doesn't clearly state the data licence (vs. the GPL'd tooling), and it
  traces back to Frank Richter's "ding" database lineage. Multiple senses appear as separate `<def>` entries. Needs
  per-dictionary licence verification before bundling. (freedict.org/about, sources.debian.org/copyright/license/freedict)
- **dict.cc** — large (1M+ entries), high quality, but explicitly **non-redistributable**: third-party tooling
  authors state "the license of dict.cc prohibits distribution of the dict.cc database." Not usable for bundling.
  (github.com/johnnynomad/dictcc-macos-dictionary, docs.rs/crate/dictcc)
- **Wiktionary via kaikki.org/wiktextract** — very large coverage (incl. rare/inflected forms), JSONL format,
  structured senses with multiple glosses per entry (ideal for "multiple acceptable translations"). Underlying
  Wiktionary content is CC BY-SA (attribution + share-alike required on redistribution). No CEFR tags at all.
  (github.com/tatuylonen/wiktextract)
- **Open German WordNet (OdeNet)** — moderate coverage, built from OpenThesaurus + Open Multilingual Wordnet/
  Princeton WordNet, **CC BY-SA 4.0** (data) / MIT (code), synsets link to English PWN synsets giving structured
  multi-sense translations. No CEFR; first version auto-compiled with ~90% estimated synset accuracy — needs
  quality spot-checking. (aclanthology.org/2021.gwc-1.22)

### CEFR-level sources

- **Goethe-Institut official Wortlisten (A1–B1, PDF per exam level)** — authoritative, real CEFR tagging, but each
  PDF carries an explicit copyright notice ("© Goethe-Institut," "urheberrechtlich geschützt") — free to download
  and read, not licensed for redistribution/bundling. Usable only as a personal reference to hand-patch tags, not
  to ship verbatim.
- **`ilkermeliksitki/goethe-institute-wordlist` (GitHub)** — community TSV transcription of the Goethe lists, A1–B1
  only (no B2–C2), possibly incomplete, unclear licence (verify the repo's own LICENSE file before use). Closest
  ready-made CEFR-tagged CSV/TSV.
- **CEFRLex / DAFlex** — academic, frequency-graded across all six CEFR levels for German-as-FL, TSV-like format
  with POS tags. No explicit DAFlex licence found; sibling CEFRLex resources use CC BY-NC-SA/CC BY-NC — i.e.
  non-commercial only, which is fine for a personal app but blocks any future sharing. (cental.uclouvain.be/cefrlex/daflex)
- **GerVLPro** — peer-reviewed productive-vocabulary CEFR list (4,015 entries, A1–C2), but C1/C2 are very thin
  (249/15 words) and it's a research artefact, not a ready CSV — would need to request/extract supplementary data.

### Frequency as a level proxy

SUBTLEX-DE (Brysbaert et al. 2011) gives frequency ranks but is licensed **CC BY-NC-ND 3.0** (no redistribution of
derivatives); useful only to locally rank/bucket words into rough levels when cross-referenced against a seed CEFR
list, not to bundle as-is.

### Other sources considered

- **Anki shared decks** — licence varies per deck (usually unspecified/all-rights-reserved on AnkiWeb), not a safe
  bundling source.
- **Dictionary APIs** (PONS, Langenscheidt, DeepL glossary) — fine to query live, but their terms generally forbid
  bulk-downloading/caching their data into a redistributable bundle, and most require API keys/rate limits — poor
  fit for an offline bundled dataset even in a personal app.

### Tradeoffs

| Option | Coverage | Format | Licence (bundling?) | Multi-translation repr. | CEFR |
|---|---|---|---|---|---|
| kaikki.org/wiktextract | Very large | JSONL | CC BY-SA 4.0 (attribution needed) | Structured senses/glosses | None — derive none |
| OdeNet | Medium | XML/TTL | CC BY-SA 4.0 | Synset -> multiple lemmas | None |
| FreeDict deu-eng | Small-medium | TEI-XML | Unclear/unverified | Multiple `<def>` per entry | None |
| Goethe Wortlisten (official PDF) | Small (per level) | PDF | All rights reserved, no redistribution | N/A (word only) | Native, authoritative |
| goethe-institute-wordlist (GitHub) | Small (A1-B1 only) | TSV | Unclear, verify | One row per word | Native (partial) |
| DAFlex/CEFRLex | Medium | TSV-like | CC BY-NC(-SA) (personal OK) | One row per lemma+POS | Native, full A1-C2 |
| SUBTLEX-DE | Large (freq only) | TXT/XLSX | CC BY-NC-ND | N/A | None (frequency proxy) |
| dict.cc | Very large | TXT | Non-redistributable | Pipe/semicolon list | None |

### Recommendation

For a personal, never-distributed app, use a **combination**: pull translations/senses from **kaikki.org
wiktextract** (or OdeNet) for broad German->English coverage with multiple senses per word, and seed CEFR tags from
the **goethe-institute-wordlist GitHub TSVs (A1-B1)** plus **DAFlex/CEFRLex** for B2-C2, hand-patching gaps against
the official Goethe PDFs for reference only (never bundling their text verbatim). Since the app is personal and not
redistributed, CC BY-SA/CC BY-NC terms are legally low-risk to use locally, but keep a note of attribution/licence
per source file in the repo (e.g. a `THIRD_PARTY_LICENSES.md`) in case the project is ever shared later. Avoid
dict.cc (non-redistributable) and live dictionary APIs (poor offline/bundling fit) for the core dataset; APIs could
be a nice-to-have fallback for words missing from the curated bundle.
