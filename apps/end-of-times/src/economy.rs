//! Gathering and spending: villagers, what they gather, and the stock it goes into.
//!
//! A run starts with three villagers beside the Town center and a map strewn with trees and ore
//! nodes (`map.rs`). A villager sent to a tree or an ore node walks up to it, gathers until it
//! carries [`CARRY_CAPACITY`], walks the load to the nearest place that takes it (the Town center,
//! or a camp: `buildings.rs`) and drops it into the [`Stock`], then goes back for more. A tree or
//! node that runs out disappears, and its villager moves on to the nearest one of the same kind.
//! Farms are built by villagers for wood and worked by one farmer at a time, who stands on the
//! plot. Every unit of food taken wears the farm down, and it disappears once it has given
//! [`FARM_FOOD`]. The Town center trains more villagers for food.
//!
//! Villagers and fighters are both [`Unit`]s, told apart by their [`Role`]. A unit sent at a
//! monster chases it and, once in reach, hits it once a swing ([`Role::damage`]), which turns the
//! monster on it. When its monster falls (`monsters.rs`), it takes on the nearest other one close
//! by, or else stands idle. Idle fighters go for monsters that come close by themselves.
//!
//! Orders come in as messages ([`Order`], [`TrainVillager`], [`PlaceFarm`]), so the mouse
//! controls (`control.rs`) and the tests drive units the same way.

use core::time::Duration;
use std::collections::{HashMap, VecDeque};
use std::time::{SystemTime, UNIX_EPOCH};

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::balance::{FIGHTER_DAMAGE, FIGHTER_GUARD_M, FIGHTER_SWING_SECS};
use crate::buildings::Building;
use crate::crowd::{Body, Crowd, Walker};
use crate::iso::{GroundPosition, LiesFlat, square_distance};
use crate::map::{self, Deposit, SplitMix64};
use crate::monsters::Enemy;
use crate::nav::{self, Footprint, Goal, NavGrid, Side, building_footprint, cell_centre, cell_of};
use crate::run::{AppState, BUILDING_FOOTPRINT_HALF_M, Fallen, Health, Simulation};
use crate::skills::{Stat, Upgrades};

/// Everything a run can stock up on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ResourceKind {
    Food,
    Wood,
    Stone,
    Coal,
    Copper,
    Iron,
    Gold,
}

impl ResourceKind {
    pub(crate) const ALL: [Self; 7] = [
        Self::Food,
        Self::Wood,
        Self::Stone,
        Self::Coal,
        Self::Copper,
        Self::Iron,
        Self::Gold,
    ];

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Food => "Food",
            Self::Wood => "Wood",
            Self::Stone => "Stone",
            Self::Coal => "Coal",
            Self::Copper => "Copper",
            Self::Iron => "Iron",
            Self::Gold => "Gold",
        }
    }

    const fn slot(self) -> usize {
        match self {
            Self::Food => 0,
            Self::Wood => 1,
            Self::Stone => 2,
            Self::Coal => 3,
            Self::Copper => 4,
            Self::Iron => 5,
            Self::Gold => 6,
        }
    }

    /// How much one tree or ore node holds. A farm gives [`FARM_FOOD`].
    pub(crate) const fn per_node(self) -> u32 {
        match self {
            Self::Food => 0,
            Self::Wood => 60,
            Self::Stone | Self::Coal => 150,
            Self::Copper | Self::Iron => 120,
            Self::Gold => 100,
        }
    }

    /// Units a villager gathers per second.
    pub(crate) const fn gather_rate(self) -> f32 {
        match self {
            Self::Food | Self::Coal => 0.5,
            Self::Wood => 0.6,
            Self::Stone | Self::Copper => 0.45,
            Self::Iron => 0.4,
            Self::Gold => 0.35,
        }
    }
}

impl ResourceKind {
    /// The skill effect that makes gathering it faster.
    const fn sped_up_by(self) -> Stat {
        match self {
            Self::Food => Stat::HarvestingSpeed,
            Self::Wood => Stat::LoggingSpeed,
            Self::Stone | Self::Coal | Self::Copper | Self::Iron | Self::Gold => Stat::MiningSpeed,
        }
    }
}

/// A price: what is taken from the [`Stock`].
pub(crate) type Cost = [(ResourceKind, u32)];

pub(crate) const VILLAGER_COST: [(ResourceKind, u32); 1] = [(ResourceKind::Food, 50)];
pub(crate) const FARM_COST: [(ResourceKind, u32); 1] = [(ResourceKind::Wood, 60)];
/// How much a villager carries back to the Town center at a time.
pub(crate) const CARRY_CAPACITY: u32 = 10;
pub(crate) const TRAIN_TIME: Duration = Duration::from_secs(20);
/// Most villagers waiting to be trained at once.
pub(crate) const MAX_TRAINING_QUEUE: u32 = 5;
/// How long one villager takes to build a farm, in seconds.
const FARM_BUILD_SECS: f32 = 15.0;
pub(crate) const VILLAGER_HEALTH: Health = Health::full(25.0);
/// A built farm's health, which a construction site gains as it is built: [`Farm::health`].
const FARM_MAX_HEALTH: f32 = 100.0;
/// How much food a farm gives before it is worn out: ten minutes of one farmer's work, without
/// the walks to unload.
const FARM_FOOD: u16 = 300;
/// A farm is this many cells each way.
pub(crate) const FARM_CELLS: i32 = 3;
/// From a farm's centre to its corners, in metres: half the diagonal of its [`FARM_CELLS`] cells.
const FARM_REACH_M: f32 = 1.5 * core::f32::consts::SQRT_2;
/// No farm cell's centre may lie closer to the building's centre than this
/// ([`square_distance`], metres), keeping a ring of open ground round the walls where grunts
/// walk straight in (`monsters.rs`).
const FARM_KEEPOUT_M: f32 = BUILDING_FOOTPRINT_HALF_M + 3.0;
/// Metres per second. The villager's walk clip plants each foot for half its 0.8 s cycle while
/// the body travels 0.6 m (`STRIDE` and `CYCLE` in `tools/art-rig/eot/assets/villager.py`), so at
/// this pace its feet don't slide.
pub(crate) const VILLAGER_WALK_SPEED_M: f32 = 2.0 * 0.6 / 0.8;
const STARTING_VILLAGERS: usize = 3;
/// Where new villagers step out: in front of the building's open square, toward the camera.
const MUSTER_POINT: Vec2 = Vec2::new(0.0, 4.5);
/// How far from a spent tree or node a villager looks for another of the same kind, in metres.
const RETARGET_REACH_M: f32 = 12.0;
/// The round space a villager takes up on the ground, in metres: its shoulders are 0.4 m apart
/// (`tools/art-rig/eot/assets/villager.py`), its arms just outside them.
const VILLAGER_BODY_RADIUS_M: f32 = 0.3;
/// A villager held back by others (`crowd.rs`) within this many metres of where its route ends has
/// got as close as the crowd lets it, and stops there instead of shoving at them for ever.
const CROWDED_ARRIVAL_M: f32 = 1.0;
/// What one villager's blow takes off a grunt's health.
pub(crate) const VILLAGER_HIT_DAMAGE: f32 = 1.0;
/// Seconds between a fighting villager's blows: one swing of its work clip (6 frames at 9 fps,
/// checked by a `world.rs` test), which it plays as it fights.
pub(crate) const VILLAGER_SWING_SECS: f32 = 6.0 / 9.0;
/// How close a villager must stand to a grunt to hit it, in metres between their feet. Long
/// enough to reach a grunt striking the Town center from the nearest free cell: the grunt
/// stands over the cells the walls block (`monsters.rs`), up to about 1.1 m from that cell's centre.
const VILLAGER_REACH_M: f32 = 1.5;
/// Grunts never stop for villagers, so a fighter in reach keeps pace with its grunt while it
/// swings, walking straight at it once it is further off than this, in metres.
const VILLAGER_HOLD_M: f32 = 0.75;
/// How far a chased grunt may get from the end of its chaser's route, in metres, before the
/// chaser finds a new way to it. Finding one each frame would run A* every frame per fighter.
const CHASE_SLACK_M: f32 = 1.0;
/// How far from a fallen grunt its villager looks for another to fight, in metres.
const FIGHT_REACH_M: f32 = 8.0;

/// What a run has gathered and not yet spent.
#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub(crate) struct Stock([u32; 7]);

impl Default for Stock {
    /// What every run starts with.
    fn default() -> Self {
        let mut stock = Self([0; 7]);
        stock.add(ResourceKind::Food, 200);
        stock.add(ResourceKind::Wood, 150);
        stock
    }
}

impl Stock {
    /// Holds `amount` of everything, for tests that aren't about paying.
    #[cfg(test)]
    pub(crate) fn fill(&mut self, amount: u32) {
        self.0 = [amount; 7];
    }

    pub(crate) const fn get(&self, kind: ResourceKind) -> u32 {
        self.0[kind.slot()]
    }

    fn add(&mut self, kind: ResourceKind, amount: u32) {
        let slot = &mut self.0[kind.slot()];
        *slot = slot.saturating_add(amount);
    }

    pub(crate) fn can_afford(&self, cost: &Cost) -> bool {
        cost.iter().all(|&(kind, amount)| self.get(kind) >= amount)
    }

