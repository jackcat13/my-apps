//! The skill tree: reads `assets/skill_tree.json`, decides what can be bought with Dark essence,
//! and turns the ranks bought into the [`Upgrades`] a run is played with.
//!
//! The file is the design (see `tools/skill-tree/README.md` for its format): prices, ranks,
//! requirements and what each rank gives are only ever written there.

use bevy::prelude::*;
use serde::Deserialize;
use thiserror::Error;

use crate::run::GameSave;
use crate::save::SaveData;

const TREE: &str = include_str!("../assets/skill_tree.json");

/// What a skill's effect acts on, named in the file the way the design names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
pub(crate) enum Stat {
    #[serde(rename = "Villager attack")]
    VillagerAttack,
    #[serde(rename = "Fighter attack")]
    FighterAttack,
    #[serde(rename = "Villager walk speed")]
    VillagerWalkSpeed,
    #[serde(rename = "Fighter walk speed")]
    FighterWalkSpeed,
    #[serde(rename = "Mining speed")]
    MiningSpeed,
    #[serde(rename = "Harvesting speed")]
    HarvestingSpeed,
    #[serde(rename = "Logging speed")]
    LoggingSpeed,
    #[serde(rename = "Town center health")]
    TownCenterHealth,
    Barracks,
    Fighter,
    #[serde(rename = "Mining camp")]
    MiningCamp,
    #[serde(rename = "Food storage")]
    FoodStorage,
    #[serde(rename = "Lumberjack camp")]
    LumberjackCamp,
    #[serde(rename = "Middle age")]
    MiddleAge,
    #[serde(rename = "Palisade wall")]
    PalisadeWall,
}

impl Stat {
    /// How the game reads this stat. An effect using another operation would silently do
    /// nothing, so [`SkillTree::parse`] refuses it.
    const fn op(self) -> Op {
        match self {
            Self::VillagerAttack | Self::FighterAttack | Self::TownCenterHealth => Op::Add,
            Self::VillagerWalkSpeed
            | Self::FighterWalkSpeed
            | Self::MiningSpeed
            | Self::HarvestingSpeed
            | Self::LoggingSpeed => Op::Percent,
            Self::Barracks
            | Self::Fighter
            | Self::MiningCamp
            | Self::FoodStorage
            | Self::LumberjackCamp
            | Self::MiddleAge
            | Self::PalisadeWall => Op::Unlock,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Op {
    Add,
    Percent,
    Unlock,
}

#[derive(Debug, Clone, Deserialize)]
struct Effect {
    stat: Stat,
    op: Op,
    /// What each rank gives; `None` only for an unlock.
    per_rank: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum RequiresMode {
    All,
    Any,
}

/// The rank of another skill needed before a skill can be bought.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Requirement {
    pub(crate) skill: String,
    pub(crate) rank: u32,
}

/// Which part of the design a skill belongs to; it only decides its colour on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Branch {
    Economy,
    Combat,
    TownCenter,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Skill {
    /// What the save records, so it never changes once a build has shipped with it.
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) branch: Branch,
    /// Centre of the skill's card, in the editor's units, y down.
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) description: String,
    pub(crate) max_rank: u32,
    costs: Vec<u32>,
    effects: Vec<Effect>,
    requires_mode: RequiresMode,
    pub(crate) requires: Vec<Requirement>,
}

impl Skill {
    /// Dark essence the next rank costs, or `None` once every rank is bought.
    pub(crate) fn next_cost(&self, rank: u32) -> Option<u32> {
        self.costs.get(usize::try_from(rank).ok()?).copied()
    }
}

#[derive(Debug, Error)]
pub enum TreeError {
    #[error("could not read the skill tree file")]
    Decode(#[from] serde_json::Error),
    #[error("skill `{0}` appears twice")]
    Duplicate(String),
    #[error("skill `{0}` needs exactly one cost per rank")]
    Costs(String),
    #[error("skill `{0}` has an effect the game does not know how to apply")]
    Effect(String),
    #[error("skill `{skill}` requires rank {rank} of `{requires}`, which does not exist")]
    Requirement {
        skill: String,
        requires: String,
        rank: u32,
    },
}

/// Why a rank cannot be bought right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub(crate) enum BuyError {
    #[error("no such skill")]
    Unknown,
    #[error("every rank is bought")]
    Maxed,
    #[error("its requirements are not met")]
    Locked,
    #[error("not enough Dark essence")]
    TooExpensive,
}

/// The skills on offer. Empty by default, which plays a run with no upgrade at all.
#[derive(Resource, Debug, Default, Clone, Deserialize)]
pub struct SkillTree {
    pub(crate) skills: Vec<Skill>,
}

impl SkillTree {
    /// The tree this build ships with.
    pub fn load() -> Result<Self, TreeError> {
        Self::parse(TREE)
    }

