// The editor's page: draws the tree, turns the mouse and keyboard into changes to it, and keeps
// the file on disk up to date through serve.py.
import * as model from "./model.js";

const HALF_W = 84;
const HALF_H = 36;
const SVG = "http://www.w3.org/2000/svg";
const NO_BRANCH = "#655c8a";

const $ = (id) => document.getElementById(id);
const canvas = $("canvas");

let tree = model.normalise({});
let selected = new Set();
let selectedEdge = null; // { from, to }
let view = { x: 0, y: 0, zoom: 1 };
let trying = false;
let ranks = {};
let budget = 100;
let dragging = false;
let openSwatches = null; // id of the branch whose colours are showing

/** Builds an element. Text always goes in as text, never as HTML. */
function h(tag, props = {}, ...children) {
  const element = document.createElement(tag);
  for (const [key, value] of Object.entries(props)) {
    if (key === "class") element.className = value;
    else if (key === "colour") element.style.setProperty("--colour", value);
    else if (key.startsWith("aria-") || key === "list") element.setAttribute(key, value);
    else element[key] = value;
  }
  element.append(...children.flat().filter((child) => child !== null));
  return element;
}

function s(tag, attributes, ...children) {
  const element = document.createElementNS(SVG, tag);
  for (const [key, value] of Object.entries(attributes)) element.setAttribute(key, value);
  element.append(...children);
  return element;
}

let toastTimer;
function toast(text) {
  $("toast").textContent = text;
  $("toast").hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { $("toast").hidden = true; }, 3500);
}

// --- Changes and undo -------------------------------------------------------------------------

const undoStack = [];
const redoStack = [];
let lastField = null;

/** Applies a change. Consecutive edits to the same `field` undo as one. */
function change(apply, field = null) {
  const before = JSON.stringify(tree);
  const result = apply();
  if (JSON.stringify(tree) === before) return result;
  if (field === null || field !== lastField) undoStack.push(before);
  lastField = field;
  redoStack.length = 0;
  queueSave();
  drawCanvas();
  if (field === null) drawInspector();
  else refreshLive();
  return result;
}

function step(from, to) {
  if (from.length === 0) return;
  to.push(JSON.stringify(tree));
  tree = JSON.parse(from.pop());
  lastField = null;
  queueSave();
  draw();
}
const undo = () => step(undoStack, redoStack);
const redo = () => step(redoStack, undoStack);

// --- Saving -----------------------------------------------------------------------------------

let revision = null;
let dirty = false;
let saving = false;
let blocked = false; // the file changed under unsaved edits, or can't be read
let saveTimer;

function status(text, bad = false) {
  $("status").textContent = text;
  $("status").classList.toggle("bad", bad);
}

function banner(text, ...buttons) {
  $("banner").replaceChildren(h("span", {}, text), ...buttons);
  $("banner").hidden = false;
}

function queueSave() {
  dirty = true;
  if (blocked) return;
  status("Saving…");
  clearTimeout(saveTimer);
  saveTimer = setTimeout(save, 400);
}

async function save() {
  if (saving || blocked || !dirty) return;
  saving = true;
  dirty = false;
  try {
    const response = await fetch("/api/tree", {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ base_revision: revision, tree }),
    });
    const body = await response.json();
    if (response.ok) {
      revision = body.revision;
      status("Saved");
    } else {
      dirty = true;
      if (response.status === 409) conflict();
      else status(`Not saved: ${body.error}`, true);
    }
  } catch {
    dirty = true;
    status("Not saved. Is serve.py still running?", true);
    saveTimer = setTimeout(save, 3000);
  } finally {
    saving = false;
  }
  if (dirty && !blocked && !$("status").classList.contains("bad")) save();
}

function conflict() {
  blocked = true;
  status("Not saved", true);
  banner("The file changed on disk while you were editing.",
    h("button", { onclick: () => load({ replace: true }) }, "Load the file's version"),
    h("button", { onclick: keepMine }, "Keep mine"));
}

async function keepMine() {
  try {
    revision = (await fetchTree()).revision;
    blocked = false;
    $("banner").hidden = true;
    queueSave();
  } catch (error) {
    toast(error.message);
  }
}

async function fetchTree() {
  const response = await fetch("/api/tree");
  const body = await response.json();
  if (!response.ok) throw new Error(body.error);
  return body;
}