    /// Takes `cost` out, or nothing if there isn't enough of all of it.
    pub(crate) fn spend(&mut self, cost: &Cost) -> bool {
        if !self.can_afford(cost) {
            return false;
        }
        for &(kind, amount) in cost {
            self.0[kind.slot()] -= amount;
        }
        true
    }
}

/// How this run's map is laid out. Tests pick [`Terrain::Bare`] or a seed; a real run gets a new
/// random seed each time.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Terrain {
    #[default]
    Random,
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "tests pin a map down with a seed")
    )]
    Seeded(u64),
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "tests that need no map use bare ground")
    )]
    Bare,
}

/// A tree or an ore node: something a villager gathers until it runs out.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ResourceNode {
    pub(crate) kind: ResourceKind,
    pub(crate) remaining: u32,
}

impl ResourceNode {
    /// What it still holds, out of what it started with, read as its health: a half-felled tree
    /// is a damaged one.
    #[expect(
        clippy::cast_precision_loss,
        reason = "a node holds at most a few hundred units, exact in an f32"
    )]
    pub(crate) fn health(self) -> Health {
        Health {
            current: self.remaining as f32,
            max: self.kind.per_node() as f32,
        }
    }
}

/// A farm: a construction site until villagers have built it, then a field that gives
/// [`FARM_FOOD`], wearing down as it does.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq)]
#[require(LiesFlat { reach_m: FARM_REACH_M })]
pub(crate) struct Farm {
    /// From 0 when laid out to 1 when built.
    pub(crate) progress: f32,
    /// Food gathered from it so far.
    pub(crate) reaped: u16,
}

impl Farm {
    pub(crate) fn is_built(self) -> bool {
        self.progress >= 1.0
    }

    /// Its health, gained as it is built, the way a construction site's is in real-time strategy
    /// games: one point when laid out, all of it once built. Gathering then takes it away again,
    /// down to nothing once the farm has given all its food.
    pub(crate) fn health(self) -> Health {
        let worn = f32::from(self.reaped) / f32::from(FARM_FOOD);
        Health {
            current: (FARM_MAX_HEALTH * (self.progress - worn)).max(1.0),
            max: FARM_MAX_HEALTH,
        }
    }

    fn is_worn_out(self) -> bool {
        self.reaped >= FARM_FOOD
    }
}

/// What a villager carries back to where it unloads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Load {
    pub(crate) kind: ResourceKind,
    pub(crate) amount: u32,
}

/// Which way a gathering villager is going.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Leg {
    /// Walking out to what it gathers.
    Out,
    /// Gathering, standing beside it, or on it if it is a farm.
    Work,
    /// Carrying a load back to the Town center or a camp.
    Back,
}

/// What a unit is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub(crate) enum Role {
    /// Works, and fights only when told to.
    #[default]
    Villager,
    /// Fights, on its own when a monster comes close, and never works.
    Fighter,
}

impl Role {
    #[cfg(test)]
    pub(crate) const ALL: [Self; 2] = [Self::Villager, Self::Fighter];

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Villager => "Villager",
            Self::Fighter => "Fighter",
        }
    }

    /// What one blow takes off a monster's health, with the skills bought.
    pub(crate) fn damage(self, upgrades: &Upgrades) -> f32 {
        match self {
            Self::Villager => VILLAGER_HIT_DAMAGE + upgrades.bonus(Stat::VillagerAttack),
            Self::Fighter => FIGHTER_DAMAGE + upgrades.bonus(Stat::FighterAttack),
        }
    }

    /// Seconds from one blow to the next.
    pub(crate) const fn swing_secs(self) -> f32 {
        match self {
            Self::Villager => VILLAGER_SWING_SECS,
            Self::Fighter => FIGHTER_SWING_SECS,
        }
    }

    /// How much faster than [`VILLAGER_WALK_SPEED_M`] it walks, with the skills bought.
    pub(crate) fn pace(self, upgrades: &Upgrades) -> f32 {
        upgrades.factor(match self {
            Self::Villager => Stat::VillagerWalkSpeed,
            Self::Fighter => Stat::FighterWalkSpeed,
        })
    }
}

/// What a unit was told to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Task {
    Idle,
    /// Walking somewhere, then idling there.
    Walk,
    /// Gathering from a tree, an ore node or a built farm, back and forth until it runs out.
    Gather {
        target: Entity,
        kind: ResourceKind,
        leg: Leg,
    },
    /// Building a farm or anything else. What comes next follows from what it built: it works a
    /// farm, gathers for a camp, and goes on to the next site close by.
    Build {
        site: Entity,
    },
    /// Chasing a monster and hitting it until it falls.
    Attack {
        enemy: Entity,
    },
}

/// One of the player's people: walks, gathers, carries, builds and fights, as its [`Role`] lets
/// it and it is told.
#[derive(Component, Debug, Clone, PartialEq)]
#[require(Route, Facing, Health = VILLAGER_HEALTH)]
pub(crate) struct Unit {
    pub(crate) role: Role,
    pub(crate) task: Task,
    pub(crate) carrying: Option<Load>,
    /// Gathered, built or fought this frame, for the art to swing its tool.
    pub(crate) working: bool,
    /// Gathering done but not yet a whole unit, or, fighting, seconds into the swing.
    progress: f32,
}

impl Default for Unit {
    fn default() -> Self {
        Self {
            role: Role::default(),
            task: Task::Idle,
            carrying: None,
            working: false,
            progress: 0.0,
        }
    }
}

/// What a villager looks to be doing, for the art.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Activity {
    Idle,
    Walk,
    Work,
    /// Tilling a farm: work of its own kind, with its own tool.
    Farm,
    Carry,
}

impl Unit {
    /// A fighter keeping pace with its grunt swings as it goes, so working comes before walking.
    pub(crate) fn activity(&self, route: &Route) -> Activity {
        if self.working {
            match self.task {
                Task::Gather {
                    kind: ResourceKind::Food,
                    ..
                } => Activity::Farm,
                _ => Activity::Work,
            }
        } else if !route.0.is_empty() {
            if self.carrying.is_some_and(|load| load.amount > 0) {
                Activity::Carry
            } else {
                Activity::Walk
            }
        } else {
            Activity::Idle
        }
    }

    /// Sets about `task`. A load of something else is dropped, as it can't be carried along.
    pub(crate) fn take_up(&mut self, task: Task) {
        if let Task::Gather { kind, .. } = task
            && self.carrying.is_some_and(|load| load.kind != kind)
        {
            self.carrying = None;
        }
        if matches!(task, Task::Build { .. }) {
            self.carrying = None;
        }
        self.task = task;
        self.progress = 0.0;
    }
}

/// The ground points a villager still has to walk through, in order.
#[derive(Component, Debug, Clone, Default, PartialEq)]
pub(crate) struct Route(pub(crate) VecDeque<Vec2>);

/// Which way a unit faces, as a ground direction (`u`, `v`).
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub(crate) struct Facing(pub(crate) Vec2);

impl Default for Facing {
    /// Toward the camera.
    fn default() -> Self {
        Self(Vec2::Y)
    }
}

/// Where a group of villagers is sent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Target {
    /// Walk there (spread out round it) and wait.
    Ground(Vec2),
    /// Gather from a tree, ore node or farm, build a farm that isn't finished, or fight a grunt.
    Thing(Entity),
}

/// Sends some villagers somewhere.
#[derive(Message, Debug, Clone, PartialEq)]
pub(crate) struct Order {
    pub(crate) villagers: Vec<Entity>,
    pub(crate) target: Target,
}

/// Queues a villager at the Town center, if the stock can pay for it.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TrainVillager;

/// Lays out a farm with its corner cell at `min`, if it fits and the stock can pay for it, and
/// sends `builders` to build it.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub(crate) struct PlaceFarm {
    pub(crate) min: IVec2,
    pub(crate) builders: Vec<Entity>,
}

/// Units paid for and waiting to be trained, the first one in progress. The resource is the Town
/// center's, for villagers; each barracks has its own (`buildings.rs`).
#[derive(Resource, Debug)]
pub(crate) struct Training {
    pub(crate) queued: u32,
    timer: Timer,
}

impl Default for Training {
    fn default() -> Self {
        Self::lasting(TRAIN_TIME)
    }
}

impl Training {
    /// An empty queue where each unit takes `time`.
    pub(crate) fn lasting(time: Duration) -> Self {
        Self {
            queued: 0,
            timer: Timer::new(time, TimerMode::Once),
        }
    }

    /// Lets `delta` go by; `true` when that finishes the unit in progress, which leaves the
    /// queue.
    pub(crate) fn finishes_one(&mut self, delta: Duration) -> bool {
        if self.queued == 0 {
            return false;
        }
        self.timer.tick(delta);
        if !self.timer.is_finished() {
            return false;
        }
        self.queued -= 1;
        self.timer.reset();
        true
    }

    /// How far the unit in training is, from 0 to 1.
    pub(crate) fn progress(&self) -> f32 {
        self.timer.fraction()
    }
}

/// Owns gathering, farms, training and the stock. Added by `run::RunPlugin`.
#[derive(Debug, Default)]
pub(crate) struct EconomyPlugin;

impl Plugin for EconomyPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<Order>()
            .add_message::<TrainVillager>()
            .add_message::<PlaceFarm>()
            .init_resource::<Stock>()
            .init_resource::<Training>()
            .init_resource::<Terrain>()
            .add_systems(
                OnEnter(AppState::InRun),
                (reset_economy, lay_out_map, spawn_starting_villagers).chain(),
            )
            .add_systems(
                Update,
                (
                    fell_slain_units,
                    queue_training,
                    train_villagers,
                    place_farms,
                    give_orders,
                    walk_villagers,
                    work_villagers,
                )
                    .chain()
                    .in_set(Simulation)
                    .run_if(in_state(AppState::InRun)),
            );
    }
}

