//! Every rough number behind the skill tree's units, buildings and monsters, in one place so they
//! are easy to change after playing. What a skill costs and gives is not here but in
//! `assets/skill_tree.json`; what the first age had before the tree stays with its own code
//! (`economy.rs`, `run.rs`).
//!
//! `docs/design.md` says why each number was picked.

use core::time::Duration;

use crate::economy::Cost;
use crate::economy::ResourceKind::{Food, Wood};

// --- Fighters ---

pub(crate) const FIGHTER_HEALTH: f32 = 50.0;
pub(crate) const FIGHTER_DAMAGE: f32 = 4.0;
/// From one of a fighter's blows to the next.
pub(crate) const FIGHTER_SWING_SECS: f32 = 1.0;
pub(crate) const FIGHTER_COST: &Cost = &[(Food, 80), (Wood, 40)];
pub(crate) const FIGHTER_TRAIN_TIME: Duration = Duration::from_secs(20);
/// An idle fighter goes for any monster this close, in metres, without being told to.
pub(crate) const FIGHTER_GUARD_M: f32 = 8.0;

// --- Buildings ---

/// What a building costs and stands up to.
#[derive(Debug, Clone, Copy)]
pub(crate) struct StructureStats {
    pub(crate) cost: &'static Cost,
    pub(crate) health: f32,
    /// How long one villager takes to build it, in seconds; several share the work.
    pub(crate) build_secs: f32,
    /// Its square base, in cells (metres) a side.
    pub(crate) cells: i32,
    /// How many metres of detour a monster would rather walk than break through it, for each
    /// cell of it in the way.
    pub(crate) detour_m: u32,
}

/// Monsters go for a camp or barracks only when there is no other way at all: no walk on the map
/// is anywhere near this long.
const LAST_RESORT_M: u32 = 100_000;

pub(crate) const CAMP: StructureStats = StructureStats {
    cost: &[(Wood, 100)],
    health: 150.0,
    build_secs: 20.0,
    cells: 2,
    detour_m: LAST_RESORT_M,
};
pub(crate) const BARRACKS: StructureStats = StructureStats {
    cost: &[(Wood, 250)],
    health: 300.0,
    build_secs: 40.0,
    cells: 3,
    detour_m: LAST_RESORT_M,
};
/// One 1 m section.
pub(crate) const PALISADE: StructureStats = StructureStats {
    cost: &[(Wood, 5)],
    health: 100.0,
    build_secs: 3.0,
    cells: 1,
    detour_m: 15,
};

// --- Monsters ---

/// What a monster is made of. Every monster lands one blow a second, so damage is also damage a
/// second.
#[derive(Debug, Clone, Copy)]
pub(crate) struct MonsterStats {
    pub(crate) health: f32,
    /// Metres per second.
    pub(crate) speed: f32,
    /// To a villager or fighter.
    pub(crate) unit_damage: f32,
    /// To the Town center and anything else built.
    pub(crate) building_damage: f32,
    /// Dark essence for bringing it down.
    pub(crate) essence: u32,
    /// The round space it takes up on the ground, in metres: at most half of `crowd.rs`'s
    /// buckets. A boss's is massive (`docs/design.md`).
    pub(crate) radius: f32,
    /// How far from a wall it stands to strike it, in metres: more than its radius, as nothing
    /// gets closer to a wall than that.
    pub(crate) reach: f32,
}

impl MonsterStats {
    /// How much wider its body is than a brute's, in metres from its middle. Blows between it and
    /// a unit are measured from middle to middle, for bodies up to a brute's: a boss's, whose
    /// middle nobody can get near, reach this much further both ways.
    pub(crate) fn extra_width(&self) -> f32 {
        (self.radius - BRUTE.radius).max(0.0)
    }
}

/// The grunt's walk clip plants each foot for 0.44 s of its 0.8 s cycle while the body travels
/// 0.54 m over it (`STANCE` and `STRIDE` in `tools/art-rig/eot/assets/grunt.py`), so moving at
/// this pace keeps its feet from sliding on the ground.
pub(crate) const GRUNT_WALK_SPEED_M: f32 = 2.0 * 0.27 / (0.55 * 0.8);

pub(crate) const GRUNT: MonsterStats = MonsterStats {
    health: 20.0,
    speed: GRUNT_WALK_SPEED_M,
    unit_damage: 3.0,
    building_damage: 10.0,
    essence: 1,
    // Its hunched shoulders are about 0.5 m across, its claws reaching a little past them.
    radius: 0.35,
    // Enough for the attack clip's lunge to meet what stands on the platform.
    reach: 0.4,
};
pub(crate) const BRUTE: MonsterStats = MonsterStats {
    health: 100.0,
    speed: 0.8,
    unit_damage: 6.0,
    building_damage: 30.0,
    essence: 5,
    radius: 0.5,
    reach: 0.6,
};
pub(crate) const SCAVENGER: MonsterStats = MonsterStats {
    health: 1500.0,
    speed: GRUNT_WALK_SPEED_M,
    unit_damage: 50.0,
    building_damage: 50.0,
    essence: 250,
    radius: 1.2,
    reach: 1.8,
};

/// What a grunt's health grows by for each minute of the run before it appears, as a share of its
/// base. Fixed once it is on the map.
pub(crate) const GRUNT_GROWTH_PER_MINUTE: f32 = 0.2;
/// In Middle age, every this many monsters one is a brute.
pub(crate) const BRUTE_EVERY: u32 = 10;
/// When the Scavenger appears at the edge of the map, once per Middle age run.
pub(crate) const SCAVENGER_ARRIVAL: Duration = Duration::from_mins(8);
/// A monster gives up on whoever hit it first once that unit is this far away, in metres,
/// plus [`MonsterStats::extra_width`].
pub(crate) const PURSUIT_M: f32 = 3.0;
/// How close, in metres, a monster has to be to a villager or fighter to hit it: as close as they
/// have to be to hit it back. Plus [`MonsterStats::extra_width`].
pub(crate) const MONSTER_UNIT_REACH_M: f32 = 1.5;