/** Reads the file. Unless replacing, leaves unsaved edits alone and does nothing if it's unchanged. */
async function load({ replace = false } = {}) {
  const first = revision === null;
  try {
    const body = await fetchTree();
    if (!replace && (dirty || saving || dragging || body.revision === revision)) return;
    const loaded = model.normalise(body.tree);
    if (!first) undoStack.push(JSON.stringify(tree));
    redoStack.length = 0;
    lastField = null;
    tree = loaded;
    revision = body.revision;
    dirty = false;
    blocked = false;
    $("banner").hidden = true;
    status("Saved");
    $("status").title = body.file;
    draw();
    if (first) fitView();
    else toast("Loaded the version on disk.");
  } catch (error) {
    // Never save over a file that couldn't be read.
    if (first || replace) {
      blocked = true;
      status("Not loaded", true);
      banner(`Can't open the skill tree. ${error.message}`,
        h("button", { onclick: () => load({ replace: true }) }, "Try again"));
    }
  }
}

setInterval(() => { if (!document.hidden && revision !== null && !blocked) load(); }, 2000);
window.addEventListener("beforeunload", (event) => {
  if (dirty || saving) event.preventDefault();
});

// --- Drawing ----------------------------------------------------------------------------------

const colourOf = (skill) =>
  tree.branches.find((branch) => branch.id === skill.branch)?.colour ?? NO_BRANCH;

function draw() {
  drawCanvas();
  drawInspector();
}

function drawView() {
  $("world").style.transform = `translate(${view.x}px, ${view.y}px) scale(${view.zoom})`;
  const size = model.GRID * view.zoom * (view.zoom < 0.5 ? 4 : 1);
  canvas.style.backgroundSize = `${size}px ${size}px`;
  canvas.style.backgroundPosition = `${view.x - size / 2}px ${view.y - size / 2}px`;
}

function drawCanvas() {
  const ids = new Set(tree.skills.map((skill) => skill.id));
  selected = new Set([...selected].filter((id) => ids.has(id)));
  if (selectedEdge
    && !model.findSkill(tree, selectedEdge.to)?.requires.some((need) => need.skill === selectedEdge.from)) {
    selectedEdge = null;
  }
  document.body.classList.toggle("trying", trying);
  $("mode-edit").setAttribute("aria-pressed", String(!trying));
  $("mode-try").setAttribute("aria-pressed", String(trying));
  $("add").disabled = trying;
  $("undo").disabled = trying || undoStack.length === 0;
  $("redo").disabled = trying || redoStack.length === 0;
  $("empty").hidden = tree.skills.length > 0;
  $("hint").textContent = trying
    ? "Click a skill to buy a rank. Right-click to give one back."
    : "Double-click: new skill. Drag a square: link. Scroll: move. Cmd/Ctrl+scroll: zoom. Shift+drag: select several.";
  drawSkills();
  drawEdges();
  drawView();
}

function drawSkills() {
  const layer = $("skills");
  const old = new Map([...layer.children].map((element) => [element.dataset.id, element]));
  const query = $("search").value.trim().toLowerCase();
  const left = budget - model.spent(tree, ranks);
  for (const skill of tree.skills) {
    let element = old.get(skill.id);
    old.delete(skill.id);
    if (!element) {
      element = h("div", { tabIndex: 0 });
      element.setAttribute("role", "button");
      element.dataset.id = skill.id;
      layer.append(element);
    }
    const rank = trying ? ranks[skill.id] ?? 0 : 0;
    const open = trying && model.isUnlocked(skill, ranks);
    const classes = ["skill"];
    if (selected.has(skill.id) && !trying) classes.push("selected");
    if (query && !`${skill.name} ${skill.id} ${skill.description} ${skill.effects.map((e) => e.stat).join(" ")}`
      .toLowerCase().includes(query)) classes.push("faded");
    if (open) classes.push("open");
    if (open && rank < skill.max_rank && skill.costs[rank] <= left) classes.push("affordable");
    if (rank > 0) classes.push("owned");
    element.className = classes.join(" ");
    element.style.left = `${skill.x}px`;
    element.style.top = `${skill.y}px`;
    element.style.setProperty("--colour", colourOf(skill));
    element.title = skill.description;

    const pips = skill.max_rank <= 8
      ? Array.from({ length: skill.max_rank }, (_, i) => h("i", { class: i < rank ? "on" : "" }))
      : [trying ? `${rank}/${skill.max_rank}` : `${skill.max_rank} ranks`];
    const costs = [Math.min(...skill.costs), Math.max(...skill.costs)];
    let cost = costs[0] === costs[1] ? `${costs[0]}` : `${costs[0]}–${costs[1]}`;
    if (trying) cost = rank < skill.max_rank ? `${skill.costs[rank]}` : "";
    element.replaceChildren(
      h("div", { class: "name" }, skill.name || "(no name)"),
      h("div", { class: "foot" },
        h("span", { class: "pips" }, pips),
        h("span", { class: "cost" }, cost && `◆ ${cost}`)),
      ...["n", "e", "s", "w"].map((side) => h("span", { class: `port ${side}` })));
  }
  for (const element of old.values()) element.remove();
}