fn reset_economy(mut stock: ResMut<Stock>, mut training: ResMut<Training>) {
    *stock = Stock::default();
    *training = Training::default();
}

/// A tree or ore node standing on its cell.
pub(crate) fn deposit(deposit: Deposit) -> impl Bundle {
    (
        ResourceNode {
            kind: deposit.kind,
            remaining: deposit.kind.per_node(),
        },
        Footprint::cell(deposit.cell),
        GroundPosition(cell_centre(deposit.cell)),
        DespawnOnExit(AppState::InRun),
    )
}

/// A villager standing at `ground`, idle.
pub(crate) fn villager(ground: Vec2) -> impl Bundle {
    (
        Unit::default(),
        Body::new(VILLAGER_BODY_RADIUS_M),
        GroundPosition(ground),
        DespawnOnExit(AppState::InRun),
    )
}

/// A fighter standing at `ground`, on guard.
pub(crate) fn fighter(ground: Vec2, health: Health) -> impl Bundle {
    (
        Unit {
            role: Role::Fighter,
            ..default()
        },
        health,
        Body::new(VILLAGER_BODY_RADIUS_M),
        GroundPosition(ground),
        DespawnOnExit(AppState::InRun),
    )
}

/// A seed no two runs share in practice: the clock, well mixed.
fn fresh_seed() -> u64 {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            since.as_secs().rotate_left(32) ^ u64::from(since.subsec_nanos())
        });
    SplitMix64::new(now).next_u64()
}