    fn parse(json: &str) -> Result<Self, TreeError> {
        let tree: Self = serde_json::from_str(json)?;
        for (index, skill) in tree.skills.iter().enumerate() {
            let id = || skill.id.clone();
            if tree.skills[..index]
                .iter()
                .any(|other| other.id == skill.id)
            {
                return Err(TreeError::Duplicate(id()));
            }
            if skill.max_rank == 0 || u32::try_from(skill.costs.len()) != Ok(skill.max_rank) {
                return Err(TreeError::Costs(id()));
            }
            let applies = |effect: &Effect| {
                effect.op == effect.stat.op()
                    && effect.per_rank.is_some() == (effect.op != Op::Unlock)
            };
            if !skill.effects.iter().all(applies) {
                return Err(TreeError::Effect(id()));
            }
            for requirement in &skill.requires {
                let exists = tree.skill(&requirement.skill).is_some_and(|other| {
                    other.id != skill.id && (1..=other.max_rank).contains(&requirement.rank)
                });
                if !exists {
                    return Err(TreeError::Requirement {
                        skill: id(),
                        requires: requirement.skill.clone(),
                        rank: requirement.rank,
                    });
                }
            }
        }
        Ok(tree)
    }

    pub(crate) fn skill(&self, id: &str) -> Option<&Skill> {
        self.skills.iter().find(|skill| skill.id == id)
    }

    /// The rank bought of a skill. Capped, so a save from a build that allowed more ranks gives
    /// no more than this one does.
    pub(crate) fn rank(skill: &Skill, save: &SaveData) -> u32 {
        save.skills
            .get(&skill.id)
            .map_or(0, |rank| (*rank).min(skill.max_rank))
    }

    /// Whether one requirement is met.
    pub(crate) fn meets(&self, requirement: &Requirement, save: &SaveData) -> bool {
        self.skill(&requirement.skill)
            .is_some_and(|skill| Self::rank(skill, save) >= requirement.rank)
    }

    /// Whether a skill's requirements are met, so that it can be bought at all.
    pub(crate) fn is_open(&self, skill: &Skill, save: &SaveData) -> bool {
        let mut requires = skill.requires.iter();
        match skill.requires_mode {
            RequiresMode::All => requires.all(|requirement| self.meets(requirement, save)),
            RequiresMode::Any => {
                skill.requires.is_empty()
                    || requires.any(|requirement| self.meets(requirement, save))
            }
        }
    }

    /// What the next rank of a skill costs, if it can be bought right now.
    pub(crate) fn price(&self, id: &str, save: &SaveData) -> Result<u32, BuyError> {
        let skill = self.skill(id).ok_or(BuyError::Unknown)?;
        let cost = skill
            .next_cost(Self::rank(skill, save))
            .ok_or(BuyError::Maxed)?;
        if !self.is_open(skill, save) {
            return Err(BuyError::Locked);
        }
        if save.dark_essence < cost {
            return Err(BuyError::TooExpensive);
        }
        Ok(cost)
    }

    /// Buys the next rank of a skill, taking its cost out of the Dark essence banked.
    pub(crate) fn buy(&self, id: &str, save: &mut SaveData) -> Result<(), BuyError> {
        let cost = self.price(id, save)?;
        save.dark_essence -= cost;
        *save.skills.entry(id.to_owned()).or_default() += 1;
        Ok(())
    }

    /// Everything the ranks bought add up to.
    pub(crate) fn upgrades(&self, save: &SaveData) -> Upgrades {
        let mut upgrades = Upgrades::default();
        for skill in &self.skills {
            let rank = Self::rank(skill, save);
            if rank == 0 {
                continue;
            }
            for effect in &skill.effects {
                match effect.per_rank {
                    Some(per_rank) => {
                        #[expect(
                            clippy::cast_precision_loss,
                            reason = "a rank is a handful, far below f32's exact-integer range"
                        )]
                        let total = per_rank * rank as f32;
                        upgrades.totals.push((effect.stat, total));
                    }
                    None => upgrades.unlocks.push(effect.stat),
                }
            }
        }
        upgrades
    }
}