function drawEdges(draft = null) {
  const edges = [];
  for (const skill of tree.skills) {
    for (const need of skill.requires) {
      const from = model.findSkill(tree, need.skill);
      if (!from) continue;
      const met = trying && (ranks[from.id] ?? 0) >= need.rank;
      const colour = trying ? (met ? "#ffaa3b" : "#3b3459") : colourOf(from);
      const line = { x1: from.x, y1: from.y, x2: skill.x, y2: skill.y };
      const middle = visibleMiddle(from, skill);
      const angle = Math.atan2(skill.y - from.y, skill.x - from.x) * 180 / Math.PI;
      const chosen = !trying && selectedEdge?.from === from.id && selectedEdge?.to === skill.id;
      const group = s("g", {
        class: `${skill.requires_mode === "any" && skill.requires.length > 1 ? "any" : ""} ${chosen ? "selected" : ""}`,
      },
      s("line", { ...line, class: "line", stroke: colour }),
      s("path", {
        d: "M-7,-7 L8,0 L-7,7 Z", class: "arrow", fill: colour,
        transform: `translate(${middle.x} ${middle.y}) rotate(${angle})`,
      }),
      s("line", { ...line, class: "hit" }));
      if (need.rank > 1) group.append(s("text", { x: middle.x, y: middle.y - 14 }, `rank ${need.rank}`));
      group.dataset.from = from.id;
      group.dataset.to = skill.id;
      edges.push(group);
    }
  }
  if (draft) edges.push(s("line", { ...draft, class: "draft" }));
  $("edges").replaceChildren(...edges);
}

/** The middle of the part of a link that shows between its two cards. */
function visibleMiddle(from, to) {
  const dx = to.x - from.x;
  const dy = to.y - from.y;
  const inside = Math.min(0.5, HALF_W / Math.abs(dx || 1e-9), HALF_H / Math.abs(dy || 1e-9));
  const t = inside + (1 - 2 * inside) / 2;
  return { x: from.x + dx * t, y: from.y + dy * t };
}

function fitView() {
  const width = canvas.clientWidth;
  const height = canvas.clientHeight;
  if (tree.skills.length === 0) {
    view = { x: width / 2, y: height / 2, zoom: 1 };
  } else {
    const xs = tree.skills.map((skill) => skill.x);
    const ys = tree.skills.map((skill) => skill.y);
    const [left, right] = [Math.min(...xs) - HALF_W, Math.max(...xs) + HALF_W];
    const [top, bottom] = [Math.min(...ys) - HALF_H, Math.max(...ys) + HALF_H];
    const zoom = Math.max(0.15, Math.min(1, (width - 80) / (right - left), (height - 100) / (bottom - top)));
    view = {
      zoom,
      x: width / 2 - zoom * (left + right) / 2,
      y: height / 2 - zoom * (top + bottom) / 2,
    };
  }
  drawView();
}

function centreOn(skill) {
  view.x = canvas.clientWidth / 2 - skill.x * view.zoom;
  view.y = canvas.clientHeight / 2 - skill.y * view.zoom;
}

// --- Inspector --------------------------------------------------------------------------------

function field(label, control) {
  return h("label", { class: "field" }, h("span", {}, label), control);
}

/** A text box that edits as you type. */
function textBox(value, field, apply, props = {}) {
  const { area = false, ...rest } = props;
  return h(area ? "textarea" : "input", {
    value, ...rest,
    oninput: (event) => change(() => apply(event.target.value), field),
  });
}

/** A number box that edits as you type. Leaving it on something unusable restores the last number. */
function numberBox(value, field, apply, { min = 0, ...props } = {}) {
  let last = value;
  return h("input", {
    type: "number", value, min, step: 1, ...props,
    oninput: (event) => {
      const number = Number(event.target.value);
      if (event.target.value === "" || !Number.isFinite(number) || number < min) return;
      last = props.step === "any" ? number : Math.min(Math.round(number), props.max ?? Infinity);
      change(() => apply(last), field);
    },
    onchange: (event) => { event.target.value = last; },
  });
}

/**
 * A part of the panel that keeps up while a box elsewhere in it is being typed in. The panel as a
 * whole isn't redrawn then: that would take the box, and the focus, away.
 */
function live(render) {
  const element = h("div", { class: "live" }, render());
  element.refresh = () => {
    if (!element.contains(document.activeElement)) element.replaceChildren(...[render()].flat().filter(Boolean));
  };
  return element;
}

function refreshLive() {
  for (const element of $("inspector").querySelectorAll(".live")) element.refresh();
}

function select(value, options, apply, props = {}) {
  return h("select", { ...props, onchange: (event) => apply(event.target.value) },
    options.map(([id, text]) => h("option", { value: id, selected: id === value }, text)));
}