/// Clears the map down to the Town center, then scatters this run's trees and ore over it.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn lay_out_map(mut commands: Commands, terrain: Res<Terrain>, mut grid: ResMut<NavGrid>) {
    grid.clear();
    grid.block(building_footprint());
    let deposits = match *terrain {
        Terrain::Random => {
            let seed = fresh_seed();
            tracing::info!(seed, "laying out the map");
            map::generate(seed)
        }
        Terrain::Seeded(seed) => map::generate(seed),
        Terrain::Bare => Vec::new(),
    };
    for found in deposits {
        grid.block(Footprint::cell(found.cell));
        commands.spawn(deposit(found));
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn spawn_starting_villagers(mut commands: Commands, grid: Res<NavGrid>) {
    for cell in grid.free_cells_around(cell_of(MUSTER_POINT), STARTING_VILLAGERS) {
        commands.spawn(villager(cell_centre(cell)));
    }
}

fn queue_training(
    mut requests: MessageReader<TrainVillager>,
    mut stock: ResMut<Stock>,
    mut training: ResMut<Training>,
) {
    for TrainVillager in requests.read() {
        if training.queued < MAX_TRAINING_QUEUE && stock.spend(&VILLAGER_COST) {
            training.queued += 1;
        }
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn train_villagers(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<NavGrid>,
    mut training: ResMut<Training>,
) {
    if !training.finishes_one(time.delta()) {
        return;
    }
    let cell = grid
        .nearest_free(cell_of(MUSTER_POINT), 8)
        .unwrap_or_else(|| cell_of(MUSTER_POINT));
    commands.spawn(villager(cell_centre(cell)));
}

/// Whether a farm or building can be laid out on `footprint`: on free ground, clear of the building's walls
/// and of the `farms` already laid out. Farms are flat, so they don't block the [`NavGrid`]:
/// they have to be looked for on their own.
pub(crate) fn site_fits(
    grid: &NavGrid,
    farms: impl IntoIterator<Item = Footprint>,
    footprint: Footprint,
) -> bool {
    grid.fits(footprint)
        && footprint
            .cells()
            .all(|cell| square_distance(cell_centre(cell)) >= FARM_KEEPOUT_M)
        && farms.into_iter().all(|farm| !farm.overlaps(footprint))
}

/// Hands out the cells round something to the villagers sent to work beside it.
pub(crate) struct Spots<'a> {
    grid: &'a NavGrid,
    crowd: &'a Crowd,
    /// Cells already given to a villager sent along with this one.
    claimed: Vec<IVec2>,
}

impl<'a> Spots<'a> {
    pub(crate) const fn new(grid: &'a NavGrid, crowd: &'a Crowd) -> Self {
        Self {
            grid,
            crowd,
            claimed: Vec::new(),
        }
    }

    /// Sends villager `entity`, at `from`, to the nearest cell round `footprint` that is clear
    /// ground, that nobody else stands on and that no one sent along with it was given, so
    /// villagers sent to one tree spread round it instead of queueing for the same spot. With
    /// every cell round it taken, it makes for the nearest anyway. `false` if it can't get there.
    pub(crate) fn walk_beside(
        &mut self,
        entity: Entity,
        from: Vec2,
        footprint: Footprint,
        route: &mut Route,
    ) -> bool {
        if footprint.touches(cell_of(from)) {
            route.0.clear();
            return true;
        }
        let spot = footprint
            .ring()
            .filter(|&cell| {
                self.grid.is_free(cell)
                    && !self.claimed.contains(&cell)
                    && !self.crowd.taken(cell, entity)
            })
            .min_by(|&a, &b| {
                cell_centre(a)
                    .distance(from)
                    .total_cmp(&cell_centre(b).distance(from))
            });
        let goal = spot.map_or(Goal::Beside(footprint), |cell| {
            self.claimed.push(cell);
            Goal::Cell(cell)
        });
        walk_to(self.grid, from, goal, route)
    }

    /// Sends villager `entity`, at `from`, onto the farm at `plot`: to the cell nearest its middle
    /// that nobody else stands on or was given. `false` if it can't get there.
    fn walk_onto(
        &mut self,
        entity: Entity,
        from: Vec2,
        plot: Footprint,
        route: &mut Route,
    ) -> bool {
        let middle = plot.centre();
        let spot = plot
            .cells()
            .filter(|&cell| {
                self.grid.is_free(cell)
                    && !self.claimed.contains(&cell)
                    && !self.crowd.taken(cell, entity)
            })
            .min_by(|&a, &b| {
                cell_centre(a)
                    .distance(middle)
                    .total_cmp(&cell_centre(b).distance(middle))
            })
            .unwrap_or_else(|| cell_of(middle));
        self.claimed.push(spot);
        walk_to(self.grid, from, Goal::Cell(spot), route)
    }
}

/// Sets `route` to walk from `from` to `goal`. False if there is no way there.
pub(crate) fn walk_to(grid: &NavGrid, from: Vec2, goal: Goal, route: &mut Route) -> bool {
    // Standing in the middle of what was just laid out round it: straight out of it first.
    let start = cell_of(from);
    if !grid.is_free(start)
        && let Some(out) = grid.nearest_free(start, 8)
        && (out - start).abs().max_element() > 1
    {
        let out = cell_centre(out);
        let onward = nav::find_path(grid, out, goal).unwrap_or_default();
        route.0 = core::iter::once(out).chain(onward).collect();
        return true;
    }
    match nav::find_path(grid, from, goal) {
        Some(path) => {
            route.0 = path.into();
            true
        }
        None => false,
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn place_farms(
    mut commands: Commands,
    mut requests: MessageReader<PlaceFarm>,
    mut stock: ResMut<Stock>,
    grid: Res<NavGrid>,
    crowd: Res<Crowd>,
    farms: Query<&Footprint, With<Farm>>,
    mut villagers: Query<(&mut Unit, &mut Route, &GroundPosition)>,
) {
    // Farms laid out this frame, which `farms` only finds from the next one.
    let mut laid: Vec<Footprint> = Vec::new();
    for request in requests.read() {
        let footprint = Footprint::square(request.min, FARM_CELLS);
        let others = farms.iter().copied().chain(laid.iter().copied());
        if !site_fits(&grid, others, footprint) || !stock.spend(&FARM_COST) {
            continue;
        }
        laid.push(footprint);
        let site = commands
            .spawn((
                Farm::default(),
                footprint,
                GroundPosition(footprint.centre()),
                DespawnOnExit(AppState::InRun),
            ))
            .id();
        let mut spots = Spots::new(&grid, &crowd);
        for &builder in &request.builders {
            if let Ok((mut villager, mut route, position)) = villagers.get_mut(builder) {
                if villager.role != Role::Villager {
                    continue;
                }
                villager.take_up(Task::Build { site });
                if !spots.walk_beside(builder, position.0, footprint, &mut route) {
                    villager.take_up(Task::Idle);
                }
            }
        }
    }
}

/// What an order can point at.
#[derive(SystemParam)]
pub(crate) struct Targets<'w, 's> {
    nodes: Query<'w, 's, (&'static ResourceNode, &'static Footprint)>,
    farms: Query<'w, 's, (&'static Farm, &'static Footprint)>,
    buildings: Query<'w, 's, (&'static Building, &'static Footprint)>,
    enemies: Query<'w, 's, (), With<Enemy>>,
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
pub(crate) fn give_orders(
    mut orders: MessageReader<Order>,
    grid: Res<NavGrid>,
    crowd: Res<Crowd>,
    mut villagers: Query<(&mut Unit, &mut Route, &GroundPosition)>,
    targets: Targets,
) {
    for order in orders.read() {
        match order.target {
            Target::Ground(point) => {
                let cells = grid.free_cells_around(cell_of(point), order.villagers.len());
                for (&entity, cell) in order.villagers.iter().zip(cells) {
                    if let Ok((mut villager, mut route, position)) = villagers.get_mut(entity) {
                        villager.take_up(Task::Walk);
                        if !walk_to(&grid, position.0, Goal::Cell(cell), &mut route) {
                            villager.take_up(Task::Idle);
                        }
                    }
                }
            }
            Target::Thing(enemy) if targets.enemies.contains(enemy) => {
                // `work_villagers` finds each one its way to the grunt, which keeps moving.
                for &entity in &order.villagers {
                    if let Ok((mut villager, mut route, _)) = villagers.get_mut(entity) {
                        villager.take_up(Task::Attack { enemy });
                        route.0.clear();
                    }
                }
            }
            Target::Thing(thing) => {
                let (task, footprint) = if let Ok((node, &footprint)) = targets.nodes.get(thing) {
                    let task = Task::Gather {
                        target: thing,
                        kind: node.kind,
                        leg: Leg::Out,
                    };
                    (task, footprint)
                } else if let Ok((farm, &footprint)) = targets.farms.get(thing) {
                    let task = if farm.is_built() {
                        Task::Gather {
                            target: thing,
                            kind: ResourceKind::Food,
                            leg: Leg::Out,
                        }
                    } else {
                        Task::Build { site: thing }
                    };
                    (task, footprint)
                } else if let Ok((building, &footprint)) = targets.buildings.get(thing) {
                    let task = if building.is_built() {
                        Task::Walk
                    } else {
                        Task::Build { site: thing }
                    };
                    (task, footprint)
                } else {
                    continue;
                };
                let mut spots = Spots::new(&grid, &crowd);
                for &entity in &order.villagers {
                    if let Ok((mut villager, mut route, position)) = villagers.get_mut(entity) {
                        // Fighters sent along to work only go and stand by.
                        let work = matches!(villager.role, Role::Villager);
                        villager.take_up(if work { task } else { Task::Walk });
                        let farms = matches!(
                            villager.task,
                            Task::Gather {
                                kind: ResourceKind::Food,
                                ..
                            }
                        );
                        let on_its_way = if farms {
                            spots.walk_onto(entity, position.0, footprint, &mut route)
                        } else {
                            spots.walk_beside(entity, position.0, footprint, &mut route)
                        };
                        if !on_its_way {
                            villager.take_up(Task::Idle);
                        }
                    }
                }
            }
        }
    }
}

/// What [`walk_villagers`] moves: a villager's route, where it stands and faces, and its body.
type Walking = (
    Entity,
    &'static Unit,
    &'static mut Route,
    &'static mut GroundPosition,
    &'static mut Facing,
    Option<&'static Body>,
);

/// Moves every villager along its route at its walking pace, turning it the way it walks. One about
/// to run into another unit turns aside round it ([`Crowd::steer`]) for that frame. One the crowd
/// holds back, or has to turn aside, just short of where its route ends stops there.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn walk_villagers(
    time: Res<Time>,
    grid: Res<NavGrid>,
    crowd: Res<Crowd>,
    upgrades: Res<Upgrades>,
    mut villagers: Query<Walking>,
) {
    for (entity, unit, mut route, mut position, mut facing, body) in &mut villagers {
        if body.is_some_and(|body| body.crowded)
            && let [end] = route.0.make_contiguous()
            && position.0.distance(*end) <= CROWDED_ARRIVAL_M
        {
            route.0.clear();
            continue;
        }
        let speed = VILLAGER_WALK_SPEED_M * unit.role.pace(&upgrades);
        let mut step = speed * time.delta_secs();
        if let Some(body) = body
            && let Some(&next) = route.0.front()
            && let Some(toward) = (next - position.0).try_normalize()
        {
            let walker = Walker {
                entity,
                at: position.0,
                radius: body.radius,
                speed,
                side: Side::Own,
            };
            let steered = crowd.steer(&grid, walker, toward);
            // Someone already stands where it is going: as for one held back, close is there.
            if steered != toward
                && route.0.len() == 1
                && position.0.distance(next) <= CROWDED_ARRIVAL_M
            {
                route.0.clear();
                continue;
            }
            if steered != toward {
                facing.0 = steered;
                position.0 += steered * step;
                continue;
            }
        }
        while step > 0.0
            && let Some(&next) = route.0.front()
        {
            let ahead = next - position.0;
            let distance = ahead.length();
            if distance > 1e-4 {
                facing.0 = ahead / distance;
            }
            if distance <= step {
                position.0 = next;
                route.0.pop_front();
                step -= distance;
            } else {
                position.0 += ahead / distance * step;
                step = 0.0;
            }
        }
    }
}

/// What a villager is gathering from, while it still holds something.
#[derive(Debug, Clone, Copy)]
struct Source {
    footprint: Footprint,
    is_farm: bool,
}

impl Source {
    /// Whether a villager on `cell` can gather from it: on the plot of a farm, beside anything
    /// else.
    fn is_worked_from(self, cell: IVec2) -> bool {
        if self.is_farm {
            self.footprint.contains(cell)
        } else {
            self.footprint.touches(cell)
        }
    }
}

/// The tree or node nearest `from` of a kind that `wanted` says yes to, within
/// [`RETARGET_REACH_M`].
fn nearest_node(
    nodes: &Query<NodeData>,
    wanted: impl Fn(ResourceKind) -> bool,
    from: Vec2,
) -> Option<(Entity, ResourceKind, Footprint)> {
    nodes
        .iter()
        .filter(|(_, node, _)| wanted(node.kind) && node.remaining > 0)
        .map(|(entity, node, &footprint)| ((entity, node.kind, footprint), footprint))
        .map(|(found, footprint)| (found, footprint.centre().distance(from)))
        .filter(|&(_, distance)| distance <= RETARGET_REACH_M)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(found, _)| found)
}

/// Everything a villager's work touches besides the villager itself.
type NodeData = (Entity, &'static mut ResourceNode, &'static Footprint);
type FarmData = (&'static mut Farm, &'static Footprint);
type BuildingData = (
    Entity,
    &'static mut Building,
    &'static mut Health,
    &'static Footprint,
);
type EnemyData = (
    Entity,
    &'static GroundPosition,
    &'static mut Health,
    &'static mut Enemy,
);

/// What villagers work on: trees and ore nodes, farms, buildings, and monsters on their feet. A
/// monster whose health is down to zero has fallen this frame, though `monsters.rs` has yet to
/// lay it down.
#[derive(SystemParam)]
struct Workables<'w, 's> {
    nodes: Query<'w, 's, NodeData>,
    farms: Query<'w, 's, FarmData>,
    buildings: Query<'w, 's, BuildingData, Without<Enemy>>,
    enemies: Query<'w, 's, EnemyData>,
}

struct Workplace<'a, 'w, 's> {
    delta: f32,
    grid: &'a mut NavGrid,
    /// Who stands where, so a villager picks a free spot to work from.
    crowd: &'a Crowd,
    stock: &'a mut Stock,
    upgrades: &'a Upgrades,
    /// Trees, nodes and farms spent this frame, despawned once every villager has worked.
    spent: Vec<Entity>,
    things: &'a mut Workables<'w, 's>,
    /// Who is farming each farm: one farmer per farm.
    farmers: HashMap<Entity, Entity>,
}

/// One villager's worth of [`work_villagers`]: the villager and where it is.
struct Worker<'a> {
    entity: Entity,
    villager: &'a mut Unit,
    route: &'a mut Route,
    facing: &'a mut Facing,
    at: Vec2,
}

impl Workplace<'_, '_, '_> {
    fn source(&self, target: Entity) -> Option<Source> {
        if let Ok((_, node, &footprint)) = self.things.nodes.get(target) {
            return (node.remaining > 0).then_some(Source {
                footprint,
                is_farm: false,
            });
        }
        let (farm, &footprint) = self.things.farms.get(target).ok()?;
        (farm.is_built() && !farm.is_worn_out()).then_some(Source {
            footprint,
            is_farm: true,
        })
    }

    fn walk(&self, worker: &mut Worker, goal: Goal) -> bool {
        match goal {
            Goal::Beside(footprint) => Spots::new(self.grid, self.crowd).walk_beside(
                worker.entity,
                worker.at,
                footprint,
                worker.route,
            ),
            Goal::Cell(_) => walk_to(self.grid, worker.at, goal, worker.route),
        }
    }

    /// Sends a villager to where it can gather from `source`.
    fn walk_to_source(&self, worker: &mut Worker, source: Source) -> bool {
        if source.is_farm {
            Spots::new(self.grid, self.crowd).walk_onto(
                worker.entity,
                worker.at,
                source.footprint,
                worker.route,
            )
        } else {
            self.walk(worker, Goal::Beside(source.footprint))
        }
    }

    /// Whether `worker` is the one farming `farm`, which it becomes if nobody is.
    fn claims_farm(&mut self, worker: &Worker, farm: Entity) -> bool {
        *self.farmers.entry(farm).or_insert(worker.entity) == worker.entity
    }

    fn idle(worker: &mut Worker) {
        worker.villager.take_up(Task::Idle);
        worker.route.0.clear();
    }

    fn face(worker: &mut Worker, footprint: Footprint) {
        Self::face_point(worker, footprint.centre());
    }

    fn face_point(worker: &mut Worker, point: Vec2) {
        worker.facing.0 = (point - worker.at).normalize_or(worker.facing.0);
    }

    /// Where `enemy` stands, if it is still on its feet.
    fn standing_enemy(&self, enemy: Entity) -> Option<Vec2> {
        let (_, at, health, _) = self.things.enemies.get(enemy).ok()?;
        (health.current > 0.0).then_some(at.0)
    }

    /// How much further from `enemy`'s middle than a brute's a blow still lands: see
    /// [`MonsterStats::extra_width`](crate::balance::MonsterStats::extra_width).
    fn extra_width(&self, enemy: Entity) -> f32 {
        self.things
            .enemies
            .get(enemy)
            .map_or(0.0, |(.., monster)| monster.kind.stats().extra_width())
    }

    /// The monster on its feet nearest `from`, within `reach` metres.
    fn nearest_enemy(&self, from: Vec2, reach: f32) -> Option<(Entity, Vec2)> {
        self.things
            .enemies
            .iter()
            .filter(|(_, _, health, _)| health.current > 0.0)
            .map(|(entity, at, ..)| (entity, at.0, at.0.distance(from)))
            .filter(|&(_, _, distance)| distance <= reach)
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(entity, at, _)| (entity, at))
    }

    /// An idle fighter goes for the nearest monster that comes close; a villager stays put.
    fn guard(&mut self, worker: &mut Worker) {
        if worker.villager.role == Role::Fighter
            && let Some((enemy, _)) = self.nearest_enemy(worker.at, FIGHTER_GUARD_M)
        {
            self.fight(worker, enemy);
        }
    }

    /// Chases `enemy` and, once in reach, hits it once a swing, keeping pace with it as it walks
    /// on. A fallen one hands over to the nearest other grunt close by.
    fn fight(&mut self, worker: &mut Worker, enemy: Entity) {
        let found = self
            .standing_enemy(enemy)
            .map(|at| (enemy, at))
            .or_else(|| self.nearest_enemy(worker.at, FIGHT_REACH_M));
        let Some((enemy, at)) = found else {
            Self::idle(worker);
            return;
        };
        if worker.villager.task != (Task::Attack { enemy }) {
            worker.villager.take_up(Task::Attack { enemy });
            worker.route.0.clear();
        }
        let gap = worker.at.distance(at) - self.extra_width(enemy);
        if gap > VILLAGER_REACH_M {
            // Out of reach: the next swing starts afresh once it is back in reach.
            worker.villager.progress = 0.0;
            let heading_for = worker.route.0.back();
            if heading_for.is_none_or(|end| end.distance(at) > CHASE_SLACK_M)
                && !self.walk(worker, Goal::Cell(cell_of(at)))
            {
                Self::idle(worker);
            }
            return;
        }
        if gap > VILLAGER_HOLD_M && self.grid.clear_line(worker.at, at) {
            worker.route.0 = VecDeque::from([at]);
        } else {
            worker.route.0.clear();
        }
        Self::face_point(worker, at);
        worker.villager.working = true;
        worker.villager.progress += self.delta;
        let role = worker.villager.role;
        if worker.villager.progress >= role.swing_secs() {
            worker.villager.progress -= role.swing_secs();
            if let Ok((_, _, mut health, mut monster)) = self.things.enemies.get_mut(enemy) {
                health.current -= role.damage(self.upgrades);
                monster.hit_by(worker.entity);
            }
        }
    }

    /// The footprint of the farm or building at `site`, and whether it still has to be built.
    fn site(&self, site: Entity) -> Option<(Footprint, bool)> {
        if let Ok((farm, &footprint)) = self.things.farms.get(site) {
            return Some((footprint, !farm.is_built()));
        }
        let (_, building, _, &footprint) = self.things.buildings.get(site).ok()?;
        Some((footprint, !building.is_built()))
    }

    fn build(&mut self, worker: &mut Worker, site: Entity) {
        let Some((footprint, unfinished)) = self.site(site) else {
            Self::idle(worker);
            return;
        };
        if !unfinished {
            self.after_building(worker, site);
            return;
        }
        if !worker.route.0.is_empty() {
            return;
        }
        if !footprint.touches(cell_of(worker.at)) {
            if !self.walk(worker, Goal::Beside(footprint)) {
                Self::idle(worker);
            }
            return;
        }
        Self::face(worker, footprint);
        worker.villager.working = true;
        if let Ok((mut farm, _)) = self.things.farms.get_mut(site) {
            farm.progress = (farm.progress + self.delta / FARM_BUILD_SECS).min(1.0);
        } else if let Ok((_, mut building, mut health, _)) = self.things.buildings.get_mut(site) {
            building.build(self.delta, &mut health);
        }
        if self.site(site).is_some_and(|(_, unfinished)| !unfinished) {
            self.after_building(worker, site);
        }
    }

    /// What a villager does once `site` is built: works the farm, or goes on to the nearest site
    /// still to be built close by, or gathers what the new camp takes in.
    fn after_building(&self, worker: &mut Worker, site: Entity) {
        if self.things.farms.contains(site) {
            worker.villager.take_up(gather_food(site, Leg::Out));
            return;
        }
        worker.route.0.clear();
        let next = self
            .things
            .buildings
            .iter()
            .filter(|(_, building, ..)| !building.is_built())
            .map(|(entity, _, _, footprint)| (entity, footprint.centre().distance(worker.at)))
            .filter(|&(_, distance)| distance <= RETARGET_REACH_M)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((site, _)) = next {
            worker.villager.take_up(Task::Build { site });
            return;
        }
        let node = self
            .things
            .buildings
            .get(site)
            .ok()
            .and_then(|(_, building, ..)| {
                nearest_node(
                    &self.things.nodes,
                    |kind| building.kind.takes(kind),
                    worker.at,
                )
            });
        match node {
            Some((target, kind, _)) => worker.villager.take_up(Task::Gather {
                target,
                kind,
                leg: Leg::Out,
            }),
            None => Self::idle(worker),
        }
    }

    fn gather(&mut self, worker: &mut Worker, target: Entity, kind: ResourceKind, leg: Leg) {
        let source = self.source(target).or_else(|| {
            // Spent: move on to the nearest of the same kind, if there is one close by.
            let (next, _, footprint) =
                nearest_node(&self.things.nodes, |other| other == kind, worker.at)?;
            let leg = if leg == Leg::Back {
                Leg::Back
            } else {
                Leg::Out
            };
            worker.villager.task = Task::Gather {
                target: next,
                kind,
                leg,
            };
            worker.route.0.clear();
            Some(Source {
                footprint,
                is_farm: false,
            })
        });
        let Task::Gather { target, leg, .. } = worker.villager.task else {
            return;
        };
        match (leg, source) {
            (_, None) if worker.villager.carrying.is_none() => Self::idle(worker),
            (Leg::Back, _) | (_, None) => self.carry_back(worker, target, kind, source),
            (Leg::Out, Some(source)) => {
                let here = cell_of(worker.at);
                // Whoever finds the farm taken stops at its edge, off the plot.
                if source.is_farm
                    && (source.footprint.touches(here) || source.footprint.contains(here))
                    && !self.claims_farm(worker, target)
                {
                    Self::idle(worker);
                    return;
                }
                if !worker.route.0.is_empty() {
                    return;
                }
                if source.is_worked_from(here) {
                    set_leg(worker.villager, Leg::Work);
                } else if !self.walk_to_source(worker, source) {
                    Self::idle(worker);
                }
            }
            (Leg::Work, Some(source)) => self.work_at(worker, target, kind, source),
        }
    }

    fn work_at(&mut self, worker: &mut Worker, target: Entity, kind: ResourceKind, source: Source) {
        if !source.is_worked_from(cell_of(worker.at)) {
            set_leg(worker.villager, Leg::Out);
            return;
        }
        if source.is_farm && !self.claims_farm(worker, target) {
            Self::idle(worker);
            return;
        }
        let carried = worker.villager.carrying.map_or(0, |load| load.amount);
        if carried >= CARRY_CAPACITY {
            set_leg(worker.villager, Leg::Back);
            return;
        }
        Self::face(worker, source.footprint);
        worker.villager.working = true;
        worker.villager.progress +=
            kind.gather_rate() * self.upgrades.factor(kind.sped_up_by()) * self.delta;
        let mut gathered = 0;
        while worker.villager.progress >= 1.0 && carried + gathered < CARRY_CAPACITY {
            worker.villager.progress -= 1.0;
            if !self.take_one(target) {
                break;
            }
            gathered += 1;
        }
        if gathered > 0 {
            worker.villager.carrying = Some(Load {
                kind,
                amount: carried + gathered,
            });
        }
        if carried + gathered >= CARRY_CAPACITY {
            set_leg(worker.villager, Leg::Back);
        }
    }

    /// Takes one unit off a tree, a node or a farm; the last one fells, exhausts or wears it out.
    fn take_one(&mut self, target: Entity) -> bool {
        if let Ok((mut farm, _)) = self.things.farms.get_mut(target) {
            if farm.is_worn_out() {
                return false;
            }
            farm.reaped += 1;
            if farm.is_worn_out() {
                self.spent.push(target);
            }
            return true;
        }
        let Ok((_, mut node, &footprint)) = self.things.nodes.get_mut(target) else {
            return false;
        };
        if node.remaining == 0 {
            return false;
        }
        node.remaining -= 1;
        if node.remaining == 0 {
            self.grid.unblock(footprint);
            self.spent.push(target);
        }
        true
    }

    /// The bases of everything that takes in `kind`: the Town center, and the built camps for
    /// it.
    fn drop_offs(&self, kind: ResourceKind) -> impl Iterator<Item = Footprint> + '_ {
        let camps = self
            .things
            .buildings
            .iter()
            .filter(move |(_, building, ..)| building.is_built() && building.kind.takes(kind))
            .map(|(.., &footprint)| footprint);
        core::iter::once(building_footprint()).chain(camps)
    }

    /// Takes a load to the nearest place that takes it in, then goes back for more.
    fn carry_back(
        &mut self,
        worker: &mut Worker,
        target: Entity,
        kind: ResourceKind,
        source: Option<Source>,
    ) {
        set_leg(worker.villager, Leg::Back);
        if !worker.route.0.is_empty() {
            return;
        }
        let here = cell_of(worker.at);
        if !self.drop_offs(kind).any(|drop| drop.touches(here)) {
            let away = |drop: Footprint| drop.nearest_point(worker.at).distance(worker.at);
            let nearest = self
                .drop_offs(kind)
                .min_by(|&a, &b| away(a).total_cmp(&away(b)))
                .unwrap_or_else(building_footprint);
            if !self.walk(worker, Goal::Beside(nearest)) {
                Self::idle(worker);
            }
            return;
        }
        if let Some(load) = worker.villager.carrying.take() {
            self.stock.add(load.kind, load.amount);
        }
        match source {
            Some(source) => {
                worker.villager.task = Task::Gather {
                    target,
                    kind,
                    leg: Leg::Out,
                };
                if !self.walk_to_source(worker, source) {
                    Self::idle(worker);
                }
            }
            None => Self::idle(worker),
        }
    }
}

