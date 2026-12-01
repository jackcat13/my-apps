---
id: "01"
title: Prototype dark-theme visual direction
type: prototype
status: open
assignee:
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