function drawInspector() {
  const panel = $("inspector");
  const scroll = panel.scrollTop;
  const controls = () => [...panel.querySelectorAll("button, input, select, textarea")];
  const focused = controls().indexOf(document.activeElement);
  const label = document.activeElement?.getAttribute("aria-label");
  const sections = trying ? tryPanel()
    : selectedEdge ? edgePanel()
      : selected.size === 1 ? skillPanel(model.findSkill(tree, [...selected][0]))
        : selected.size > 1 ? severalPanel()
          : treePanel();
  panel.replaceChildren(...sections.filter(Boolean));
  panel.scrollTop = scroll;
  const again = controls()[focused];
  if (again && again.getAttribute("aria-label") === label) again.focus();
}

const branchOptions = () =>
  [["", "No branch"], ...tree.branches.map((branch) => [branch.id, branch.name])];

function selectOnly(id, { centre = false } = {}) {
  selected = new Set(id === null ? [] : [id]);
  selectedEdge = null;
  lastField = null;
  if (centre) centreOn(model.findSkill(tree, id));
  draw();
}

function skillPanel(skill) {
  const idBox = h("input", {
    value: skill.id, spellcheck: false,
    onchange: (event) => {
      change(() => {
        model.setSkillId(tree, skill, event.target.value);
        selected = new Set([skill.id]);
      }, `id:${tree.skills.indexOf(skill)}`);
      event.target.value = skill.id;
    },
  });
  return [
    h("section", {},
      field("Name", textBox(skill.name, `name:${tree.skills.indexOf(skill)}`, (value) => {
        model.renameSkill(tree, skill, value);
        selected = new Set([skill.id]);
        idBox.value = skill.id;
      }, { id: "skill-name" })),
      field("Branch", select(skill.branch ?? "", branchOptions(),
        (value) => change(() => { skill.branch = value || null; }))),
      field("Text the player reads", textBox(skill.description, `description:${skill.id}`,
        (value) => { skill.description = value; }, { area: true }))),
    h("section", {},
      h("h3", {}, "Effects"),
      skill.effects.map((effect, index) => effectRow(skill, effect, index)),
      h("div", {}, h("button", {
        onclick: () => {
          change(() => skill.effects.push({ stat: "", op: "percent", per_rank: 10 }));
          [...document.querySelectorAll(".effect input[list]")].at(-1)?.focus();
        },
      }, "Add effect"))),
    h("section", {},
      h("h3", {}, "Ranks and cost"),
      h("div", { class: "row" },
        h("span", { class: "grow" }, "Ranks"),
        numberBox(skill.max_rank, `ranks:${skill.id}`, (value) => {
          skill.max_rank = value;
          skill.costs = model.fitCosts(skill.costs, value);
        }, { min: 1, max: 100, "aria-label": "Ranks" })),
      live(() => h("p", { class: "note" }, `Dark essence for each rank, ${model.totalCost(skill)} in all`)),
      live(() => costBoxes(skill))),
    h("section", {},
      h("h3", {}, "Requires"),
      skill.requires.length === 0
        ? h("p", { class: "note" }, "Nothing: it can be bought from the start.") : null,
      skill.requires.length > 1 ? select(skill.requires_mode,
        [["all", "All of these"], ["any", "Any one of these"]],
        (value) => change(() => { skill.requires_mode = value; }), { "aria-label": "How many are needed" }) : null,
      skill.requires.map((need) => requirementRow(skill, need))),
    h("section", {},
      field("Design notes", textBox(skill.notes, `notes:${skill.id}`,
        (value) => { skill.notes = value; }, { area: true })),
      field("Id used in code", idBox)),
    h("div", { class: "row" },
      h("button", { onclick: duplicate }, "Duplicate"),
      h("button", { onclick: removeSelection }, "Delete")),
  ];
}

function costBoxes(skill) {
  const first = h("input", { type: "number", min: 0, value: skill.costs[0], "aria-label": "First cost" });
  const growth = h("input", { type: "number", min: 0, step: 0.1, value: 1.5, "aria-label": "Growth per rank" });
  return [
    h("div", { class: "costs" }, skill.costs.map((cost, rank) =>
      numberBox(cost, `cost:${skill.id}:${rank}`, (value) => { skill.costs[rank] = value; },
        { "aria-label": `Cost of rank ${rank + 1}` }))),
    skill.max_rank > 1 ? h("div", { class: "row" },
      h("span", {}, "From"), first, h("span", {}, "×"), growth,
      h("button", {
        class: "fixed",
        onclick: () => change(() => {
          const start = Number(first.value);
          const by = Number(growth.value);
          if (start >= 0 && by >= 0) skill.costs = model.costCurve(start, by, skill.max_rank);
        }),
      }, "Fill")) : null,
  ].filter(Boolean);
}