fn gather_food(farm: Entity, leg: Leg) -> Task {
    Task::Gather {
        target: farm,
        kind: ResourceKind::Food,
        leg,
    }
}

fn set_leg(villager: &mut Unit, leg: Leg) {
    if let Task::Gather { target, kind, .. } = villager.task {
        villager.task = Task::Gather { target, kind, leg };
    }
}

/// Lays down every unit monsters have brought to nothing.
fn fell_slain_units(mut commands: Commands, units: Query<(Entity, &Health), With<Unit>>) {
    for (entity, health) in &units {
        if health.current <= 0.0 {
            commands
                .entity(entity)
                .remove::<(Unit, Route, Body)>()
                .insert(Fallen::new());
        }
    }
}

/// What villagers' work draws on and changes, besides the things they work on.
#[derive(SystemParam)]
struct Means<'w> {
    time: Res<'w, Time>,
    grid: ResMut<'w, NavGrid>,
    crowd: Res<'w, Crowd>,
    stock: ResMut<'w, Stock>,
    upgrades: Res<'w, Upgrades>,
}

/// Runs every villager's task: gathering and carrying back, building, or waiting once a walk is
/// over.
fn work_villagers(
    mut commands: Commands,
    mut means: Means,
    mut villagers: Query<(Entity, &mut Unit, &mut Route, &mut Facing, &GroundPosition)>,
    mut things: Workables,
) {
    // Whoever was already farming a farm keeps it; anyone else sent there finds it taken.
    let mut farmers = HashMap::new();
    for (entity, villager, ..) in &villagers {
        if let Task::Gather {
            target,
            kind: ResourceKind::Food,
            leg: Leg::Work,
        } = villager.task
        {
            farmers.entry(target).or_insert(entity);
        }
    }
    let mut place = Workplace {
        delta: means.time.delta_secs(),
        grid: &mut means.grid,
        crowd: &means.crowd,
        stock: &mut means.stock,
        upgrades: &means.upgrades,
        spent: Vec::new(),
        things: &mut things,
        farmers,
    };
    for (entity, mut villager, mut route, mut facing, position) in &mut villagers {
        villager.working = false;
        let mut worker = Worker {
            entity,
            villager: &mut villager,
            route: &mut route,
            facing: &mut facing,
            at: position.0,
        };
        match worker.villager.task {
            Task::Idle => place.guard(&mut worker),
            Task::Walk => {
                if worker.route.0.is_empty() {
                    worker.villager.take_up(Task::Idle);
                }
            }
            Task::Build { site } => place.build(&mut worker, site),
            Task::Gather { target, kind, leg } => place.gather(&mut worker, target, kind, leg),
            Task::Attack { enemy } => place.fight(&mut worker, enemy),
        }
    }
    for spent in place.spent {
        commands.entity(spent).despawn();
    }
}

