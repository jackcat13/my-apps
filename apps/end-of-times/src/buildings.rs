//! What skills let the player put up beside farms: the three camps where villagers unload, the
//! barracks that trains fighters, and the palisade. Their numbers are in `balance.rs`.
//!
//! All of them start as a construction site with one point of health that villagers build up
//! (`economy.rs`), and stand in the monsters' way from the moment they are laid out: monsters
//! break through a palisade rather than walk a long way round, and go for a camp or barracks only
//! when nothing else leads to the Town center (`nav.rs`). The player's own units walk round camps
//! and barracks and straight through a palisade.
//!
//! What is brought to nothing is gone: nothing repairs, sells or replaces it.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::balance::{
    BARRACKS, CAMP, FIGHTER_COST, FIGHTER_HEALTH, FIGHTER_TRAIN_TIME, PALISADE, StructureStats,
};
use crate::crowd::Crowd;
use crate::economy::{
    Farm, MAX_TRAINING_QUEUE, ResourceKind, Role, Route, Spots, Stock, Task, Training, Unit,
    fighter, site_fits, walk_to,
};
use crate::iso::GroundPosition;
use crate::monsters::Enemy;
use crate::nav::{Footprint, Goal, NavGrid, STRAIGHT, Side, cell_centre, cell_of};
use crate::run::{AppState, Health, Simulation};
use crate::skills::{Stat, Upgrades};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Structure {
    MiningCamp,
    FoodStorage,
    LumberjackCamp,
    Barracks,
    /// One 1 m section.
    Palisade,
}

impl Structure {
    #[cfg(test)]
    pub(crate) const ALL: [Self; 5] = [
        Self::MiningCamp,
        Self::FoodStorage,
        Self::LumberjackCamp,
        Self::Barracks,
        Self::Palisade,
    ];

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::MiningCamp => "Mining camp",
            Self::FoodStorage => "Food storage",
            Self::LumberjackCamp => "Lumberjack camp",
            Self::Barracks => "Barracks",
            Self::Palisade => "Palisade",
        }
    }

    pub(crate) const fn stats(self) -> &'static StructureStats {
        match self {
            Self::MiningCamp | Self::FoodStorage | Self::LumberjackCamp => &CAMP,
            Self::Barracks => &BARRACKS,
            Self::Palisade => &PALISADE,
        }
    }

    /// The skill effect that lets the player build it.
    pub(crate) const fn unlocked_by(self) -> Stat {
        match self {
            Self::MiningCamp => Stat::MiningCamp,
            Self::FoodStorage => Stat::FoodStorage,
            Self::LumberjackCamp => Stat::LumberjackCamp,
            Self::Barracks => Stat::Barracks,
            Self::Palisade => Stat::PalisadeWall,
        }
    }

    /// Whether villagers can unload `kind` there.
    pub(crate) const fn takes(self, kind: ResourceKind) -> bool {
        match self {
            Self::MiningCamp => matches!(
                kind,
                ResourceKind::Stone
                    | ResourceKind::Coal
                    | ResourceKind::Copper
                    | ResourceKind::Iron
                    | ResourceKind::Gold
            ),
            Self::FoodStorage => matches!(kind, ResourceKind::Food),
            Self::LumberjackCamp => matches!(kind, ResourceKind::Wood),
            Self::Barracks | Self::Palisade => false,
        }
    }

    /// Whether the player's own units have to walk round it.
    const fn is_solid(self) -> bool {
        !matches!(self, Self::Palisade)
    }

    /// How much longer a way through one cell of it is to a monster ([`NavGrid::raise`]).
    const fn toll(self) -> u32 {
        self.stats().detour_m * STRAIGHT
    }

    /// The cells it would cover with its corner at `min`.
    pub(crate) fn footprint(self, min: IVec2) -> Footprint {
        Footprint::square(min, self.stats().cells)
    }
}

