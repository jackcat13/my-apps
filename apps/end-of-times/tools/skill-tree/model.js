// The skill tree itself, with no DOM: what the file holds, the rules it obeys, and what "Try it"
// lets you buy. Tested by model.test.mjs.

export const FORMAT_VERSION = 1;
export const GRID = 24;

export const COLOURS = [
  "#ffaa3b", "#e86f27", "#b83d1b", "#b33fd1", "#eb94ff", "#847aa8", "#876e57", "#4b543b", "#fff0ad",
];

export const OPS = ["add", "percent", "unlock"];

const STARTING_BRANCHES = [
  { id: "economy", name: "Economy", colour: "#ffaa3b" },
  { id: "combat", name: "Combat", colour: "#b83d1b" },
  { id: "town_center", name: "Town center", colour: "#847aa8" },
];

/** A name as the snake_case id the game's code will use. */
export function slug(name) {
  const text = name.normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase()
    .replace(/['’]/g, "").replace(/[^a-z0-9]+/g, "_").replace(/^_+|_+$/g, "");
  return /^[a-z]/.test(text) ? text : `skill${text ? `_${text}` : ""}`;
}

/** `wanted`, or `wanted_2`, `wanted_3`… if something else already has it. */
export function uniqueId(items, wanted, except = null) {
  const taken = new Set(items.filter((item) => item !== except).map((item) => item.id));
  if (!taken.has(wanted)) return wanted;
  let n = 2;
  while (taken.has(`${wanted}_${n}`)) n += 1;
  return `${wanted}_${n}`;
}

const wholeNumber = (value, min, fallback) =>
  Number.isFinite(Number(value)) ? Math.max(min, Math.round(Number(value))) : fallback;

/** Exactly one cost per rank: extra ranks repeat the last cost. */
export function fitCosts(costs, maxRank) {
  const fitted = costs.slice(0, maxRank);
  while (fitted.length < maxRank) fitted.push(fitted.at(-1) ?? 1);
  return fitted;
}

export function costCurve(first, growth, maxRank) {
  return Array.from({ length: maxRank }, (_, rank) => Math.round(first * growth ** rank));
}

function normaliseSkill(raw) {
  const maxRank = wholeNumber(raw.max_rank ?? 1, 1, 1);
  return {
    id: String(raw.id),
    name: String(raw.name ?? raw.id),
    branch: raw.branch ?? null,
    x: wholeNumber(raw.x ?? 0, -Infinity, 0),
    y: wholeNumber(raw.y ?? 0, -Infinity, 0),
    description: String(raw.description ?? ""),
    max_rank: maxRank,
    costs: fitCosts((raw.costs ?? []).map((cost) => wholeNumber(cost, 0, 0)), maxRank),
    effects: (raw.effects ?? []).map((effect) => ({
      stat: String(effect.stat ?? ""),
      op: OPS.includes(effect.op) ? effect.op : "add",
      per_rank: effect.op === "unlock" ? null : Number(effect.per_rank ?? 0) || 0,
    })),
    requires_mode: raw.requires_mode === "any" ? "any" : "all",
    requires: (raw.requires ?? []).map((need) => ({
      skill: String(need.skill),
      rank: wholeNumber(need.rank ?? 1, 1, 1),
    })),
    notes: String(raw.notes ?? ""),
  };
}

/** Reads a file's content, filling in whatever it leaves out. `{}` is a new tree. */
export function normalise(raw) {
  if (raw === null || typeof raw !== "object" || Array.isArray(raw)) {
    throw new Error("The file does not hold a skill tree.");
  }
  if (Object.keys(raw).length > 0 && raw.version !== FORMAT_VERSION) {
    throw new Error(`The file is format version ${raw.version}; this editor reads ${FORMAT_VERSION}.`);
  }
  const skills = (raw.skills ?? []).map(normaliseSkill);
  if (new Set(skills.map((skill) => skill.id)).size !== skills.length) {
    throw new Error("Two skills in the file share an id.");
  }
  return {
    version: FORMAT_VERSION,
    currency: "dark_essence",
    notes: String(raw.notes ?? ""),
    branches: (raw.branches ?? STARTING_BRANCHES)
      .map(({ id, name, colour }) => ({ id, name: name ?? id, colour: colour ?? COLOURS[0] })),
    skills,
  };
}

export const findSkill = (tree, id) => tree.skills.find((skill) => skill.id === id);

export function addSkill(tree, { name = "New skill", branch = null, x = 0, y = 0 } = {}) {
  const skill = normaliseSkill({ id: uniqueId(tree.skills, slug(name)), name, branch, x, y });
  tree.skills.push(skill);
  return skill;
}

export function setSkillId(tree, skill, wanted) {
  const old = skill.id;
  skill.id = uniqueId(tree.skills, slug(wanted), skill);
  for (const other of tree.skills) {
    for (const need of other.requires) if (need.skill === old) need.skill = skill.id;
  }
}

/** Renames a skill. Its id follows the name until someone sets the id by hand. */
export function renameSkill(tree, skill, name) {
  const base = slug(skill.name);
  const followed = skill.id === base || new RegExp(`^${base}_\\d+$`).test(skill.id);
  skill.name = name;
  if (followed) setSkillId(tree, skill, name);
}

export function removeSkills(tree, ids) {
  tree.skills = tree.skills.filter((skill) => !ids.has(skill.id));
  for (const skill of tree.skills) {
    skill.requires = skill.requires.filter((need) => !ids.has(need.skill));
  }
}

/** Copies skills, keeping the links among the copies and to prerequisites outside them. */
export function duplicateSkills(tree, ids, offset = GRID * 2) {
  const renamed = new Map();
  const copies = tree.skills.filter((skill) => ids.has(skill.id)).map((skill) => {
    const copy = structuredClone(skill);
    copy.id = uniqueId(tree.skills, skill.id);
    copy.x += offset;
    copy.y += offset;
    renamed.set(skill.id, copy.id);
    tree.skills.push(copy);
    return copy;
  });
  for (const copy of copies) {
    for (const need of copy.requires) need.skill = renamed.get(need.skill) ?? need.skill;
  }
  return copies;
}

/** Whether `id` needs `other`, directly or through other skills. */
export function dependsOn(tree, id, other) {
  const seen = new Set();
  const queue = [id];
  while (queue.length > 0) {
    const current = queue.pop();
    if (seen.has(current)) continue;
    seen.add(current);
    for (const need of findSkill(tree, current)?.requires ?? []) {
      if (need.skill === other) return true;
      queue.push(need.skill);
    }
  }
  return false;
}

/** Makes `to` require `from`. Returns why not, or null once linked. */
export function connect(tree, from, to) {
  const target = findSkill(tree, to);
  if (from === to) return "A skill can't require itself.";
  if (target.requires.some((need) => need.skill === from)) return "Those two are already linked.";
  if (dependsOn(tree, from, to)) {
    return `That would be a loop: ${findSkill(tree, from).name} already needs ${target.name}.`;
  }
  target.requires.push({ skill: from, rank: 1 });
  return null;
}

export function disconnect(tree, from, to) {
  const target = findSkill(tree, to);
  target.requires = target.requires.filter((need) => need.skill !== from);
}

export const totalCost = (skill) => skill.costs.reduce((sum, cost) => sum + cost, 0);

/** Everything that would stop, or puzzle, whoever implements the tree. */
export function findIssues(tree) {
  const issues = [];
  const names = new Map();
  for (const skill of tree.skills) {
    const report = (text) => issues.push({ skill: skill.id, text: `${skill.name || skill.id}: ${text}` });
    const key = skill.name.trim().toLowerCase();
    if (!key) report("has no name");
    else if (names.has(key)) report("shares its name with another skill");
    names.set(key, skill.id);
    if (skill.effects.length === 0) report("has no effect");
    for (const effect of skill.effects) {
      if (!effect.stat.trim()) report("has an effect with nothing to change");
      else if (effect.op !== "unlock" && effect.per_rank === 0) report(`“${effect.stat}” changes by 0`);
    }
    if (skill.branch !== null && !tree.branches.some((branch) => branch.id === skill.branch)) {
      report("is in a branch that doesn't exist");
    }
    for (const need of skill.requires) {
      const source = findSkill(tree, need.skill);
      if (!source) report(`requires “${need.skill}”, which doesn't exist`);
      else if (need.rank > source.max_rank) {
        report(`requires rank ${need.rank} of ${source.name}, which stops at ${source.max_rank}`);
      }
    }
    if (dependsOn(tree, skill.id, skill.id)) report("requires itself through a loop");
  }
  return issues;
}

// --- Try it: `ranks` maps a skill id to the ranks bought ---

export function isUnlocked(skill, ranks) {
  if (skill.requires.length === 0) return true;
  const met = (need) => (ranks[need.skill] ?? 0) >= need.rank;
  return skill.requires_mode === "any" ? skill.requires.some(met) : skill.requires.every(met);
}

export function spent(tree, ranks) {
  return tree.skills.reduce(
    (sum, skill) => sum + skill.costs.slice(0, ranks[skill.id] ?? 0).reduce((a, b) => a + b, 0), 0);
}

/** Why the next rank can't be bought, or null if it can. */
export function whyNotBuy(tree, ranks, budget, id) {
  const skill = findSkill(tree, id);
  const rank = ranks[id] ?? 0;
  if (rank >= skill.max_rank) return `${skill.name} is at its last rank.`;
  if (!isUnlocked(skill, ranks)) return `${skill.name} is still locked.`;
  const missing = skill.costs[rank] - (budget - spent(tree, ranks));
  return missing > 0 ? `${missing} more Dark essence needed for ${skill.name}.` : null;
}

/** Why the last rank can't be given back, or null if it can. */
export function whyNotRefund(tree, ranks, id) {
  const rank = ranks[id] ?? 0;
  if (rank === 0) return "Nothing to give back there.";
  const after = { ...ranks, [id]: rank - 1 };
  const stranded = tree.skills.find((skill) => (after[skill.id] ?? 0) > 0 && !isUnlocked(skill, after));
  return stranded ? `${stranded.name} depends on it. Give that back first.` : null;
}
