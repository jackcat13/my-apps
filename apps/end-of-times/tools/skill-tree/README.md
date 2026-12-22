# End of Times — skill-tree editor (`tools/skill-tree/`)

A graph editor for designing the skill tree the player buys with Dark essence between runs.

```bash
python3 apps/end-of-times/tools/skill-tree/serve.py
```

It opens <http://localhost:8737> and saves every change to
`apps/end-of-times/assets/skill_tree.json`, in the checkout it was started from. Commit that file
to keep the design. Nothing to install: Python's standard library and a browser.
`--file` edits another tree, `--port` moves it, `--no-open` leaves the browser alone.

## Using it

| To | Do |
|---|---|
| Add a skill | Double-click empty space, or `N` |
| Add a skill that requires another | Drag a square on the card's edge to empty space |
| Link two skills | Drag a square from the prerequisite onto the skill that needs it |
| Edit a skill or link | Click it, then use the panel on the right |
| Select several | Shift+click, or Shift+drag a box |
| Move, nudge | Drag, or arrow keys |
| Duplicate, delete, undo, redo | `Cmd/Ctrl+D`, `Delete`, `Cmd/Ctrl+Z`, `Cmd/Ctrl+Shift+Z` |
| Move around, zoom, see everything | Scroll or drag empty space, `Cmd/Ctrl`+scroll or pinch, `F` |

Click empty space for the whole tree: its branches, its total cost, and what is left to finish.
**Try it** spends a budget of Dark essence on the tree the way a player would, to check its pacing.

## File format (version 1)

```json
{
  "version": 1,
  "currency": "dark_essence",
  "notes": "",
  "branches": [{ "id": "economy", "name": "Economy", "colour": "#ffaa3b" }],
  "skills": [
    {
      "id": "fast_hands",
      "name": "Fast hands",
      "branch": "economy",
      "x": 120,
      "y": -24,
      "description": "Text the player reads.",
      "max_rank": 2,
      "costs": [10, 25],
      "effects": [{ "stat": "Villager gather speed", "op": "percent", "per_rank": 10 }],
      "requires_mode": "all",
      "requires": [{ "skill": "sharp_axes", "rank": 1 }],
      "notes": "For whoever implements it."
    }
  ]
}
```

- `id`: snake_case and unique. It follows the name until it is set by hand. Once saves record
  bought skills, treat it as fixed.
- `branch`: a branch's `id`, or `null`.
- `x`, `y`: the card's centre, y down, on a 24-unit grid. A card is 168 by 72.
- `costs`: one entry per rank, the price of that rank alone.
- `effects[].op`: `percent` and `add` change `stat` by `per_rank` for each rank owned (the editor
  adds ranks up, it doesn't compound them). `unlock` makes `stat` available, with `per_rank` `null`.
- `requires`: the ranks needed before the first rank can be bought: `all` of them or `any` one.
  Empty means available from the start. Links never form a loop.

## Files

`model.js` holds the rules and has no DOM; `editor.js` is the page; `serve.py` serves both and
writes the file. The editor refuses to save over a version of the file it hasn't seen.

```bash
node --test apps/end-of-times/tools/skill-tree/model.test.mjs
```