#[cfg(test)]
mod tests {
    use core::time::Duration;

    use bevy::prelude::*;
    use bevy::time::TimeUpdateStrategy;

    use super::{
        Activity, CARRY_CAPACITY, FARM_CELLS, FARM_COST, FARM_FOOD, Farm, Leg, Order, PlaceFarm,
        ResourceKind, ResourceNode, Route, STARTING_VILLAGERS, Stock, TRAIN_TIME, Target, Task,
        Terrain, TrainVillager, Training, Unit, VILLAGER_BODY_RADIUS_M, VILLAGER_COST,
        VILLAGER_HIT_DAMAGE, VILLAGER_SWING_SECS, VILLAGER_WALK_SPEED_M, deposit,
    };
    use crate::iso::GroundPosition;
    use crate::map::Deposit;
    use crate::monsters::{MonsterKind, fresh};
    use crate::nav::{Footprint, NavGrid, building_footprint, cell_centre, cell_of};
    use crate::run::{AppState, Fallen, GameSave, Health, RunPlugin};

    const STEP: Duration = Duration::from_millis(100);

    fn running_app(terrain: Terrain) -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.insert_resource(GameSave::default());
        app.add_plugins(RunPlugin);
        app.insert_resource(terrain);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(STEP));
        app.insert_state(AppState::InRun);
        app.update();
        app
    }

    fn run_for(app: &mut App, time: Duration) {
        for _ in 0..time.as_millis() / STEP.as_millis() {
            app.update();
        }
    }

    fn villagers(app: &mut App) -> Vec<Entity> {
        let mut query = app.world_mut().query_filtered::<Entity, With<Unit>>();
        let mut found: Vec<Entity> = query.iter(app.world()).collect();
        found.sort();
        found
    }

    fn villager(app: &App, entity: Entity) -> Unit {
        app.world()
            .get::<Unit>(entity)
            .expect("still a villager")
            .clone()
    }

    fn stock(app: &App, kind: ResourceKind) -> u32 {
        app.world().resource::<Stock>().get(kind)
    }

    fn plant(app: &mut App, cell: IVec2, kind: ResourceKind) -> Entity {
        app.world_mut()
            .resource_mut::<NavGrid>()
            .block(Footprint::cell(cell));
        app.world_mut().spawn(deposit(Deposit { cell, kind })).id()
    }

    fn order(app: &mut App, villagers: Vec<Entity>, target: Target) {
        app.world_mut().write_message(Order { villagers, target });
    }

    fn building_cell(offset: IVec2) -> IVec2 {
        building_footprint().max + offset
    }

    /// A grunt with `health` left, at `ground`: far enough out that it walks for a long while
    /// before it reaches the building.
    fn grunt(app: &mut App, ground: Vec2, health: f32) -> Entity {
        app.world_mut()
            .spawn(fresh(MonsterKind::Grunt, ground))
            .insert(Health {
                current: health,
                max: 100.0,
            })
            .id()
    }

    fn health(app: &App, entity: Entity) -> f32 {
        app.world()
            .get::<Health>(entity)
            .expect("has health")
            .current
    }

    fn move_to(app: &mut App, entity: Entity, ground: Vec2) {
        app.world_mut()
            .get_mut::<GroundPosition>(entity)
            .expect("placed")
            .0 = ground;
    }

    #[test]
    fn a_run_starts_with_three_villagers_by_the_building_and_some_stock() {
        let mut app = running_app(Terrain::Bare);
        let found = villagers(&mut app);
        assert_eq!(found.len(), STARTING_VILLAGERS);
        for entity in found {
            let at = app.world().get::<GroundPosition>(entity).expect("placed").0;
            assert!(at.length() < 8.0, "standing at {at}");
            assert_eq!(villager(&app, entity).task, Task::Idle);
        }
        assert_eq!(stock(&app, ResourceKind::Food), 200);
        assert_eq!(stock(&app, ResourceKind::Wood), 150);
        assert_eq!(stock(&app, ResourceKind::Gold), 0);
    }

    #[test]
    fn a_generated_map_blocks_every_tree_and_node_it_spawns() {
        let mut app = running_app(Terrain::Seeded(5));
        let mut nodes = app.world_mut().query::<&Footprint>();
        let footprints: Vec<Footprint> = nodes.iter(app.world()).copied().collect();
        assert!(footprints.len() > 1000, "{} nodes", footprints.len());
        let grid = app.world().resource::<NavGrid>();
        assert!(footprints.iter().all(|&f| !grid.is_free(f.min)));
    }

    #[test]
    fn a_villager_chops_a_load_and_carries_it_to_the_building() {
        let mut app = running_app(Terrain::Bare);
        let tree = plant(
            &mut app,
            building_cell(IVec2::new(6, 2)),
            ResourceKind::Wood,
        );
        let worker = villagers(&mut app)[0];
        order(&mut app, vec![worker], Target::Thing(tree));

        run_for(&mut app, Duration::from_secs(10));
        let chopping = villager(&app, worker);
        assert!(matches!(chopping.task, Task::Gather { leg: Leg::Work, .. }));
        assert!(chopping.working);

        run_for(&mut app, Duration::from_secs(25));
        assert_eq!(stock(&app, ResourceKind::Wood), 150 + CARRY_CAPACITY);
        let left = app
            .world()
            .get::<ResourceNode>(tree)
            .expect("still standing");
        assert!(left.remaining < ResourceKind::Wood.per_node() - CARRY_CAPACITY);
    }

    #[test]
    fn a_villager_walks_round_one_standing_in_its_way_without_shoving_it() {
        let mut app = running_app(Terrain::Bare);
        let [walker, stander, ..] = villagers(&mut app)[..] else {
            panic!("three villagers")
        };
        let start = cell_of(Vec2::new(30.0, 0.0));
        let (from, end) = (cell_centre(start), cell_centre(start + IVec2::new(10, 0)));
        let midway = cell_centre(start + IVec2::new(5, 0));
        move_to(&mut app, walker, from);
        move_to(&mut app, stander, midway);
        app.update();
        order(&mut app, vec![walker], Target::Ground(end));

        // A tenth longer than the straight walk.
        let straight = from.distance(end) / VILLAGER_WALK_SPEED_M;
        run_for(&mut app, Duration::from_secs_f32(straight * 1.1));
        let at = app.world().get::<GroundPosition>(walker).expect("placed").0;
        assert!(
            at.distance(end) < 0.05,
            "still {} m to go",
            at.distance(end)
        );
        let stood = app
            .world()
            .get::<GroundPosition>(stander)
            .expect("placed")
            .0;
        assert!(
            stood.distance(midway) < 0.05,
            "shoved {} m",
            stood.distance(midway)
        );
    }

    #[test]
    fn villagers_sent_at_one_tree_chop_it_side_by_side_not_stacked() {
        let mut app = running_app(Terrain::Bare);
        let tree = plant(
            &mut app,
            building_cell(IVec2::new(6, 2)),
            ResourceKind::Wood,
        );
        let workers = villagers(&mut app);
        order(&mut app, workers.clone(), Target::Thing(tree));

        run_for(&mut app, Duration::from_secs(10));
        for &worker in &workers {
            let chopping = villager(&app, worker);
            assert!(
                matches!(chopping.task, Task::Gather { leg: Leg::Work, .. }),
                "{worker} is still {:?}",
                chopping.task
            );
        }
        let at: Vec<Vec2> = workers
            .iter()
            .map(|&w| app.world().get::<GroundPosition>(w).expect("placed").0)
            .collect();
        for (i, a) in at.iter().enumerate() {
            for b in &at[i + 1..] {
                let gap = a.distance(*b) - 2.0 * VILLAGER_BODY_RADIUS_M;
                assert!(gap > -0.01, "{a} and {b} overlap by {}", -gap);
            }
        }
    }

    #[test]
    fn a_felled_tree_frees_its_cell_and_the_villager_moves_to_the_next_one() {
        let mut app = running_app(Terrain::Bare);
        let first_cell = building_cell(IVec2::new(5, 0));
        let first = plant(&mut app, first_cell, ResourceKind::Wood);
        let second = plant(
            &mut app,
            building_cell(IVec2::new(7, 0)),
            ResourceKind::Wood,
        );
        app.world_mut()
            .get_mut::<ResourceNode>(first)
            .expect("planted")
            .remaining = 2;
        let worker = villagers(&mut app)[0];
        order(&mut app, vec![worker], Target::Thing(first));

        run_for(&mut app, Duration::from_secs(15));
        assert!(app.world().get_entity(first).is_err());
        assert!(app.world().resource::<NavGrid>().is_free(first_cell));
        assert!(matches!(
            villager(&app, worker).task,
            Task::Gather { target, .. } if target == second
        ));
    }

    #[test]
    fn a_spent_node_with_nothing_like_it_nearby_sends_the_load_home() {
        let mut app = running_app(Terrain::Bare);
        let rock = plant(
            &mut app,
            building_cell(IVec2::new(4, 4)),
            ResourceKind::Gold,
        );
        app.world_mut()
            .get_mut::<ResourceNode>(rock)
            .expect("placed")
            .remaining = 3;
        let worker = villagers(&mut app)[0];
        order(&mut app, vec![worker], Target::Thing(rock));

        run_for(&mut app, Duration::from_secs(40));
        assert_eq!(stock(&app, ResourceKind::Gold), 3);
        assert_eq!(villager(&app, worker).task, Task::Idle);
    }

    #[test]
    fn training_costs_food_and_takes_its_time() {
        let mut app = running_app(Terrain::Bare);
        app.world_mut().write_message(TrainVillager);
        app.update();
        assert_eq!(stock(&app, ResourceKind::Food), 200 - VILLAGER_COST[0].1);
        assert_eq!(app.world().resource::<Training>().queued, 1);

        run_for(&mut app, TRAIN_TIME.saturating_sub(STEP * 3));
        assert_eq!(villagers(&mut app).len(), STARTING_VILLAGERS);
        run_for(&mut app, STEP * 4);
        assert_eq!(villagers(&mut app).len(), STARTING_VILLAGERS + 1);
        assert_eq!(app.world().resource::<Training>().queued, 0);
    }

    #[test]
    fn no_villager_is_queued_without_the_food_for_it() {
        let mut app = running_app(Terrain::Bare);
        for _ in 0..5 {
            app.world_mut().write_message(TrainVillager);
        }
        app.update();
        assert_eq!(app.world().resource::<Training>().queued, 4);
        assert_eq!(stock(&app, ResourceKind::Food), 0);
    }

    #[test]
    fn villagers_build_a_farm_then_farm_it_one_at_a_time() {
        let mut app = running_app(Terrain::Bare);
        let workers = villagers(&mut app);
        let corner = building_cell(IVec2::new(4, -1));
        app.world_mut().write_message(PlaceFarm {
            min: corner,
            builders: workers.clone(),
        });
        app.update();
        assert_eq!(stock(&app, ResourceKind::Wood), 150 - FARM_COST[0].1);
        let farm = {
            let mut farms = app.world_mut().query_filtered::<Entity, With<Farm>>();
            farms.single(app.world()).expect("one farm laid out")
        };
        assert!(app.world().resource::<NavGrid>().is_free(corner), "flat");

        run_for(&mut app, Duration::from_secs(12));
        assert!(app.world().get::<Farm>(farm).expect("a farm").is_built());

        run_for(&mut app, Duration::from_secs(3));
        let farming: Vec<Task> = workers.iter().map(|&w| villager(&app, w).task).collect();
        let at_work = farming
            .iter()
            .filter(|task| matches!(task, Task::Gather { leg: Leg::Work, .. }))
            .count();
        assert_eq!(at_work, 1, "{farming:?}");
        assert_eq!(
            farming.iter().filter(|&&task| task == Task::Idle).count(),
            workers.len() - 1
        );

        let plot = Footprint::square(corner, FARM_CELLS);
        for &worker in &workers {
            let at = app.world().get::<GroundPosition>(worker).expect("a worker");
            let farms = villager(&app, worker).task != Task::Idle;
            assert_eq!(plot.contains(cell_of(at.0)), farms, "{:?}", at.0);
            assert_eq!(
                villager(&app, worker).activity(&Route::default()),
                if farms {
                    Activity::Farm
                } else {
                    Activity::Idle
                }
            );
        }

        run_for(&mut app, Duration::from_secs(30));
        assert!(stock(&app, ResourceKind::Food) >= 200 + CARRY_CAPACITY);
    }

    /// A built farm beside the building, with `reaped` food already gathered, and the villager
    /// sent to it.
    fn farmed(app: &mut App, reaped: u16) -> (Entity, Entity) {
        let plot = Footprint::square(building_cell(IVec2::new(4, -1)), FARM_CELLS);
        let farm = app
            .world_mut()
            .spawn((
                Farm {
                    progress: 1.0,
                    reaped,
                },
                plot,
                GroundPosition(plot.centre()),
            ))
            .id();
        let worker = villagers(app)[0];
        order(app, vec![worker], Target::Thing(farm));
        (farm, worker)
    }

    #[test]
    fn gathering_food_wears_the_farm_down() {
        let mut app = running_app(Terrain::Bare);
        let (farm, _) = farmed(&mut app, 0);
        run_for(&mut app, Duration::from_secs(40));
        let farm = *app.world().get::<Farm>(farm).expect("still a farm");
        assert!(u32::from(farm.reaped) >= CARRY_CAPACITY, "{farm:?}");
        let Health { current, max } = farm.health();
        let left = 1.0 - f32::from(farm.reaped) / f32::from(FARM_FOOD);
        assert!((current - max * left).abs() < 1e-3, "{current} of {max}");
    }

    #[test]
    fn a_worn_out_farm_disappears_and_its_last_load_is_brought_home() {
        let mut app = running_app(Terrain::Bare);
        let (farm, worker) = farmed(&mut app, FARM_FOOD - 3);
        run_for(&mut app, Duration::from_secs(40));
        assert!(app.world().get_entity(farm).is_err(), "worn out");
        assert_eq!(stock(&app, ResourceKind::Food), 200 + 3);
        assert_eq!(villager(&app, worker).task, Task::Idle);
    }

    #[test]
    fn everyone_on_a_farm_draws_over_it() {
        let mut app = running_app(Terrain::Bare);
        let (farm, _) = farmed(&mut app, 0);
        let plot = *app.world().get::<Footprint>(farm).expect("a plot");
        let on_it: Vec<Entity> = plot
            .cells()
            .map(|cell| {
                app.world_mut()
                    .spawn(GroundPosition(cell_centre(cell)))
                    .id()
            })
            .collect();
        app.update();

        let z = |entity| {
            let place = app.world().get::<Transform>(entity);
            place.expect("placed on screen").translation.z
        };
        for stander in on_it {
            assert!(z(stander) > z(farm), "{} on {}", z(stander), z(farm));
        }
    }

    #[test]
    fn a_farmer_goes_back_onto_the_plot_after_unloading() {
        let mut app = running_app(Terrain::Bare);
        let (farm, worker) = farmed(&mut app, 0);
        let plot = *app.world().get::<Footprint>(farm).expect("a plot");
        let mut unloaded = false;
        for _ in 0..600 {
            run_for(&mut app, Duration::from_millis(100));
            unloaded |= stock(&app, ResourceKind::Food) > 200;
            let at = app.world().get::<GroundPosition>(worker).expect("a farmer");
            if villager(&app, worker).working {
                assert!(plot.contains(cell_of(at.0)), "{:?}", at.0);
                if unloaded {
                    return;
                }
            }
        }
        panic!("never went back to work");
    }

    #[test]
    fn a_farm_is_refused_against_the_walls_or_on_a_tree() {
        let mut app = running_app(Terrain::Bare);
        let worker = villagers(&mut app)[0];
        let tree_cell = building_cell(IVec2::new(9, 9));
        plant(&mut app, tree_cell, ResourceKind::Wood);
        for min in [building_cell(IVec2::ONE), tree_cell - IVec2::ONE] {
            app.world_mut().write_message(PlaceFarm {
                min,
                builders: vec![worker],
            });
        }
        app.update();
        let mut farms = app.world_mut().query::<&Farm>();
        assert_eq!(farms.iter(app.world()).count(), 0);
        assert_eq!(stock(&app, ResourceKind::Wood), 150);
    }

    #[test]
    fn a_farm_is_refused_over_another_one() {
        let mut app = running_app(Terrain::Bare);
        let worker = villagers(&mut app)[0];
        let corner = building_cell(IVec2::new(4, -1));
        // The second in the same frame, the third a frame later: both overlap the first.
        for min in [corner, corner + IVec2::new(2, 1)] {
            app.world_mut().write_message(PlaceFarm {
                min,
                builders: vec![worker],
            });
        }
        app.update();
        app.world_mut().write_message(PlaceFarm {
            min: corner - IVec2::new(1, 2),
            builders: vec![worker],
        });
        app.update();
        let mut farms = app.world_mut().query::<&Farm>();
        assert_eq!(farms.iter(app.world()).count(), 1);
        assert_eq!(stock(&app, ResourceKind::Wood), 150 - FARM_COST[0].1);
    }

    #[test]
    fn villagers_and_grunts_walk_straight_over_a_farm() {
        let mut app = running_app(Terrain::Bare);
        let worker = villagers(&mut app)[0];
        let corner = building_cell(IVec2::new(4, -1));
        app.world_mut().write_message(PlaceFarm {
            min: corner,
            builders: Vec::new(),
        });
        app.update();
        let grid = app.world().resource::<NavGrid>();
        let farm = Footprint::square(corner, FARM_CELLS);
        assert!(farm.cells().all(|cell| grid.is_free(cell)));

        // Sent from one side of the farm to the other, straight across it.
        let (from, to) = (
            cell_centre(corner + IVec2::new(-1, 1)),
            cell_centre(corner + IVec2::new(FARM_CELLS, 1)),
        );
        move_to(&mut app, worker, from);
        order(&mut app, vec![worker], Target::Ground(to));
        app.update();
        let route = &app.world().get::<super::Route>(worker).expect("a route").0;
        assert_eq!(route.iter().copied().collect::<Vec<_>>(), vec![to]);
    }

    #[test]
    fn a_group_sent_somewhere_spreads_out_there() {
        let mut app = running_app(Terrain::Bare);
        let group = villagers(&mut app);
        let spot = Vec2::new(12.0, -6.0);
        order(&mut app, group.clone(), Target::Ground(spot));
        run_for(&mut app, Duration::from_secs(15));

        let mut cells = Vec::new();
        for entity in group {
            assert_eq!(villager(&app, entity).task, Task::Idle);
            let at = app.world().get::<GroundPosition>(entity).expect("placed").0;
            assert!(at.distance(spot) < 2.5, "stopped at {at}");
            cells.push(cell_of(at));
        }
        cells.sort_by_key(|c| (c.x, c.y));
        cells.dedup();
        assert_eq!(cells.len(), 3);
    }

    #[test]
    fn a_unit_can_hit_every_kind_of_monster_however_wide_its_body() {
        for kind in MonsterKind::ALL {
            let mut app = running_app(Terrain::Bare);
            let worker = villagers(&mut app)[0];
            app.world_mut()
                .entity_mut(worker)
                .insert(Health::full(10_000.0));
            move_to(&mut app, worker, Vec2::new(-50.0, 10.0));
            let enemy = app
                .world_mut()
                .spawn(fresh(kind, Vec2::new(-56.0, 14.0)))
                .id();
            order(&mut app, vec![worker], Target::Thing(enemy));
            for _ in 0..200 {
                app.update();
            }
            let lost = kind.stats().health - health(&app, enemy);
            assert!(lost >= 3.0 * VILLAGER_HIT_DAMAGE, "{kind:?} lost {lost}");
        }
    }

    #[test]
    fn a_villager_sent_at_a_grunt_chases_it_and_hits_it_a_point_a_swing() {
        let mut app = running_app(Terrain::Bare);
        let worker = villagers(&mut app)[0];
        // Hardy enough to outlast the grunt's blows.
        app.world_mut()
            .entity_mut(worker)
            .insert(Health::full(1000.0));
        move_to(&mut app, worker, Vec2::new(-50.0, 10.0));
        let enemy = grunt(&mut app, Vec2::new(-60.0, 20.0), 100.0);
        order(&mut app, vec![worker], Target::Thing(enemy));

        let mut first_hit = None;
        let mut last = health(&app, enemy);
        for frame in 0..200_u16 {
            app.update();
            let now = health(&app, enemy);
            if (now - last).abs() > f32::EPSILON {
                assert!(
                    (last - now - VILLAGER_HIT_DAMAGE).abs() < f32::EPSILON,
                    "one blow took {} off",
                    last - now
                );
                first_hit.get_or_insert(frame);
            }
            last = now;
        }

        let first_hit = first_hit.expect("the villager caught up and hit the grunt");
        let fighting = villager(&app, worker);
        assert_eq!(fighting.task, Task::Attack { enemy });
        assert!(fighting.working);
        let swinging_secs = STEP.as_secs_f32() * f32::from(200 - first_hit);
        let blows = (100.0 - last) / VILLAGER_HIT_DAMAGE;
        let expected = (swinging_secs / VILLAGER_SWING_SECS).floor() + 1.0;
        assert!(
            (blows - expected).abs() <= 1.0,
            "{blows} blows in {swinging_secs} s"
        );
        let apart = app
            .world()
            .get::<GroundPosition>(worker)
            .expect("placed")
            .0
            .distance(app.world().get::<GroundPosition>(enemy).expect("placed").0);
        assert!(apart <= 1.5, "fighting {apart} m away");
    }

    #[test]
    fn a_villager_whose_grunt_falls_takes_on_the_next_then_stands_idle() {
        let mut app = running_app(Terrain::Bare);
        let worker = villagers(&mut app)[0];
        move_to(&mut app, worker, Vec2::new(-60.0, 20.0));
        let first = grunt(&mut app, Vec2::new(-60.5, 20.0), 1.0);
        let second = grunt(&mut app, Vec2::new(-64.0, 22.0), 1.0);
        let far = grunt(&mut app, Vec2::new(60.0, -20.0), 100.0);
        order(&mut app, vec![worker], Target::Thing(first));

        run_for(&mut app, Duration::from_secs(1));
        assert!(app.world().get::<Fallen>(first).is_some());
        assert_eq!(villager(&app, worker).task, Task::Attack { enemy: second });

        run_for(&mut app, Duration::from_secs(5));
        assert!(app.world().get::<Fallen>(second).is_some());
        assert_eq!(villager(&app, worker).task, Task::Idle);
        assert!((health(&app, far) - 100.0).abs() < f32::EPSILON);
    }

    #[test]
    fn switching_to_another_resource_drops_the_load() {
        let mut app = running_app(Terrain::Bare);
        let tree = plant(
            &mut app,
            building_cell(IVec2::new(5, 0)),
            ResourceKind::Wood,
        );
        let rock = plant(
            &mut app,
            building_cell(IVec2::new(0, 8)),
            ResourceKind::Stone,
        );
        let worker = villagers(&mut app)[0];
        order(&mut app, vec![worker], Target::Thing(tree));
        run_for(&mut app, Duration::from_secs(10));
        assert!(villager(&app, worker).carrying.is_some());

        order(&mut app, vec![worker], Target::Thing(rock));
        app.update();
        assert!(villager(&app, worker).carrying.is_none());
    }
}