function effectRow(skill, effect, index) {
  return h("div", { class: "effect" },
    textBox(effect.stat, `stat:${skill.id}:${index}`, (value) => { effect.stat = value; }, {
      list: "stats", "aria-label": "What it changes",
      placeholder: effect.op === "unlock" ? "What it unlocks" : "What it changes",
    }),
    h("div", { class: "row" },
      select(effect.op, [["percent", "Change by %"], ["add", "Change by"], ["unlock", "Unlock"]],
        (value) => change(() => {
          effect.op = value;
          effect.per_rank = value === "unlock" ? null : effect.per_rank ?? 10;
        }), { "aria-label": "Kind of effect" }),
      effect.op === "unlock" ? null : numberBox(effect.per_rank,
        `amount:${skill.id}:${index}`, (value) => { effect.per_rank = value; },
        { min: -Infinity, step: "any", "aria-label": "Amount per rank" }),
      effect.op === "unlock" ? null : h("span", { class: "note fixed" }, "per rank"),
      h("button", {
        class: "quiet fixed", "aria-label": "Remove effect", title: "Remove effect",
        onclick: () => change(() => skill.effects.splice(index, 1)),
      }, "✕")));
}

function requirementRow(skill, need) {
  const source = model.findSkill(tree, need.skill);
  return h("div", { class: "row" },
    h("button", {
      class: "link grow", disabled: !source,
      onclick: () => selectOnly(need.skill, { centre: true }),
    }, source?.name ?? `${need.skill} (missing)`),
    h("span", { class: "note" }, "rank"),
    numberBox(need.rank, `need:${skill.id}:${need.skill}`, (value) => { need.rank = value; },
      { min: 1, max: source?.max_rank ?? 1, "aria-label": "Rank needed" }),
    h("button", {
      class: "quiet fixed", "aria-label": "Remove link", title: "Remove link",
      onclick: () => change(() => model.disconnect(tree, need.skill, skill.id)),
    }, "✕"));
}

function edgePanel() {
  const target = model.findSkill(tree, selectedEdge.to);
  const need = target.requires.find((entry) => entry.skill === selectedEdge.from);
  return [
    h("section", {},
      h("h2", {}, `${target.name} requires`),
      requirementRow(target, need)),
    h("div", {}, h("button", { onclick: removeSelection }, "Delete link")),
  ];
}

function severalPanel() {
  const skills = tree.skills.filter((skill) => selected.has(skill.id));
  const branches = new Set(skills.map((skill) => skill.branch ?? ""));
  const same = branches.size === 1 ? [...branches][0] : null;
  return [
    h("section", {},
      h("h2", {}, `${skills.length} skills selected`),
      h("p", {}, `${skills.reduce((sum, skill) => sum + model.totalCost(skill), 0)} Dark essence in all`),
      field("Branch", select(same ?? "mixed",
        [...(same === null ? [["mixed", "Several"]] : []), ...branchOptions()],
        (value) => {
          if (value !== "mixed") change(() => { for (const skill of skills) skill.branch = value || null; });
        }))),
    h("div", { class: "row" },
      h("button", { onclick: duplicate }, "Duplicate"),
      h("button", { onclick: removeSelection }, "Delete")),
  ];
}

function treePanel() {
  const issues = model.findIssues(tree);
  const total = tree.skills.reduce((sum, skill) => sum + model.totalCost(skill), 0);
  return [
    h("section", {},
      h("h2", {}, "Whole tree"),
      h("div", { class: "figures" },
        h("span", {}, "Skills"), h("span", {}, String(tree.skills.length)),
        h("span", {}, "Dark essence to buy it all"), h("span", {}, total.toLocaleString()))),
    h("section", {},
      h("h3", {}, "Branches"),
      tree.branches.map(branchRow),
      h("div", {}, h("button", {
        onclick: () => change(() => {
          const used = new Set(tree.branches.map((branch) => branch.colour));
          tree.branches.push({
            id: model.uniqueId(tree.branches, "branch"), name: "New branch",
            colour: model.COLOURS.find((colour) => !used.has(colour)) ?? model.COLOURS[0],
          });
        }),
      }, "Add branch"))),
    h("section", {},
      h("h3", {}, issues.length === 0 ? "To finish" : `To finish (${issues.length})`),
      issues.length === 0
        ? h("p", { class: "note" }, tree.skills.length === 0
          ? "Gaps in the design show up here." : "Nothing: every skill is complete.")
        : issues.map((issue) => h("button", {
          class: "link", onclick: () => selectOnly(issue.skill, { centre: true }),
        }, issue.text))),
    h("section", {}, field("Notes on the whole tree", textBox(tree.notes, "tree-notes",
      (value) => { tree.notes = value; }, { area: true }))),
  ];
}