/// Something the player put up, a construction site until it is built.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub(crate) struct Building {
    pub(crate) kind: Structure,
    /// From 0 when laid out to 1 when built.
    progress: f32,
}

impl Building {
    pub(crate) const fn site(kind: Structure) -> Self {
        Self {
            kind,
            progress: 0.0,
        }
    }

    pub(crate) fn is_built(self) -> bool {
        self.progress >= 1.0
    }

    pub(crate) const fn progress(self) -> f32 {
        self.progress
    }

    /// One villager works on it for `seconds`: it gains health as it goes up, on top of whatever
    /// monsters have left it.
    pub(crate) fn build(&mut self, seconds: f32, health: &mut Health) {
        let before = self.progress;
        self.progress = (before + seconds / self.kind.stats().build_secs).min(1.0);
        let gained = (health.max - SITE_HEALTH) * (self.progress - before);
        health.current = (health.current + gained).min(health.max);
    }
}

/// A construction site's health before anyone has worked on it.
const SITE_HEALTH: f32 = 1.0;

/// Fighters paid for and waiting to be trained at one barracks.
#[derive(Component, Debug)]
pub(crate) struct FighterTraining(pub(crate) Training);

/// Lays out a building with its corner cell at each of `sites` in turn, for as long as they fit
/// and the stock can pay, and sends `builders` to build them.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub(crate) struct PlaceBuilding {
    pub(crate) kind: Structure,
    pub(crate) sites: Vec<IVec2>,
    pub(crate) builders: Vec<Entity>,
}

/// Queues a fighter at that barracks, if the stock can pay for it.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TrainFighter {
    pub(crate) barracks: Entity,
}

/// Owns laying out and losing buildings, and training fighters. Added by `run::RunPlugin`.
#[derive(Debug, Default)]
pub(crate) struct BuildingsPlugin;

impl Plugin for BuildingsPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<PlaceBuilding>()
            .add_message::<TrainFighter>()
            .add_systems(
                Update,
                (clear_ruins, place_buildings, queue_fighters, train_fighters)
                    .chain()
                    .in_set(Simulation)
                    .run_if(in_state(AppState::InRun)),
            );
    }
}

/// A `kind` at `footprint` that no one has worked on yet. Its cells still have to be raised in
/// the [`NavGrid`].
pub(crate) fn site(kind: Structure, footprint: Footprint) -> impl Bundle {
    (
        Building::site(kind),
        Health {
            current: SITE_HEALTH,
            max: kind.stats().health,
        },
        footprint,
        GroundPosition(footprint.centre()),
        DespawnOnExit(AppState::InRun),
    )
}

type Movers = (
    Entity,
    &'static mut Unit,
    &'static mut Route,
    &'static GroundPosition,
);

/// The ground sites are laid out on, and what may be in the way there.
#[derive(SystemParam)]
struct Ground<'w, 's> {
    grid: ResMut<'w, NavGrid>,
    crowd: Res<'w, Crowd>,
    farms: Query<'w, 's, &'static Footprint, With<Farm>>,
    enemies: Query<'w, 's, &'static GroundPosition, With<Enemy>>,
}