/// What the skills bought change in a run. Worked out when the run starts and fixed until it
/// ends: skills are only bought between runs.
#[derive(Resource, Debug, Default, Clone, PartialEq)]
pub(crate) struct Upgrades {
    totals: Vec<(Stat, f32)>,
    unlocks: Vec<Stat>,
}

impl Upgrades {
    pub(crate) fn has(&self, stat: Stat) -> bool {
        self.unlocks.contains(&stat)
    }

    /// Everything added to a stat, in the stat's own unit.
    pub(crate) fn bonus(&self, stat: Stat) -> f32 {
        self.totals
            .iter()
            .filter(|(of, _)| *of == stat)
            .map(|(_, total)| total)
            .sum()
    }

    /// What a stat counted in percent is multiplied by. Ranks add up rather than compound: two
    /// ranks of 5% make 1.10.
    pub(crate) fn factor(&self, stat: Stat) -> f32 {
        1.0 + self.bonus(stat) / 100.0
    }

    /// Upgrades a test hands out directly, without buying skills for them.
    #[cfg(test)]
    pub(crate) fn of(unlocks: &[Stat], totals: &[(Stat, f32)]) -> Self {
        Self {
            totals: totals.to_vec(),
            unlocks: unlocks.to_vec(),
        }
    }
}

/// Works out what the run about to start is played with. Runs before anything is spawned, since
/// the Town center's look and health depend on it.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
pub(crate) fn apply_skills(
    tree: Res<SkillTree>,
    save: Res<GameSave>,
    mut upgrades: ResMut<Upgrades>,
) {
    *upgrades = tree.upgrades(&save.data);
}

#[cfg(test)]
mod tests {
    use super::{BuyError, SkillTree, Stat, TREE, TreeError, Upgrades};
    use crate::save::SaveData;

    fn tree() -> SkillTree {
        SkillTree::load().expect("the shipped tree is valid")
    }

    fn save(dark_essence: u32, skills: &[(&str, u32)]) -> SaveData {
        SaveData {
            dark_essence,
            skills: skills
                .iter()
                .map(|(id, rank)| ((*id).to_owned(), *rank))
                .collect(),
        }
    }

    #[test]
    fn a_new_player_can_buy_only_skills_without_requirements() {
        let tree = tree();
        let save = save(u32::MAX, &[]);

        let open: Vec<_> = tree
            .skills
            .iter()
            .filter(|skill| tree.price(&skill.id, &save).is_ok())
            .map(|skill| skill.id.as_str())
            .collect();

        assert!(open.contains(&"villager_attack_1"));
        assert!(open.contains(&"unlock_mining_camps"));
        assert!(!open.contains(&"unlock_barracks"));
        assert!(!open.contains(&"unlock_middle_age"));
    }

    #[test]
    fn buying_a_rank_takes_its_own_price_and_the_next_one_costs_more() {
        let tree = tree();
        let mut save = save(60, &[]);

        assert_eq!(tree.buy("villager_attack_1", &mut save), Ok(()));
        assert_eq!(save.dark_essence, 55);
        assert_eq!(tree.buy("villager_attack_1", &mut save), Ok(()));
        assert_eq!(save.dark_essence, 5);
        assert_eq!(
            tree.buy("villager_attack_1", &mut save),
            Err(BuyError::TooExpensive)
        );
        assert_eq!(save.dark_essence, 5);
        assert_eq!(save.skills["villager_attack_1"], 2);
    }

    #[test]
    fn a_skill_stops_selling_once_every_rank_is_bought() {
        let tree = tree();
        let mut save = save(1000, &[("unlock_mining_camps", 1)]);

        assert_eq!(
            tree.buy("unlock_mining_camps", &mut save),
            Err(BuyError::Maxed)
        );
        assert_eq!(save.dark_essence, 1000);
    }

    #[test]
    fn a_requirement_asks_for_its_rank_not_just_the_skill() {
        let tree = tree();

        let short = save(1000, &[("villager_attack_1", 3)]);
        let enough = save(1000, &[("villager_attack_1", 4)]);

        assert_eq!(
            tree.price("all_units_speed_5", &short),
            Err(BuyError::Locked)
        );
        assert_eq!(tree.price("all_units_speed_5", &enough), Ok(500));
    }