function branchRow(branch) {
  const skills = tree.skills.filter((skill) => skill.branch === branch.id);
  const cost = skills.reduce((sum, skill) => sum + model.totalCost(skill), 0);
  return h("div", { class: "field" },
    h("div", { class: "row" },
      h("button", {
        class: "dot", colour: branch.colour, "aria-label": `Colour of ${branch.name}`, title: "Change colour",
        onclick: () => {
          openSwatches = openSwatches === branch.id ? null : branch.id;
          drawInspector();
        },
      }),
      textBox(branch.name, `branch:${branch.id}`, (value) => { branch.name = value; }, { "aria-label": "Branch name" }),
      h("button", {
        class: "quiet fixed", "aria-label": `Remove ${branch.name}`, title: "Remove branch (its skills stay)",
        onclick: () => change(() => {
          tree.branches = tree.branches.filter((other) => other !== branch);
          for (const skill of skills) skill.branch = null;
        }),
      }, "✕")),
    openSwatches === branch.id ? h("div", { class: "swatches" }, model.COLOURS.map((colour) => h("button", {
      class: "swatch", colour, "aria-label": colour, "aria-pressed": String(colour === branch.colour),
      onclick: () => {
        openSwatches = null;
        change(() => { branch.colour = colour; });
        drawInspector();
      },
    }))) : null,
    h("span", {}, `${skills.length} ${skills.length === 1 ? "skill" : "skills"}, ${cost.toLocaleString()} Dark essence`));
}

function tryPanel() {
  const totals = new Map();
  for (const skill of tree.skills) {
    const rank = ranks[skill.id] ?? 0;
    if (rank === 0) continue;
    for (const effect of skill.effects) {
      const key = `${effect.op}:${effect.stat}`;
      const entry = totals.get(key) ?? { ...effect, sum: 0 };
      entry.sum += (effect.per_rank ?? 0) * rank;
      totals.set(key, entry);
    }
  }
  const amount = ({ op, sum }) => op === "unlock" ? "unlocked"
    : `${sum > 0 ? "+" : ""}${Math.round(sum * 100) / 100}${op === "percent" ? "%" : ""}`;
  return [
    h("section", {},
      h("h2", {}, "Try it"),
      h("p", { class: "note" }, "Play the tree as a player would. Nothing here is saved."),
      h("div", { class: "row" },
        h("span", { class: "grow" }, "Dark essence earned"),
        h("input", {
          type: "number", min: 0, value: budget, "aria-label": "Dark essence earned",
          oninput: (event) => {
            budget = Math.max(0, Math.round(Number(event.target.value) || 0));
            drawCanvas();
            refreshLive();
          },
        })),
      live(() => h("div", { class: "figures" },
        h("span", {}, "Spent"), h("span", {}, String(model.spent(tree, ranks))),
        h("span", {}, "Left"), h("span", {}, String(budget - model.spent(tree, ranks))))),
      h("div", {}, h("button", {
        disabled: model.spent(tree, ranks) === 0 && totals.size === 0,
        onclick: () => { ranks = {}; draw(); },
      }, "Start over"))),
    h("section", {},
      h("h3", {}, "What you have"),
      totals.size === 0 ? h("p", { class: "note" }, "The effects you buy add up here.")
        : h("div", { class: "figures" }, [...totals.values()].flatMap((entry) =>
          [h("span", {}, entry.stat || "(nothing named)"), h("span", {}, amount(entry))]))),
  ];
}

// --- Actions ----------------------------------------------------------------------------------

const snap = (value) => Math.round(value / model.GRID) * model.GRID;

function toWorld(event) {
  const box = canvas.getBoundingClientRect();
  return {
    x: (event.clientX - box.left - view.x) / view.zoom,
    y: (event.clientY - box.top - view.y) / view.zoom,
  };
}

function createSkill(at, from = null) {
  change(() => {
    const parent = from && model.findSkill(tree, from);
    const skill = model.addSkill(tree, {
      x: snap(at.x), y: snap(at.y), branch: parent?.branch ?? tree.branches[0]?.id ?? null,
    });
    if (from) model.connect(tree, from, skill.id);
    selected = new Set([skill.id]);
    selectedEdge = null;
  });
  $("skill-name").focus();
  $("skill-name").select();
}

/** Adds a skill in the middle of the view, or below it where there is room. */
function addInView() {
  const at = {
    x: snap((canvas.clientWidth / 2 - view.x) / view.zoom),
    y: snap((canvas.clientHeight / 2 - view.y) / view.zoom),
  };
  const overlaps = (skill) => Math.abs(skill.x - at.x) < 2 * HALF_W && Math.abs(skill.y - at.y) < 2 * HALF_H;
  while (tree.skills.some(overlaps)) at.y += model.GRID * 4;
  if (at.y * view.zoom + view.y > canvas.clientHeight - 2 * HALF_H) centreOn(at);
  createSkill(at);
}

function duplicate() {
  if (selected.size === 0) return;
  change(() => { selected = new Set(model.duplicateSkills(tree, selected).map((copy) => copy.id)); });
}