impl Ground<'_, '_> {
    /// Whether a site fits there, with no monster standing on it.
    fn fits(&self, footprint: Footprint) -> bool {
        let overrun = |at: &GroundPosition| footprint.contains(cell_of(at.0));
        !self.enemies.iter().any(overrun)
            && site_fits(&self.grid, self.farms.iter().copied(), footprint)
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn place_buildings(
    mut commands: Commands,
    mut requests: MessageReader<PlaceBuilding>,
    upgrades: Res<Upgrades>,
    mut stock: ResMut<Stock>,
    mut ground: Ground,
    mut units: Query<Movers>,
) {
    for request in requests.read() {
        let kind = request.kind;
        if !upgrades.has(kind.unlocked_by()) {
            continue;
        }
        let mut laid: Vec<(Entity, Footprint)> = Vec::new();
        for &min in &request.sites {
            let footprint = kind.footprint(min);
            if !ground.fits(footprint) || !stock.spend(kind.stats().cost) {
                continue;
            }
            ground.grid.raise(footprint, kind.toll(), kind.is_solid());
            let mut entity = commands.spawn(site(kind, footprint));
            if kind == Structure::Barracks {
                entity.insert(FighterTraining(Training::lasting(FIGHTER_TRAIN_TIME)));
            }
            laid.push((entity.id(), footprint));
        }
        if laid.is_empty() {
            continue;
        }
        if kind.is_solid() {
            make_way(&ground.grid, &mut units);
        }
        let mut spots = Spots::new(&ground.grid, &ground.crowd);
        let mut open = laid.clone();
        for &builder in &request.builders {
            let Ok((_, mut unit, mut route, position)) = units.get_mut(builder) else {
                continue;
            };
            if unit.role != Role::Villager {
                continue;
            }
            // One section each while there are enough of them, the nearest first.
            if open.is_empty() {
                open.clone_from(&laid);
            }
            let nearest = open
                .iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| {
                    let away = |footprint: &Footprint| footprint.centre().distance(position.0);
                    away(&a.1).total_cmp(&away(&b.1))
                })
                .map(|(index, _)| index);
            let Some(index) = nearest else {
                continue;
            };
            let (site, footprint) = open.swap_remove(index);
            unit.take_up(Task::Build { site });
            if !spots.walk_beside(builder, position.0, footprint, &mut route) {
                unit.take_up(Task::Idle);
            }
        }
    }
}

/// Sends units standing where something solid has just been laid out off it, and finds those
/// whose way it cuts a new one.
fn make_way(grid: &NavGrid, units: &mut Query<Movers>) {
    for (_, _, mut route, position) in units {
        let mut from = position.0;
        let trapped = !grid.is_free(cell_of(from));
        let cut = route.0.iter().any(|&next| {
            let clear = grid.clear_line_for(Side::Own, from, next);
            from = next;
            !clear
        });
        if !trapped && !cut {
            continue;
        }
        let goal = Goal::Cell(cell_of(from));
        if !walk_to(grid, position.0, goal, &mut route) {
            route.0.clear();
        }
    }
}

/// Clears away what monsters have broken, opening the way it blocked.
fn clear_ruins(
    mut commands: Commands,
    mut grid: ResMut<NavGrid>,
    buildings: Query<(Entity, &Building, &Health, &Footprint)>,
) {
    for (entity, building, health, &footprint) in &buildings {
        if health.current <= 0.0 {
            grid.raze(footprint, building.kind.is_solid());
            commands.entity(entity).despawn();
        }
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn queue_fighters(
    mut requests: MessageReader<TrainFighter>,
    upgrades: Res<Upgrades>,
    mut stock: ResMut<Stock>,
    mut barracks: Query<(&Building, &mut FighterTraining)>,
) {
    for request in requests.read() {
        let Ok((building, mut training)) = barracks.get_mut(request.barracks) else {
            continue;
        };
        if building.is_built()
            && upgrades.has(Stat::Fighter)
            && training.0.queued < MAX_TRAINING_QUEUE
            && stock.spend(FIGHTER_COST)
        {
            training.0.queued += 1;
        }
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn train_fighters(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<NavGrid>,
    mut barracks: Query<(&mut FighterTraining, &Footprint)>,
) {
    for (mut training, footprint) in &mut barracks {
        if !training.0.finishes_one(time.delta()) {
            continue;
        }
        // Out of the side nearest the camera, where the new fighter is seen.
        let door = footprint
            .ring()
            .filter(|&cell| grid.is_free(cell))
            .max_by(|&a, &b| cell_centre(a).y.total_cmp(&cell_centre(b).y))
            .or_else(|| grid.nearest_free(cell_of(footprint.centre()), 8));
        if let Some(cell) = door {
            commands.spawn(fighter(cell_centre(cell), Health::full(FIGHTER_HEALTH)));
        }
    }
}

#[cfg(test)]
mod tests {
    use core::time::Duration;

    use bevy::prelude::*;

    use super::{Building, FighterTraining, PlaceBuilding, Structure, TrainFighter, site};
    use crate::balance::{
        BARRACKS, CAMP, FIGHTER_DAMAGE, FIGHTER_TRAIN_TIME, GRUNT, PALISADE, StructureStats,
    };
    use crate::economy::{
        CARRY_CAPACITY, Order, ResourceKind, Role, Stock, Target, Task, Unit, VILLAGER_HIT_DAMAGE,
        VILLAGER_SWING_SECS, VILLAGER_WALK_SPEED_M, deposit, fighter,
    };
    use crate::iso::GroundPosition;
    use crate::map::Deposit;
    use crate::monsters::{MonsterKind, fresh};
    use crate::nav::{Footprint, NavGrid, cell_centre, cell_of};
    use crate::run::{Fallen, Health};
    use crate::skills::{Stat, Upgrades};
    use crate::testing::{ground, health, run_for, run_with};

    const FULL_STOCK: u32 = 10_000;

    fn everything_unlocked() -> Upgrades {
        let mut unlocks: Vec<Stat> = Structure::ALL.map(Structure::unlocked_by).to_vec();
        unlocks.push(Stat::Fighter);
        Upgrades::of(&unlocks, &[])
    }

    /// Far enough from the Town center and its spawn ring for nothing else to interfere.
    fn yard(x: i32, y: i32) -> IVec2 {
        cell_of(Vec2::new(20.0, 0.0)) + IVec2::new(x, y)
    }

    fn villagers(app: &mut App) -> Vec<Entity> {
        app.world_mut()
            .query_filtered::<Entity, With<Unit>>()
            .iter(app.world())
            .collect()
    }

    /// One villager standing at `cell`; the others are gone.
    fn lone_villager(app: &mut App, cell: IVec2) -> Entity {
        let all = villagers(app);
        for &other in &all[1..] {
            app.world_mut().despawn(other);
        }
        app.world_mut()
            .get_mut::<GroundPosition>(all[0])
            .expect("placed")
            .0 = cell_centre(cell);
        app.update();
        all[0]
    }

    fn place(app: &mut App, kind: Structure, sites: &[IVec2], builders: &[Entity]) {
        app.world_mut().write_message(PlaceBuilding {
            kind,
            sites: sites.to_vec(),
            builders: builders.to_vec(),
        });
        app.update();
        app.update();
    }

    fn buildings(app: &mut App) -> Vec<(Entity, Building)> {
        app.world_mut()
            .query::<(Entity, &Building)>()
            .iter(app.world())
            .map(|(entity, building)| (entity, *building))
            .collect()
    }

    fn stock(app: &App, kind: ResourceKind) -> u32 {
        app.world().resource::<Stock>().get(kind)
    }

    /// Puts up a finished `kind` with its corner at `min`.
    fn standing(app: &mut App, kind: Structure, min: IVec2) -> Entity {
        place(app, kind, &[min], &[]);
        let (entity, mut building) = buildings(app).pop().expect("laid out");
        let mut full = *app.world().get::<Health>(entity).expect("has health");
        building.build(kind.stats().build_secs, &mut full);
        assert!(building.is_built());
        app.world_mut().entity_mut(entity).insert((building, full));
        entity
    }

    fn monster(app: &mut App, ground: Vec2, health: f32) -> Entity {
        app.world_mut()
            .spawn(fresh(MonsterKind::Grunt, ground))
            .insert(Health::full(health))
            .id()
    }

    #[test]
    fn nothing_is_built_before_its_skill_is_bought() {
        for kind in Structure::ALL {
            let mut app = run_with(Upgrades::of(&[], &[]));
            place(&mut app, kind, &[yard(0, 0)], &[]);
            assert!(buildings(&mut app).is_empty(), "{kind:?} went up");

            let mut app = run_with(Upgrades::of(&[kind.unlocked_by()], &[]));
            place(&mut app, kind, &[yard(0, 0)], &[]);
            assert_eq!(buildings(&mut app).len(), 1, "{kind:?}");
        }
    }

    #[test]
    fn a_building_costs_what_its_numbers_say_and_is_refused_without_it() {
        for kind in Structure::ALL {
            let mut app = run_with(everything_unlocked());
            place(&mut app, kind, &[yard(0, 0)], &[]);
            for &(resource, amount) in kind.stats().cost {
                assert_eq!(stock(&app, resource), FULL_STOCK - amount);
            }

            app.world_mut().resource_mut::<Stock>().fill(0);
            place(&mut app, kind, &[yard(8, 0)], &[]);
            assert_eq!(buildings(&mut app).len(), 1, "a {kind:?} went up for free");
        }
    }

    #[test]
    fn a_building_is_refused_on_another_one_or_on_a_monster() {
        let mut app = run_with(everything_unlocked());
        monster(&mut app, cell_centre(yard(8, 1)), 1000.0);
        place(
            &mut app,
            Structure::MiningCamp,
            &[yard(0, 0), yard(1, 1), yard(8, 1)],
            &[],
        );
        assert_eq!(buildings(&mut app).len(), 1);
        assert_eq!(
            stock(&app, ResourceKind::Wood),
            FULL_STOCK - CAMP.cost[0].1,
            "a refused site must cost nothing"
        );
    }

    #[test]
    fn a_villager_builds_a_camp_in_its_time_and_a_second_one_halves_it() {
        let halfway = Duration::from_secs_f32(CAMP.build_secs * 0.5 + 2.0);
        for (builders, done) in [(1, false), (2, true)] {
            let mut app = run_with(everything_unlocked());
            let crew = &villagers(&mut app)[..builders];
            for &one in crew {
                app.world_mut()
                    .get_mut::<GroundPosition>(one)
                    .expect("placed")
                    .0 = cell_centre(yard(-1, 0));
            }
            app.update();
            place(&mut app, Structure::MiningCamp, &[yard(0, 0)], crew);
            run_for(&mut app, halfway);
            let (camp, building) = buildings(&mut app)[0];
            assert_eq!(building.is_built(), done, "{builders} builders");
            if !done {
                run_for(&mut app, halfway);
                assert!(buildings(&mut app)[0].1.is_built());
            }
            assert!((health(&app, camp) - CAMP.health).abs() < 0.01);
        }
    }

    #[test]
    fn nothing_goes_up_without_a_villager_working_on_it() {
        for kind in Structure::ALL {
            let mut app = run_with(everything_unlocked());
            place(&mut app, kind, &[yard(0, 0)], &[]);
            run_for(
                &mut app,
                Duration::from_secs_f32(kind.stats().build_secs + 2.0),
            );
            let (_, building) = buildings(&mut app)[0];
            assert!(building.progress() <= 0.0, "{kind:?} built itself");
        }
    }

    #[test]
    fn a_site_gains_health_as_it_goes_up_on_top_of_what_monsters_left_it() {
        let mut building = Building::site(Structure::Barracks);
        let mut left = Health {
            current: 1.0,
            max: BARRACKS.health,
        };
        building.build(BARRACKS.build_secs / 2.0, &mut left);
        assert!((left.current - f32::midpoint(1.0, BARRACKS.health)).abs() < 0.01);

        left.current -= 50.0;
        building.build(BARRACKS.build_secs, &mut left);
        assert!(building.is_built());
        assert!((left.current - (BARRACKS.health - 50.0)).abs() < 0.01);
    }

    #[test]
    fn units_standing_where_a_camp_is_laid_out_step_off_it() {
        let mut app = run_with(everything_unlocked());
        let inside = lone_villager(&mut app, yard(0, 0));
        place(&mut app, Structure::FoodStorage, &[yard(0, 0)], &[]);
        run_for(&mut app, Duration::from_secs(3));
        let at = cell_of(ground(&app, inside));
        assert!(!Structure::FoodStorage.footprint(yard(0, 0)).contains(at));
    }

    #[test]
    fn each_builder_takes_a_palisade_section_of_its_own_then_the_next() {
        let mut app = run_with(everything_unlocked());
        let crew = villagers(&mut app);
        for (i, &one) in crew.iter().enumerate() {
            let x = i32::try_from(i).expect("three villagers");
            app.world_mut()
                .get_mut::<GroundPosition>(one)
                .expect("placed")
                .0 = cell_centre(yard(x * 2, -1));
        }
        app.update();
        let sections: Vec<IVec2> = (0..6).map(|x| yard(x, 0)).collect();
        place(&mut app, Structure::Palisade, &sections, &crew);
        let mut sites: Vec<Entity> = crew
            .iter()
            .filter_map(|&one| match app.world().get::<Unit>(one)?.task {
                Task::Build { site } => Some(site),
                _ => None,
            })
            .collect();
        sites.sort();
        sites.dedup();
        assert_eq!(sites.len(), crew.len());

        // Two each, with a while to walk between them.
        run_for(
            &mut app,
            Duration::from_secs_f32(PALISADE.build_secs * 2.0 + 6.0),
        );
        assert!(buildings(&mut app).iter().all(|(_, one)| one.is_built()));
    }

    #[test]
    fn a_broken_building_is_cleared_away_and_its_ground_opens() {
        let mut app = run_with(everything_unlocked());
        let camp = standing(&mut app, Structure::MiningCamp, yard(0, 0));
        assert!(!app.world().resource::<NavGrid>().is_free(yard(1, 1)));
        app.world_mut()
            .get_mut::<Health>(camp)
            .expect("has health")
            .current = 0.0;
        app.update();
        app.update();
        assert!(app.world().get_entity(camp).is_err());
        assert!(app.world().resource::<NavGrid>().is_free(yard(1, 1)));
    }

    /// Wood brought in by one villager felling a tree two cells from a lumberjack camp, far from
    /// the Town center, in `time`; the camp built or still a site, or a camp for something else.
    fn wood_brought_in(app: &mut App, time: Duration) -> u32 {
        let worker = lone_villager(app, yard(3, -1));
        let tree = Deposit {
            cell: yard(4, 0),
            kind: ResourceKind::Wood,
        };
        app.world_mut()
            .resource_mut::<NavGrid>()
            .block(Footprint::cell(tree.cell));
        let tree = app.world_mut().spawn(deposit(tree)).id();
        app.world_mut().write_message(Order {
            villagers: vec![worker],
            target: Target::Thing(tree),
        });
        let before = stock(app, ResourceKind::Wood);
        run_for(app, time);
        stock(app, ResourceKind::Wood) - before
    }

    /// Time to chop one load, with a few seconds to spare for a short walk.
    fn one_load(factor: f32) -> Duration {
        let rate = ResourceKind::Wood.gather_rate() * factor;
        #[expect(clippy::cast_precision_loss, reason = "a load is a handful of units")]
        let load = CARRY_CAPACITY as f32;
        Duration::from_secs_f32(load / rate + 4.0)
    }

    #[test]
    fn villagers_unload_at_a_nearby_camp_only_once_built_and_only_what_it_takes() {
        let mut app = run_with(everything_unlocked());
        standing(&mut app, Structure::LumberjackCamp, yard(0, 0));
        assert_eq!(wood_brought_in(&mut app, one_load(1.0)), CARRY_CAPACITY);

        let mut app = run_with(everything_unlocked());
        place(&mut app, Structure::LumberjackCamp, &[yard(0, 0)], &[]);
        assert_eq!(wood_brought_in(&mut app, one_load(1.0)), 0, "at a site");

        let mut app = run_with(everything_unlocked());
        standing(&mut app, Structure::MiningCamp, yard(0, 0));
        assert_eq!(wood_brought_in(&mut app, one_load(1.0)), 0, "at a mine");
    }

    #[test]
    fn every_resource_has_exactly_one_camp() {
        for kind in ResourceKind::ALL {
            let camps = Structure::ALL.iter().filter(|one| one.takes(kind)).count();
            assert_eq!(camps, 1, "{}", kind.name());
        }
    }

    #[test]
    fn the_logging_skill_brings_wood_in_faster() {
        let time = one_load(2.0);
        for (skill, brought) in [
            (Stat::LoggingSpeed, CARRY_CAPACITY),
            (Stat::MiningSpeed, 0),
            (Stat::HarvestingSpeed, 0),
        ] {
            let mut app = run_with(Upgrades::of(&[Stat::LumberjackCamp], &[(skill, 100.0)]));
            standing(&mut app, Structure::LumberjackCamp, yard(0, 0));
            assert_eq!(wood_brought_in(&mut app, time), brought, "{skill:?}");
        }
    }

    #[test]
    fn the_speed_skill_makes_each_kind_of_unit_walk_faster() {
        for role in Role::ALL {
            for bonus in [0.0, 50.0] {
                let mut app = run_with(Upgrades::of(
                    &[],
                    &[
                        (Stat::VillagerWalkSpeed, bonus),
                        (Stat::FighterWalkSpeed, bonus),
                    ],
                ));
                let unit = lone_villager(&mut app, yard(0, 0));
                app.world_mut().get_mut::<Unit>(unit).expect("a unit").role = role;
                app.world_mut().write_message(Order {
                    villagers: vec![unit],
                    target: Target::Ground(cell_centre(yard(15, 0))),
                });
                app.update();
                let start = ground(&app, unit);
                run_for(&mut app, Duration::from_secs(4));
                let walked = ground(&app, unit).distance(start);
                let expected = 4.0 * VILLAGER_WALK_SPEED_M * (1.0 + bonus / 100.0);
                assert!(
                    (walked - expected).abs() < 0.3,
                    "{role:?} at +{bonus}% walked {walked} m, not {expected}"
                );
            }
        }
    }

    #[test]
    fn attack_skills_add_to_each_blow_of_their_own_kind_of_unit() {
        let upgrades = Upgrades::of(
            &[],
            &[(Stat::VillagerAttack, 3.0), (Stat::FighterAttack, 8.0)],
        );
        let villager = Role::Villager.damage(&upgrades);
        let armed = Role::Fighter.damage(&upgrades);
        assert!((villager - (VILLAGER_HIT_DAMAGE + 3.0)).abs() < f32::EPSILON);
        assert!((armed - (FIGHTER_DAMAGE + 8.0)).abs() < f32::EPSILON);

        let mut app = run_with(upgrades);
        let hitter = lone_villager(&mut app, yard(0, 0));
        let target = monster(&mut app, cell_centre(yard(1, 0)), 1000.0);
        app.world_mut().write_message(Order {
            villagers: vec![hitter],
            target: Target::Thing(target),
        });
        run_for(&mut app, Duration::from_secs_f32(VILLAGER_SWING_SECS * 1.6));
        let lost = 1000.0 - health(&app, target);
        assert!((lost - 4.0).abs() < 0.01, "took {lost}");
    }

    #[test]
    fn a_barracks_trains_the_fighters_paid_for_and_only_once_built() {
        let mut app = run_with(everything_unlocked());
        let before = villagers(&mut app).len();
        place(&mut app, Structure::Barracks, &[yard(0, 0)], &[]);
        let (barracks, _) = buildings(&mut app)[0];
        app.world_mut().write_message(TrainFighter { barracks });
        app.update();
        assert_eq!(stock(&app, ResourceKind::Food), FULL_STOCK, "at a site");

        let (_, mut building) = buildings(&mut app)[0];
        building.build(BARRACKS.build_secs, &mut Health::full(BARRACKS.health));
        app.world_mut().entity_mut(barracks).insert(building);
        for _ in 0..7 {
            app.world_mut().write_message(TrainFighter { barracks });
        }
        app.update();
        app.update();
        let queued = app
            .world()
            .get::<FighterTraining>(barracks)
            .expect("trains")
            .0
            .queued;
        assert_eq!(queued, 5, "the queue is as long as the Town center's");
        assert_eq!(stock(&app, ResourceKind::Food), FULL_STOCK - 5 * 80);
        assert_eq!(stock(&app, ResourceKind::Wood), FULL_STOCK - 250 - 5 * 40);

        run_for(&mut app, FIGHTER_TRAIN_TIME + Duration::from_secs(1));
        assert_eq!(villagers(&mut app).len(), before + 1);
        let fighters = app
            .world_mut()
            .query::<&Unit>()
            .iter(app.world())
            .filter(|unit| unit.role == Role::Fighter)
            .count();
        assert_eq!(fighters, 1);
    }

    #[test]
    fn an_idle_fighter_takes_on_a_monster_that_comes_close_and_a_villager_does_not() {
        for (away, fights) in [(6.0, true), (12.0, false)] {
            let mut app = run_with(everything_unlocked());
            let bystander = lone_villager(&mut app, yard(0, -3));
            let guard = app
                .world_mut()
                .spawn(fighter(cell_centre(yard(0, 0)), Health::full(1000.0)))
                .id();
            let target = monster(
                &mut app,
                cell_centre(yard(0, 0)) + Vec2::new(away, 0.0),
                1000.0,
            );
            app.update();
            app.update();
            let task = |one| app.world().get::<Unit>(one).expect("a unit").task;
            assert_eq!(
                task(guard) == Task::Attack { enemy: target },
                fights,
                "{away} m away"
            );
            assert_eq!(task(bystander), Task::Idle);
        }
    }

    #[test]
    fn a_fighter_wears_a_grunt_down_and_lives() {
        let mut app = run_with(everything_unlocked());
        lone_villager(&mut app, yard(0, -9));
        let guard = app
            .world_mut()
            .spawn(fighter(cell_centre(yard(0, 0)), Health::full(50.0)))
            .id();
        let target = monster(&mut app, cell_centre(yard(2, 0)), GRUNT.health);
        for _ in 0..300 {
            app.update();
            if app
                .world()
                .get_entity(target)
                .is_ok_and(|it| it.contains::<Fallen>())
            {
                break;
            }
        }
        assert!(
            !app.world()
                .get_entity(target)
                .is_ok_and(|it| !it.contains::<Fallen>()),
            "the grunt still stands"
        );
        assert!(health(&app, guard) > 0.0);
    }

    #[test]
    fn a_villager_out_of_health_is_gone() {
        let mut app = run_with(everything_unlocked());
        let doomed = lone_villager(&mut app, yard(0, 0));
        app.world_mut()
            .get_mut::<Health>(doomed)
            .expect("has health")
            .current = 0.0;
        app.update();
        app.update();
        assert_eq!(villagers(&mut app), Vec::<Entity>::new());
    }

    #[test]
    fn a_site_starts_with_a_single_point_of_health() {
        let stats: &StructureStats = Structure::Palisade.stats();
        let mut world = World::new();
        let laid = world
            .spawn(site(
                Structure::Palisade,
                Structure::Palisade.footprint(IVec2::ZERO),
            ))
            .id();
        let health = world.get::<Health>(laid).expect("has health");
        assert!((health.current - 1.0).abs() < f32::EPSILON);
        assert!((health.max - stats.health).abs() < f32::EPSILON);
    }
}