    #[test]
    fn middle_age_needs_every_one_of_its_requirements() {
        let tree = tree();
        let mut save = save(
            500,
            &[
                ("unlock_barracks", 1),
                ("unlock_mining_camps", 1),
                ("unlock_food_storage", 1),
            ],
        );

        assert_eq!(
            tree.price("unlock_middle_age", &save),
            Err(BuyError::Locked)
        );
        save.skills.insert("unlock_lumberjack_camp".to_owned(), 1);
        assert_eq!(tree.price("unlock_middle_age", &save), Ok(500));
    }

    #[test]
    fn ranks_add_up_without_compounding() {
        let upgrades = tree().upgrades(&save(
            0,
            &[
                ("villager_attack_1", 3),
                ("fighter_attack_2", 2),
                ("mining_speed_5", 2),
            ],
        ));

        assert_eq!(upgrades.bonus(Stat::VillagerAttack), 3.0);
        assert_eq!(upgrades.bonus(Stat::FighterAttack), 4.0);
        assert!((upgrades.factor(Stat::MiningSpeed) - 1.1).abs() < 1e-6);
        assert_eq!(upgrades.factor(Stat::LoggingSpeed), 1.0);
    }

    /// Every stat the game reads has to be reachable by buying the shipped tree, and buying all
    /// of it has to be possible: that is what "every skill works" rests on.
    #[test]
    fn the_whole_tree_can_be_bought_and_gives_every_stat() {
        let tree = tree();
        let mut save = save(u32::MAX, &[]);
        while let Some(id) = tree
            .skills
            .iter()
            .map(|skill| &skill.id)
            .find(|id| tree.price(id, &save).is_ok())
        {
            tree.buy(id, &mut save).expect("it was just on sale");
        }

        let upgrades = tree.upgrades(&save);

        for skill in &tree.skills {
            assert_eq!(
                SkillTree::rank(skill, &save),
                skill.max_rank,
                "{}",
                skill.id
            );
        }
        for stat in [
            Stat::Barracks,
            Stat::Fighter,
            Stat::MiningCamp,
            Stat::FoodStorage,
            Stat::LumberjackCamp,
            Stat::MiddleAge,
            Stat::PalisadeWall,
        ] {
            assert!(upgrades.has(stat), "{stat:?}");
        }
        assert_eq!(upgrades.bonus(Stat::VillagerAttack), 4.0);
        assert_eq!(upgrades.bonus(Stat::FighterAttack), 10.0);
        assert_eq!(upgrades.bonus(Stat::TownCenterHealth), 200.0);
        for stat in [
            Stat::VillagerWalkSpeed,
            Stat::FighterWalkSpeed,
            Stat::MiningSpeed,
            Stat::HarvestingSpeed,
            Stat::LoggingSpeed,
        ] {
            assert!((upgrades.factor(stat) - 1.1).abs() < 1e-6, "{stat:?}");
        }
    }

    #[test]
    fn a_save_naming_a_skill_that_is_gone_or_too_many_ranks_still_plays() {
        let upgrades = tree().upgrades(&save(0, &[("long_gone", 3), ("villager_attack_1", 99)]));

        assert_eq!(upgrades.bonus(Stat::VillagerAttack), 4.0);
        assert_eq!(tree().upgrades(&SaveData::default()), Upgrades::default());
    }

    #[test]
    fn a_tree_the_game_could_not_honour_is_refused() {
        let broken = |from: &str, to: &str| {
            assert!(TREE.contains(from), "{from}");
            SkillTree::parse(&TREE.replacen(from, to, 1))
        };

        assert!(matches!(
            broken("\"Villager attack\"", "\"Villager charm\""),
            Err(TreeError::Decode(_))
        ));
        assert!(matches!(
            broken("\"op\": \"add\"", "\"op\": \"percent\""),
            Err(TreeError::Effect(_))
        ));
        assert!(matches!(
            broken("\"max_rank\": 4", "\"max_rank\": 3"),
            Err(TreeError::Costs(_))
        ));
        assert!(matches!(
            broken("\"skill\": \"villager_attack_1\"", "\"skill\": \"nobody\""),
            Err(TreeError::Requirement { .. })
        ));
        assert!(matches!(
            broken(
                "\"id\": \"unlock_barracks\"",
                "\"id\": \"villager_attack_1\""
            ),
            Err(TreeError::Duplicate(_))
        ));
    }
}
