---
id: "01"
title: Prototype dark-theme visual direction
type: prototype
status: closed
assignee: jackcat13
blocked_by: []
---

## Question

What should the single dark `Theme` actually look like? Build a cheap, concrete HTML prototype
(not egui — faster iteration) presenting a handful of contrasting options for:

- A palette: concrete color values for every `ColorRole` (`background`, `surface`,
  `text-primary`, `text-muted`, `accent`, `success`, `danger`).
- A spacing scale: concrete values for `SpacingStep` (`xs`/`sm`/`md`/`lg`/`xl`).
- A type scale: concrete sizes for `TypeStep` (`body`/`heading`/`title`), plus 2–3 candidate
  bundled font families to compare against egui's default built-in font.
- Radii: concrete values for `Radius` (`sm`/`lg`).

Let the user react and pick, the same way `german-teacher`'s screen-composition prototype
worked. Resolve by recording the chosen concrete `Theme` (every role/step/value plus the font
family) and linking the HTML prototype as an asset.

## Resolution

Built a throwaway HTML prototype (asset: [`theme-prototype.html`](https://github.com/jackcat13/my-apps/blob/prototype/design-system-dark-theme/wayfinder/design-system/prototype/theme-prototype.html)
on the throwaway `prototype/design-system-dark-theme` branch — not merged to main, open directly
in a browser, no build step), rendering a mock `life-dashboard` screen (topbar,
sidebar, stat cards, transaction table, buttons, status colors) so each direction could be judged
in context rather than as a bare swatch sheet. Three structurally-different dark+orange
directions were offered, switchable live via `?variant=` and a floating bottom bar: **D — Signal
Dark** (animejs-leaning: near-black, thin hairlines, monospace meta labels, sparse orange
signal), **E — Blob Bold** (awwwards-leaning: very generous rounding, chunky rounded display
font, bold icon chips), **F — Circuit Hybrid** (bold display headline + monospace meta labels,
moderate rounding, glowing orange underline).

The user picked **Variant D — Signal Dark**, then refined it over several rounds (fixed the
variant switcher itself, removed a decorative circuit-line SVG as unnecessary, tried and then
rejected a corner-bracket border treatment on cards/topbar/buttons — ended up preferring plain,
borderless surfaces). The settled concrete `Theme`:

- **ColorRole**:
  - `background`: `#0c0c0d`
  - `surface`: `#151516`
  - (an additional internal `surface-2` step is used for subtle elevation/dividers: `#1e1e1f`)
  - `text-primary`: `#f2ede4`
  - `text-muted`: `#87867f`
  - `accent`: `#ff6a1a`
  - `success`: `#49b37e`
  - `danger`: `#e5484d`
- **SpacingStep**:
  - `xs`: `4px`
  - `sm`: `10px`
  - `md`: `18px`
  - `lg`: `32px`
  - `xl`: `52px`
- **TypeStep**:
  - `body`: `13.5px`
  - `heading`: `15px`
  - `title`: `30px`
  - Font family: body/UI text in **Inter** (`-apple-system, sans-serif` fallback); headings/meta
    labels in **JetBrains Mono** (`monospace` fallback) — compared directly against egui's
    built-in font in the mockup and preferred for its "technical, precise" read that matches the
    sparse-signal accent use of orange.
- **Radius**:
  - `sm`: `3px`
  - `lg`: `6px`
- No borders: surfaces are distinguished by background-color steps (`background` →
  `surface` → `surface-2`) and spacing alone, not by border strokes. A corner-bracket border
  treatment was explicitly tried and rejected.

The prototype stays throwaway (not registered in any Cargo project, not part of a workspace);
this Resolution is the validated decision to carry into `crates/design-system`'s real `Theme`
value and egui adapter (ticket 3).
