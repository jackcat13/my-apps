// node --test apps/end-of-times/tools/skill-tree/model.test.mjs
import assert from "node:assert/strict";
import { test } from "node:test";
import * as m from "./model.js";

/** root (2 ranks: 5, 10) -> left, right; both -> top. */
function sample() {
  const tree = m.normalise({});
  for (const name of ["Root", "Left", "Right", "Top"]) m.addSkill(tree, { name });
  const root = m.findSkill(tree, "root");
  root.max_rank = 2;
  root.costs = [5, 10];
  for (const [from, to] of [["root", "left"], ["root", "right"], ["left", "top"], ["right", "top"]]) {
    assert.equal(m.connect(tree, from, to), null);
  }
  return tree;
}

test("an empty file is a new tree, and a saved tree reads back unchanged", () => {
  assert.deepEqual(m.normalise({}).skills, []);
  const tree = sample();
  assert.deepEqual(m.normalise(JSON.parse(JSON.stringify(tree))), tree);
});

test("other format versions and duplicate ids are refused", () => {
  assert.throws(() => m.normalise({ version: 2 }), /version 2/);
  assert.throws(() => m.normalise([]), /skill tree/);
  assert.throws(() => m.normalise({ version: 1, skills: [{ id: "a" }, { id: "a" }] }), /share an id/);
});

test("ids are snake_case identifiers", () => {
  assert.equal(m.slug("Hunter's Édge  II"), "hunters_edge_ii");
  assert.equal(m.slug("2 axes"), "skill_2_axes");
  assert.equal(m.slug("!!"), "skill");
});

test("an id follows its name until set by hand, and links follow the id", () => {
  const tree = sample();
  const root = m.findSkill(tree, "root");
  m.renameSkill(tree, root, "Left");
  assert.equal(root.id, "left_2");
  assert.equal(m.findSkill(tree, "right").requires[0].skill, "left_2");
  m.renameSkill(tree, root, "Origin");
  assert.equal(root.id, "origin");
  m.setSkillId(tree, root, "start");
  m.renameSkill(tree, root, "Beginning");
  assert.equal(root.id, "start");
});

test("loops, self links and repeated links are refused", () => {
  const tree = sample();
  assert.match(m.connect(tree, "top", "root"), /loop/);
  assert.match(m.connect(tree, "top", "top"), /itself/);
  assert.match(m.connect(tree, "root", "left"), /already/);
});

test("removing a skill removes the links to it", () => {
  const tree = sample();
  m.removeSkills(tree, new Set(["left"]));
  assert.deepEqual(m.findSkill(tree, "top").requires, [{ skill: "right", rank: 1 }]);
});

test("copies link to each other, and keep prerequisites that were not copied", () => {
  const tree = sample();
  m.duplicateSkills(tree, new Set(["left", "top"]));
  assert.deepEqual(m.findSkill(tree, "left_2").requires.map((need) => need.skill), ["root"]);
  assert.deepEqual(m.findSkill(tree, "top_2").requires.map((need) => need.skill), ["left_2", "right"]);
});

test("costs follow the number of ranks", () => {
  assert.deepEqual(m.fitCosts([1, 2, 3], 2), [1, 2]);
  assert.deepEqual(m.fitCosts([1, 2], 4), [1, 2, 2, 2]);
  assert.deepEqual(m.costCurve(10, 1.5, 3), [10, 15, 23]);
});

test("issues name what is unfinished", () => {
  const tree = sample();
  const top = m.findSkill(tree, "top");
  top.effects = [{ stat: "Villager health", op: "add", per_rank: 5 }];
  assert.deepEqual(m.findIssues(tree).filter((issue) => issue.skill === "top"), []);
  top.requires[0].rank = 3;
  const texts = m.findIssues(tree).map((issue) => issue.text);
  assert.ok(texts.includes("Root: has no effect"));
  assert.ok(texts.includes("Top: requires rank 3 of Left, which stops at 1"));
});

test("buying needs the prerequisites and the essence", () => {
  const tree = sample();
  assert.match(m.whyNotBuy(tree, {}, 100, "left"), /locked/);
  assert.match(m.whyNotBuy(tree, {}, 4, "root"), /1 more/);
  assert.equal(m.whyNotBuy(tree, { root: 1 }, 15, "root"), null);
  assert.match(m.whyNotBuy(tree, { root: 2 }, 100, "root"), /last rank/);
  assert.equal(m.spent(tree, { root: 2, left: 1 }), 16);
});

test("a skill can need all of its prerequisites or any one of them", () => {
  const tree = sample();
  const top = m.findSkill(tree, "top");
  assert.equal(m.isUnlocked(top, { left: 1 }), false);
  top.requires_mode = "any";
  assert.equal(m.isUnlocked(top, { left: 1 }), true);
});

test("a rank others rely on can't be given back", () => {
  const tree = sample();
  assert.match(m.whyNotRefund(tree, { root: 1, left: 1 }, "root"), /Left depends/);
  assert.equal(m.whyNotRefund(tree, { root: 2, left: 1 }, "root"), null);
  assert.equal(m.whyNotRefund(tree, { root: 1, left: 1 }, "left"), null);
});