function removeSelection() {
  if (selectedEdge) change(() => model.disconnect(tree, selectedEdge.from, selectedEdge.to));
  else if (selected.size > 0) change(() => model.removeSkills(tree, selected));
}

function buy(id) {
  const reason = model.whyNotBuy(tree, ranks, budget, id);
  if (reason) return toast(reason);
  ranks[id] = (ranks[id] ?? 0) + 1;
  draw();
}

function refund(id) {
  const reason = model.whyNotRefund(tree, ranks, id);
  if (reason) return toast(reason);
  ranks[id] -= 1;
  draw();
}

function setTrying(on) {
  trying = on;
  ranks = {};
  selected = new Set();
  selectedEdge = null;
  draw();
}

// --- Mouse ------------------------------------------------------------------------------------

/** Follows one press until release. `move` and `up` get the event and whether it went anywhere. */
function drag(event, move, up) {
  const start = { x: event.clientX, y: event.clientY };
  let moved = false;
  dragging = true;
  const controller = new AbortController();
  const on = (type, handler) => window.addEventListener(type, handler, { signal: controller.signal });
  on("pointermove", (next) => {
    if (next.pointerId !== event.pointerId) return;
    moved ||= Math.hypot(next.clientX - start.x, next.clientY - start.y) > 4;
    if (moved) move(next);
  });
  const finish = (next) => {
    if (next.pointerId !== event.pointerId) return;
    controller.abort();
    dragging = false;
    up(next, moved);
  };
  on("pointerup", finish);
  on("pointercancel", finish);
}

function pan(event, onClick = () => {}) {
  const origin = { x: view.x - event.clientX, y: view.y - event.clientY };
  canvas.classList.add("panning");
  drag(event, (next) => {
    view.x = origin.x + next.clientX;
    view.y = origin.y + next.clientY;
    drawView();
  }, (_, moved) => {
    canvas.classList.remove("panning");
    if (!moved) onClick();
  });
}

const skillUnder = (event) =>
  document.elementFromPoint(event.clientX, event.clientY)?.closest(".skill")?.dataset.id ?? null;

function linkFrom(event, from) {
  const source = model.findSkill(tree, from);
  const markTarget = (id) => {
    for (const element of $("skills").children) {
      element.classList.toggle("target", element.dataset.id === id && id !== from);
    }
  };
  drag(event, (next) => {
    const at = toWorld(next);
    markTarget(skillUnder(next));
    drawEdges({ x1: source.x, y1: source.y, x2: at.x, y2: at.y });
  }, (next, moved) => {
    markTarget(null);
    drawEdges();
    if (!moved || next.type === "pointercancel") return;
    const target = skillUnder(next);
    if (target === from) return;
    if (target) {
      const problem = change(() => model.connect(tree, from, target));
      if (problem) toast(problem);
    } else if (canvas.contains(document.elementFromPoint(next.clientX, next.clientY))) {
      createSkill(toWorld(next), from);
    }
  });
}

function moveSkills(event, id) {
  if (event.shiftKey) {
    if (selected.has(id)) selected.delete(id);
    else selected.add(id);
    selectedEdge = null;
    draw();
    return;
  }
  if (!selected.has(id)) selectOnly(id);
  const start = toWorld(event);
  const before = JSON.stringify(tree);
  const moving = tree.skills.filter((skill) => selected.has(skill.id))
    .map((skill) => ({ skill, x: skill.x, y: skill.y }));
  drag(event, (next) => {
    const at = toWorld(next);
    for (const { skill, x, y } of moving) {
      skill.x = x + snap(at.x - start.x);
      skill.y = y + snap(at.y - start.y);
    }
    drawSkills();
    drawEdges();
  }, (_, moved) => {
    if (!moved) return selectOnly(id);
    // Rewind, so the whole drag is one change to undo.
    const after = moving.map(({ skill }) => ({ id: skill.id, x: skill.x, y: skill.y }));
    tree = JSON.parse(before);
    change(() => {
      for (const { id: movedId, x, y } of after) Object.assign(model.findSkill(tree, movedId), { x, y });
    });
    drawInspector();
  });
}

function marquee(event) {
  const box = canvas.getBoundingClientRect();
  const start = toWorld(event);
  const [x0, y0] = [event.clientX - box.left, event.clientY - box.top];
  const element = $("marquee");
  drag(event, (next) => {
    const [x1, y1] = [next.clientX - box.left, next.clientY - box.top];
    element.hidden = false;
    Object.assign(element.style, {
      left: `${Math.min(x0, x1)}px`, top: `${Math.min(y0, y1)}px`,
      width: `${Math.abs(x1 - x0)}px`, height: `${Math.abs(y1 - y0)}px`,
    });
  }, (next, moved) => {
    element.hidden = true;
    if (!moved) return;
    const end = toWorld(next);
    selectedEdge = null;
    for (const skill of tree.skills) {
      if (skill.x + HALF_W > Math.min(start.x, end.x) && skill.x - HALF_W < Math.max(start.x, end.x)
        && skill.y + HALF_H > Math.min(start.y, end.y) && skill.y - HALF_H < Math.max(start.y, end.y)) {
        selected.add(skill.id);
      }
    }
    draw();
  });
}

canvas.addEventListener("pointerdown", (event) => {
  // Leaving a text box here, not on release, applies its value before anything is redrawn.
  if (document.activeElement !== document.body) document.activeElement.blur();
  if (event.button === 1) {
    event.preventDefault();
    return pan(event);
  }
  if (event.button !== 0 || (event.ctrlKey && trying)) return;
  const id = event.target.closest(".skill")?.dataset.id;
  if (trying) return pan(event, () => { if (id) buy(id); });
  if (id) return event.target.closest(".port") ? linkFrom(event, id) : moveSkills(event, id);
  const edge = event.target.closest("#edges g");
  if (edge) {
    selected = new Set();
    selectedEdge = { from: edge.dataset.from, to: edge.dataset.to };
    lastField = null;
    return draw();
  }
  if (event.shiftKey) return marquee(event);
  pan(event, () => selectOnly(null));
});

canvas.addEventListener("dblclick", (event) => {
  if (!trying && !event.target.closest(".skill, #edges g")) createSkill(toWorld(event));
});

canvas.addEventListener("contextmenu", (event) => {
  if (!trying) return;
  event.preventDefault();
  const id = event.target.closest(".skill")?.dataset.id;
  if (id) refund(id);
});

canvas.addEventListener("wheel", (event) => {
  event.preventDefault();
  const unit = event.deltaMode === 1 ? 16 : 1;
  if (event.ctrlKey || event.metaKey) {
    const box = canvas.getBoundingClientRect();
    const [x, y] = [event.clientX - box.left, event.clientY - box.top];
    const delta = Math.max(-60, Math.min(60, event.deltaY * unit));
    const zoom = Math.max(0.15, Math.min(2, view.zoom * Math.exp(-delta * 0.008)));
    view.x = x - (x - view.x) * zoom / view.zoom;
    view.y = y - (y - view.y) * zoom / view.zoom;
    view.zoom = zoom;
  } else {
    view.x -= event.deltaX * unit;
    view.y -= event.deltaY * unit;
  }
  drawView();
}, { passive: false });

// --- Keyboard and toolbar ---------------------------------------------------------------------

const ARROWS = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };

window.addEventListener("keydown", (event) => {
  if (event.target.closest("input, textarea, select")) {
    if (event.key === "Escape") event.target.blur();
    return;
  }
  const id = event.target.closest(".skill")?.dataset.id;
  const command = event.metaKey || event.ctrlKey;
  const key = event.key.toLowerCase();
  let action = null;
  if (trying) {
    if (id && (key === "enter" || key === " ")) action = () => buy(id);
    else if (id && key === "backspace") action = () => refund(id);
    else if (key === "escape") action = () => setTrying(false);
  } else if (command && key === "z") action = event.shiftKey ? redo : undo;
  else if (command && key === "y") action = redo;
  else if (command && key === "d") action = duplicate;
  else if (command && key === "a") {
    action = () => { selected = new Set(tree.skills.map((skill) => skill.id)); selectedEdge = null; draw(); };
  } else if (!command && id && (key === "enter" || key === " ")) action = () => selectOnly(id);
  else if (!command && (key === "delete" || key === "backspace")) action = removeSelection;
  else if (!command && key === "n") action = addInView;
  else if (key === "escape") action = () => selectOnly(null);
  else if (!command && ARROWS[event.key] && selected.size > 0) {
    const [dx, dy] = ARROWS[event.key];
    action = () => change(() => {
      for (const skill of tree.skills) {
        if (!selected.has(skill.id)) continue;
        skill.x += dx * model.GRID;
        skill.y += dy * model.GRID;
      }
    }, `nudge:${[...selected].join()}`);
  }
  if (!action && !command && key === "f") action = fitView;
  if (!action) return;
  event.preventDefault();
  action();
});

$("mode-edit").onclick = () => setTrying(false);
$("mode-try").onclick = () => setTrying(true);
$("add").onclick = addInView;
$("undo").onclick = undo;
$("redo").onclick = redo;
$("fit").onclick = fitView;
$("search").oninput = drawSkills;
$("search").onkeydown = (event) => {
  if (event.key !== "Enter") return;
  const match = document.querySelector(".skill:not(.faded)");
  if (!match || !event.target.value.trim()) return;
  if (trying) {
    centreOn(model.findSkill(tree, match.dataset.id));
    drawView();
  } else selectOnly(match.dataset.id, { centre: true });
};

drawCanvas();
load();
