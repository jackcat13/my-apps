//! What besieges the Town center: grunts from the first age on, brutes among them in Middle age,
//! and the Scavenger, the boss that comes once a Middle age run. Their numbers are in
//! `balance.rs`.
//!
//! A monster makes for the Town center along the flow field (`nav.rs`), then straight in for the
//! last few metres, and strikes it once a second. Where the player's buildings or palisades stand
//! in its way and going round is too long, it breaks through whatever is in front of it.
//!
//! A monster that is hit turns on whoever hit it first ([`Enemy::hit_by`]): it follows that unit
//! and strikes it until the unit dies or gets away ([`PURSUIT_M`]), then makes for the Town
//! center again. It never picks a fight itself.

use core::f32::consts::TAU;
use core::time::Duration;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::balance::{
    BRUTE, BRUTE_EVERY, GRUNT, GRUNT_GROWTH_PER_MINUTE, GRUNT_WALK_SPEED_M, MONSTER_UNIT_REACH_M,
    MonsterStats, PURSUIT_M, SCAVENGER, SCAVENGER_ARRIVAL,
};
use crate::buildings::Building;
use crate::crowd::{Anchored, Body, Crowd, Walker};
use crate::economy::{Facing, Unit};
use crate::iso::{GroundPosition, square_distance};
use crate::nav::{FlowField, Footprint, NavGrid, Side, Way};
use crate::run::{
    AppState, BUILDING_FOOTPRINT_HALF_M, Fallen, GameSave, Health, RunEssence, TownCenter,
};
use crate::skills::{Stat, Upgrades};

/// How close to striking range counts as there, in metres: a monster stopped on that line by
/// float arithmetic can sit a hair outside it.
const ARRIVAL_TOLERANCE_M: f32 = 1e-3;
/// Closer to the Town center than this (as [`square_distance`]), a monster walks straight in
/// instead of along the flow field, so a pack spreads along the wall. Nothing the player builds
/// fits this close (`buildings.rs`).
const STRAIGHT_IN_M: f32 = BUILDING_FOOTPRINT_HALF_M + 2.9;
/// How long a monster's swing takes, from drawing back to the blow landing: the attack clips'
/// length (6 frames at 12 fps, checked by a `world.rs` test). The first swing starts the moment a
/// monster reaches what it strikes.
pub(crate) const ENEMY_STRIKE_TIME: Duration = Duration::from_millis(500);
/// From one blow to the next. A monster stands idle for whatever of it the swing leaves over.
const ENEMY_STRIKE_INTERVAL: Duration = Duration::from_secs(1);
const _: () = assert!(
    ENEMY_STRIKE_TIME.as_nanos() <= ENEMY_STRIKE_INTERVAL.as_nanos(),
    "a swing has to fit between two blows"
);
/// How long, in seconds, the first grunt of a run takes to reach the building from its spawn
/// ring — the time the player gets to start building before anything arrives. Drives
/// [`ENEMY_SPAWN_RADIUS`] below; the ground and the camera's pan range are in turn sized off
/// that radius.
const ENEMY_ARRIVAL_TIME_SECS: f32 = 120.0;
/// In metres from the building's centre. `pub(crate)` so `world.rs` can size the ground and
/// `camera.rs` the pan range off it without repeating the distance.
pub(crate) const ENEMY_SPAWN_RADIUS: f32 = GRUNT_WALK_SPEED_M * ENEMY_ARRIVAL_TIME_SECS;
/// Fastest the spawn interval ever ramps down to, no matter how long the run lasts.
const MIN_SPAWN_INTERVAL: Duration = Duration::from_millis(400);
const INITIAL_SPAWN_INTERVAL: Duration = Duration::from_secs(3);
/// How much the spawn interval shortens per second survived — a steady ramp standing in for
/// the design doc's "mixed ramp/dip" pacing; the dip part is deferred past this first slice.
const SPAWN_RAMP_PER_SECOND: Duration = Duration::from_millis(30);
/// Scatters spawn angles around the building without a real RNG dependency, the same trick
/// `menu.rs` uses for its ambient star/ember placement.
const SCATTER_STEP: f32 = 0.618_034;

/// The kinds of monster, each with its own look (`world.rs`) and numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub(crate) enum MonsterKind {
    #[default]
    Grunt,
    Brute,
    /// The boss.
    Scavenger,
}

impl MonsterKind {
    #[cfg(test)]
    pub(crate) const ALL: [Self; 3] = [Self::Grunt, Self::Brute, Self::Scavenger];

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Grunt => "Grunt",
            Self::Brute => "Brute",
            Self::Scavenger => "The Scavenger",
        }
    }

    /// Whether it is a boss: massive, announced and given a bar of its own (`boss_bar.rs`), and
    /// worth its essence the moment it falls.
    pub(crate) const fn is_boss(self) -> bool {
        match self {
            Self::Grunt | Self::Brute => false,
            Self::Scavenger => true,
        }
    }

    pub(crate) const fn stats(self) -> &'static MonsterStats {
        match self {
            Self::Grunt => &GRUNT,
            Self::Brute => &BRUTE,
            Self::Scavenger => &SCAVENGER,
        }
    }

    /// What it has when it appears `elapsed` into the run. Only grunts grow.
    fn health(self, elapsed: Duration) -> f32 {
        let growth = match self {
            Self::Grunt => GRUNT_GROWTH_PER_MINUTE * elapsed.as_secs_f32() / 60.0,
            Self::Brute | Self::Scavenger => 0.0,
        };
        self.stats().health * (1.0 + growth)
    }

    /// How far from the Town center's middle it stands to strike it, as [`square_distance`].
    fn strike_range(self) -> f32 {
        BUILDING_FOOTPRINT_HALF_M + self.stats().reach
    }
}

/// A monster still on its feet: walking or striking. `pub(crate)` so `world.rs` can dress it in
/// its art and `hud.rs` can point at the closest one.
#[derive(Component, Debug, Default)]
pub(crate) struct Enemy {
    pub(crate) kind: MonsterKind,
    /// The unit it has turned on: the first to hit it.
    foe: Option<Entity>,
}

impl Enemy {
    pub(crate) const fn new(kind: MonsterKind) -> Self {
        Self { kind, foe: None }
    }

    /// `unit` has just hit it: it turns on them, unless it is already after someone.
    pub(crate) fn hit_by(&mut self, unit: Entity) {
        self.foe.get_or_insert(unit);
    }
}

/// A monster standing at what it strikes: a blow lands each time the repeating timer comes
/// round, every [`ENEMY_STRIKE_INTERVAL`]. `pub(crate)` so `world.rs` plays the attack clip for
/// each swing.
#[derive(Component, Debug)]
pub(crate) struct Striking {
    timer: Timer,
    target: Entity,
}

impl Striking {
    /// Just reached `target`: the first swing starts now and lands after [`ENEMY_STRIKE_TIME`].
    fn at(target: Entity) -> Self {
        let mut timer = Timer::new(ENEMY_STRIKE_INTERVAL, TimerMode::Repeating);
        timer.set_elapsed(ENEMY_STRIKE_INTERVAL.saturating_sub(ENEMY_STRIKE_TIME));
        Self { timer, target }
    }

    /// Whether the monster is mid-swing, in the last [`ENEMY_STRIKE_TIME`] before a blow lands,
    /// rather than standing between two.
    pub(crate) fn is_swinging(&self) -> bool {
        self.timer.remaining() <= ENEMY_STRIKE_TIME
    }
}

/// Ticks down to the next monster; the interval shortens as the run goes on.
#[derive(Resource, Debug)]
pub(crate) struct Siege {
    timer: Timer,
    run_elapsed: Duration,
    /// How many have come, the boss aside.
    spawned: u32,
    scavenger_came: bool,
}

impl Default for Siege {
    fn default() -> Self {
        Self {
            timer: Timer::new(INITIAL_SPAWN_INTERVAL, TimerMode::Repeating),
            run_elapsed: Duration::ZERO,
            spawned: 0,
            scavenger_came: false,
        }
    }
}

/// A monster at `health` standing at `ground`, about to walk at the building.
fn monster(kind: MonsterKind, health: f32, ground: Vec2) -> impl Bundle {
    (
        Enemy::new(kind),
        Health::full(health),
        Body::monster(kind.stats().radius),
        Facing(-ground.normalize_or_zero()),
        GroundPosition(ground),
    )
}

/// One of `kind` as it is at the start of a run, for any module's tests.
#[cfg(test)]
pub(crate) fn fresh(kind: MonsterKind, ground: Vec2) -> impl Bundle {
    monster(kind, kind.health(Duration::ZERO), ground)
}

/// Where on the spawn ring the `count`th monster appears.
fn spawn_point(count: u32) -> Vec2 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "the count stays small across one run; exact f32 conversion is not required for \
                   a scatter angle"
    )]
    let scatter = count as f32;
    Vec2::from_angle(scatter * SCATTER_STEP * TAU) * ENEMY_SPAWN_RADIUS
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
pub(crate) fn spawn_enemies(
    mut commands: Commands,
    time: Res<Time>,
    upgrades: Res<Upgrades>,
    mut siege: ResMut<Siege>,
) {
    let middle_age = upgrades.has(Stat::MiddleAge);
    siege.run_elapsed = siege.run_elapsed.saturating_add(time.delta());
    let elapsed = siege.run_elapsed;
    let mut spawn = |kind: MonsterKind, count| {
        commands.spawn((
            monster(kind, kind.health(elapsed), spawn_point(count)),
            DespawnOnExit(AppState::InRun),
        ));
    };

    if middle_age && !siege.scavenger_came && elapsed >= SCAVENGER_ARRIVAL {
        siege.scavenger_came = true;
        spawn(MonsterKind::Scavenger, siege.spawned);
    }

    let ramp = SPAWN_RAMP_PER_SECOND.mul_f32(elapsed.as_secs_f32());
    let interval = INITIAL_SPAWN_INTERVAL
        .saturating_sub(ramp)
        .max(MIN_SPAWN_INTERVAL);
    siege.timer.set_duration(interval);
    siege.timer.tick(time.delta());
    if !siege.timer.just_finished() {
        return;
    }
    siege.spawned = siege.spawned.wrapping_add(1);
    let kind = if middle_age && siege.spawned.is_multiple_of(BRUTE_EVERY) {
        MonsterKind::Brute
    } else {
        MonsterKind::Grunt
    };
    spawn(kind, siege.spawned);
}

/// What a monster does next.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Aim {
    /// Stand and strike `target`, facing `at`.
    Strike { target: Entity, at: Vec2 },
    /// Follow the flow field, or go straight for the building's middle once close.
    March,
    /// Walk straight at a point, no nearer than `stop` metres.
    Approach { at: Vec2, stop: f32 },
}

type Units<'w, 's> =
    Query<'w, 's, (&'static GroundPosition, &'static Health), (With<Unit>, Without<Enemy>)>;

/// Everything a monster looks at to decide what to do.
#[derive(SystemParam)]
pub(crate) struct Surroundings<'w, 's> {
    grid: Res<'w, NavGrid>,
    field: Res<'w, FlowField>,
    town_center: Query<'w, 's, Entity, With<TownCenter>>,
    units: Units<'w, 's>,
    buildings: Query<'w, 's, (Entity, &'static Footprint), With<Building>>,
}

impl Surroundings<'_, '_> {
    /// Where the unit `enemy` is after stands, if it is still worth going after from `ground`:
    /// alive, close, and with nothing in between unless it can be struck from here.
    fn foe(&self, enemy: &Enemy, ground: Vec2) -> Option<(Entity, Vec2)> {
        let foe = enemy.foe?;
        let (&GroundPosition(at), health) = self.units.get(foe).ok()?;
        let gap = at.distance(ground) - enemy.kind.stats().extra_width();
        let reachable =
            gap <= MONSTER_UNIT_REACH_M || self.grid.clear_line_for(Side::Monsters, ground, at);
        (health.current > 0.0 && gap <= PURSUIT_M && reachable).then_some((foe, at))
    }

    fn aim(&self, enemy: &Enemy, ground: Vec2) -> Aim {
        if let Some((target, at)) = self.foe(enemy, ground) {
            let extra = enemy.kind.stats().extra_width();
            return if at.distance(ground) <= MONSTER_UNIT_REACH_M + extra {
                Aim::Strike { target, at }
            } else {
                Aim::Approach {
                    at,
                    stop: MONSTER_UNIT_REACH_M * 0.8 + extra,
                }
            };
        }
        if distance_to_strike_range(enemy.kind, ground) <= ARRIVAL_TOLERANCE_M
            && let Ok(target) = self.town_center.single()
        {
            return Aim::Strike {
                target,
                at: Vec2::ZERO,
            };
        }
        if square_distance(ground) > STRAIGHT_IN_M
            && let Some(Way::Break(cell)) = self.field.way(&self.grid, ground)
            && let Some((target, footprint)) = self
                .buildings
                .iter()
                .find(|(_, footprint)| footprint.contains(cell))
        {
            let at = footprint.nearest_point(ground);
            let reach = enemy.kind.stats().reach;
            return if at.distance(ground) <= reach + ARRIVAL_TOLERANCE_M {
                Aim::Strike { target, at }
            } else {
                Aim::Approach { at, stop: reach }
            };
        }
        Aim::March
    }

    /// The flow field's next point to walk at from `ground`, or `None` to walk straight in.
    fn waypoint(&self, ground: Vec2) -> Option<Vec2> {
        if square_distance(ground) <= STRAIGHT_IN_M {
            return None;
        }
        match self.field.way(&self.grid, ground) {
            Some(Way::Walk(target)) => Some(target),
            Some(Way::Break(_)) | None => None,
        }
    }

    /// Walks from `ground` toward the building for `step` metres. A step can carry a monster past
    /// a waypoint; it walks the rest toward the next one. One with no way through walks straight
    /// and pushes against what blocks it.
    fn march(&self, kind: MonsterKind, mut ground: Vec2, mut step: f32) -> Vec2 {
        for _ in 0..3 {
            let to_wall = distance_to_strike_range(kind, ground);
            if step <= 0.0 || to_wall <= ARRIVAL_TOLERANCE_M {
                break;
            }
            let Some(target) = self.waypoint(ground) else {
                return ground - ground.normalize_or_zero() * step.min(to_wall);
            };
            let ahead = target - ground;
            let distance = ahead.length();
            if distance > step {
                return ground + ahead / distance * step;
            }
            ground = target;
            step -= distance;
        }
        ground
    }
}

/// How far `ground` still has to walk, straight toward the building's centre, before one of
/// `kind` can strike it. [`square_distance`] grows in proportion along any line from the centre,
/// so the range is crossed at the fraction `strike_range / square_distance` of the way out.
fn distance_to_strike_range(kind: MonsterKind, ground: Vec2) -> f32 {
    let out = square_distance(ground);
    let range = kind.strike_range();
    if out <= range {
        return 0.0;
    }
    ground.length() * (1.0 - range / out)
}

type Walking = (
    Entity,
    &'static mut Enemy,
    &'static mut GroundPosition,
    Option<&'static mut Facing>,
    Option<&'static Body>,
);

/// Walks every monster that is not where it wants to strike. One about to run into another unit
/// turns aside round it ([`Crowd::steer`]) for that frame.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
pub(crate) fn move_enemies(
    time: Res<Time>,
    crowd: Res<Crowd>,
    around: Surroundings,
    mut enemies: Query<Walking>,
) {
    for (entity, mut enemy, mut position, facing, body) in &mut enemies {
        let ground = position.0;
        if enemy.foe.is_some() && around.foe(&enemy, ground).is_none() {
            enemy.foe = None;
        }
        let aim = around.aim(&enemy, ground);
        let target = match aim {
            Aim::Strike { at, .. } | Aim::Approach { at, .. } => at,
            Aim::March => around.waypoint(ground).unwrap_or(Vec2::ZERO),
        };
        let toward = (target - ground).normalize_or_zero();
        if let Some(mut facing) = facing
            && toward != Vec2::ZERO
        {
            facing.0 = toward;
        }

        let speed = enemy.kind.stats().speed;
        let step = speed * time.delta_secs();
        if matches!(aim, Aim::Strike { .. }) {
            continue;
        }
        if let Some(body) = body {
            let walker = Walker {
                entity,
                at: ground,
                radius: body.radius,
                speed,
                side: Side::Monsters,
            };
            let steered = crowd.steer(&around.grid, walker, toward);
            if steered != toward {
                position.0 += steered * step;
                continue;
            }
        }
        position.0 = match aim {
            Aim::Strike { .. } => ground,
            Aim::Approach { at, stop } => {
                ground + toward * step.min((at.distance(ground) - stop).max(0.0))
            }
            Aim::March => around.march(enemy.kind, ground, step),
        };
    }
}

/// Lays down every monster brought to nothing (`economy.rs`), earning its Dark essence. The
/// Scavenger's is banked and saved the moment it falls, not when the run ends.
pub(crate) fn fell_slain_enemies(
    mut commands: Commands,
    enemies: Query<(Entity, &Enemy, &Health)>,
    mut run_essence: ResMut<RunEssence>,
    mut game_save: ResMut<GameSave>,
) -> Result {
    for (entity, enemy, health) in &enemies {
        if health.current > 0.0 {
            continue;
        }
        let essence = enemy.kind.stats().essence;
        commands
            .entity(entity)
            .remove::<(Enemy, Striking, Body, Anchored)>()
            .insert(Fallen::new());
        if enemy.kind.is_boss() {
            game_save.bank(essence);
            game_save.persist()?;
        } else {
            run_essence.0 = run_essence.0.saturating_add(essence);
        }
    }
    Ok(())
}

/// A monster in reach of what it is after stops and starts striking, holding its place against
/// those that crowd round it; one whose target is gone, or that has turned on someone, moves on.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Surroundings is a Bevy SystemParam; systems take it by value, not by reference"
)]
pub(crate) fn start_strikes(
    mut commands: Commands,
    around: Surroundings,
    enemies: Query<(Entity, &Enemy, &GroundPosition, Option<&Striking>)>,
) {
    for (entity, enemy, position, striking) in &enemies {
        match around.aim(enemy, position.0) {
            Aim::Strike { target, .. } => {
                if striking.is_none_or(|striking| striking.target != target) {
                    commands
                        .entity(entity)
                        .insert((Striking::at(target), Anchored));
                }
            }
            Aim::March | Aim::Approach { .. } => {
                if striking.is_some() {
                    commands.entity(entity).remove::<(Striking, Anchored)>();
                }
            }
        }
    }
}

/// Every strike that lands costs its target health; the monster stays, unharmed, to strike
/// again. One slain mid-strike never lands it: [`fell_slain_enemies`] lays it down.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
pub(crate) fn land_strikes(
    time: Res<Time>,
    mut strikers: Query<(&Enemy, &mut Striking, &Health)>,
    mut targets: Query<(&mut Health, Has<Unit>), Without<Enemy>>,
) {
    for (enemy, mut striking, enemy_health) in &mut strikers {
        striking.timer.tick(time.delta());
        if enemy_health.current <= 0.0 {
            continue;
        }
        let Ok((mut health, is_unit)) = targets.get_mut(striking.target) else {
            continue;
        };
        let stats = enemy.kind.stats();
        let damage = if is_unit {
            stats.unit_damage
        } else {
            stats.building_damage
        };
        for _ in 0..striking.timer.times_finished_this_tick() {
            health.current -= damage;
        }
    }
}

#[cfg(test)]
mod tests {
    use core::f32::consts::SQRT_2;
    use core::time::Duration;

    use bevy::prelude::*;
    use bevy::time::TimeUpdateStrategy;

    use super::{
        ENEMY_SPAWN_RADIUS, ENEMY_STRIKE_INTERVAL, ENEMY_STRIKE_TIME, Enemy, MonsterKind, Striking,
        fresh,
    };
    use crate::balance::{GRUNT, SCAVENGER, SCAVENGER_ARRIVAL};
    use crate::buildings::{Structure, site};
    use crate::economy::{Unit, villager};
    use crate::iso::{GroundPosition, square_distance, to_screen};
    use crate::nav::{Footprint, NavGrid, STRAIGHT, building_footprint, cell_centre, cell_of};
    use crate::run::{BUILDING_MAX_HEALTH, Fallen, GameSave, Health, RunEssence};
    use crate::skills::{Stat, Upgrades};
    use crate::testing::{
        STEP, ground, health, ring_of_rock, run_for, run_with, town_center_health,
    };

    fn spawn(app: &mut App, kind: MonsterKind, at: Vec2) -> Entity {
        app.world_mut().spawn(fresh(kind, at)).id()
    }

    fn grunt_at(app: &mut App, at: Vec2) -> Entity {
        spawn(app, MonsterKind::Grunt, at)
    }

    #[test]
    fn enemies_spawn_on_the_ring_and_are_drawn_where_they_stand() {
        let mut app = run_with(Upgrades::default());
        for _ in 0..35 {
            app.update();
        }

        let mut enemies = app
            .world_mut()
            .query_filtered::<(&GroundPosition, &Transform), With<Enemy>>();
        let (at, transform) = enemies
            .iter(app.world())
            .next()
            .expect("the first enemy spawns three seconds in");
        // Spawned a little under three seconds in, it has walked under a metre since.
        let walked = ENEMY_SPAWN_RADIUS - at.0.length();
        assert!((0.0..1.0).contains(&walked), "walked {walked} m");
        assert!(transform.translation.truncate().distance(to_screen(at.0)) < 1e-3);
    }

    #[test]
    fn enemies_walk_at_the_pace_their_walk_clip_was_animated_for() {
        let mut app = run_with(Upgrades::default());
        let start = Vec2::new(-60.0, 20.0);
        let enemy = grunt_at(&mut app, start);

        let mut walked = 0.0;
        let mut at = start;
        for _ in 0..10 {
            app.update();
            let now = ground(&app, enemy);
            walked += at.distance(now);
            at = now;
        }

        assert!((walked - GRUNT.speed).abs() < 1e-3, "walked {walked} m");
        // Across open ground the flow leads it more or less straight in.
        let off_line = at.perp_dot(start.normalize()).abs();
        assert!(off_line < 0.8, "{off_line} m off the straight line");
    }

    #[test]
    fn enemies_walk_round_what_stands_between_them_and_the_building() {
        let mut app = run_with(Upgrades::default());
        let start = Vec2::new(-20.0, 0.0);
        // A wall of trees across the straight way in, 10 cells either side of it.
        let middle = cell_of(Vec2::new(-12.0, 0.0));
        let wall = Footprint {
            min: middle - IVec2::new(1, 10),
            max: middle + IVec2::new(1, 10),
        };
        let mut grid = NavGrid::default();
        grid.block(wall);
        grid.block(crate::nav::building_footprint());
        app.insert_resource(grid);
        let enemy = grunt_at(&mut app, start);

        let mut struck = false;
        for _ in 0..400 {
            app.update();
            if app.world().get::<Enemy>(enemy).is_none()
                || app.world().get::<Striking>(enemy).is_some()
            {
                struck = true;
                break;
            }
            let at = ground(&app, enemy);
            assert!(
                !wall.contains(cell_of(at)),
                "walked through the wall at {at}"
            );
        }
        assert!(struck, "never reached the building");
    }

    #[test]
    fn enemies_stop_at_the_wall_wherever_they_come_from() {
        let mut app = run_with(Upgrades::default());
        let face = grunt_at(&mut app, Vec2::new(3.0, 3.0));
        let corner = grunt_at(&mut app, Vec2::new(4.0 * SQRT_2, 0.0));

        for _ in 0..30 {
            app.update();
        }

        for enemy in [face, corner] {
            let stopped_at = square_distance(ground(&app, enemy));
            assert!(
                (stopped_at - MonsterKind::Grunt.strike_range()).abs() < 1e-4,
                "stopped at {stopped_at}"
            );
        }
    }

    #[test]
    fn grunts_crowding_the_wall_stand_side_by_side_and_hold_their_place_there() {
        let mut app = run_with(Upgrades::default());
        // A pack walking in along the same line, one behind the other.
        let pack: Vec<Entity> = (0..6_u8)
            .map(|i| grunt_at(&mut app, Vec2::new(-8.0 - f32::from(i) * 0.2, 0.0)))
            .collect();

        for _ in 0..60 {
            app.update();
        }

        let at: Vec<Vec2> = pack.iter().map(|&e| ground(&app, e)).collect();
        for (i, a) in at.iter().enumerate() {
            for b in &at[i + 1..] {
                let gap = a.distance(*b) - 2.0 * GRUNT.radius;
                assert!(gap > -0.01, "{a} and {b} overlap by {}", -gap);
            }
        }
        let striking: Vec<Entity> = pack
            .iter()
            .copied()
            .filter(|&e| app.world().get::<Striking>(e).is_some())
            .collect();
        assert!(
            striking.len() > 1,
            "only {} reached the wall",
            striking.len()
        );

        // Those at the wall stay put however the others behind push.
        let held: Vec<Vec2> = striking.iter().map(|&e| ground(&app, e)).collect();
        for _ in 0..20 {
            app.update();
        }
        for (&grunt, before) in striking.iter().zip(held) {
            let moved = ground(&app, grunt).distance(before);
            assert!(moved < 0.05, "{grunt} was shoved {moved} m off the wall");
        }
    }

    #[test]
    fn a_grunt_at_the_wall_strikes_once_a_second_and_never_falls() {
        let mut app = run_with(Upgrades::default());
        let enemy = grunt_at(
            &mut app,
            Vec2::new(MonsterKind::Grunt.strike_range() * SQRT_2, 0.0),
        );
        let swinging = |app: &App| {
            app.world()
                .get::<Striking>(enemy)
                .expect("the grunt is striking")
                .is_swinging()
        };
        let blows_landed =
            |app: &mut App| (BUILDING_MAX_HEALTH - town_center_health(app)) / GRUNT.building_damage;

        // Reaching the wall starts the first swing, and its timer, this very update.
        app.update();
        assert!(swinging(&app));
        let swing_updates = ENEMY_STRIKE_TIME.as_millis() / STEP.as_millis();
        for _ in 1..swing_updates - 1 {
            app.update();
        }
        assert!(blows_landed(&mut app).abs() < f32::EPSILON);
        app.update();
        assert!((blows_landed(&mut app) - 1.0).abs() < f32::EPSILON);
        assert!(!swinging(&app), "stands idle after a blow");

        let interval_updates = ENEMY_STRIKE_INTERVAL.as_millis() / STEP.as_millis();
        for blows in 2..=3_u8 {
            for _ in 1..interval_updates {
                app.update();
            }
            assert!(swinging(&app), "swings again before the next blow");
            assert!((blows_landed(&mut app) - f32::from(blows - 1)).abs() < f32::EPSILON);
            app.update();
            assert!((blows_landed(&mut app) - f32::from(blows)).abs() < f32::EPSILON);
        }

        let grunt = app
            .world()
            .get::<Health>(enemy)
            .expect("a grunt has health");
        assert!((grunt.current - GRUNT.health).abs() < f32::EPSILON);
        assert!(app.world().get::<Enemy>(enemy).is_some());
        assert!(app.world().get::<Fallen>(enemy).is_none());
        assert_eq!(app.world().resource::<RunEssence>().0, 0);
    }

    #[test]
    fn a_grunt_slain_mid_strike_falls_without_landing_it_and_banks_its_essence() {
        let mut app = run_with(Upgrades::default());
        let enemy = grunt_at(
            &mut app,
            Vec2::new(MonsterKind::Grunt.strike_range() * SQRT_2, 0.0),
        );
        app.update();
        assert!(app.world().get::<Striking>(enemy).is_some());

        app.world_mut()
            .get_mut::<Health>(enemy)
            .expect("a grunt has health")
            .current = 0.0;
        let strike_updates = ENEMY_STRIKE_TIME.as_millis() / STEP.as_millis();
        for _ in 0..strike_updates + 5 {
            app.update();
        }

        assert!((town_center_health(&mut app) - BUILDING_MAX_HEALTH).abs() < f32::EPSILON);
        assert!(app.world().get::<Enemy>(enemy).is_none());
        assert!(app.world().get::<Striking>(enemy).is_none());
        assert!(app.world().get::<Fallen>(enemy).is_some());
        assert_eq!(app.world().resource::<RunEssence>().0, 1);
    }

    /// A unit that stands still at `at` and has just hit `monster`.
    fn attacker(app: &mut App, monster: Entity, at: Vec2, health: f32) -> Entity {
        let unit = app
            .world_mut()
            .spawn(villager(at))
            .insert(Health::full(health))
            .id();
        app.world_mut()
            .get_mut::<Enemy>(monster)
            .expect("a monster")
            .hit_by(unit);
        unit
    }

    /// Everything that comes in the first `time` of a run, as it comes.
    fn arrivals(upgrades: Upgrades, time: Duration) -> Vec<(Duration, MonsterKind, f32)> {
        let mut app = run_with(upgrades);
        let mut seen = Vec::new();
        // The longest step Bevy's clock takes at once.
        let step = Duration::from_millis(250);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(step));
        let mut at = Duration::ZERO;
        while at < time {
            app.update();
            at += step;
            let mut new = app.world_mut().query::<(Entity, &Enemy, &Health)>();
            let come: Vec<_> = new
                .iter(app.world())
                .map(|(entity, enemy, health)| (entity, enemy.kind, health.max))
                .collect();
            for (entity, kind, health) in come {
                seen.push((at, kind, health));
                app.world_mut().despawn(entity);
            }
        }
        seen
    }

    fn middle_age() -> Upgrades {
        Upgrades::of(&[Stat::MiddleAge], &[])
    }

    #[test]
    fn grunts_come_with_a_fifth_more_health_for_every_minute_gone_by() {
        let come = arrivals(Upgrades::default(), Duration::from_mins(5));
        for (at, kind, health) in come {
            assert_eq!(kind, MonsterKind::Grunt, "nothing else in the first age");
            let expected = 20.0 + 4.0 * at.as_secs_f32() / 60.0;
            assert!((health - expected).abs() < 0.01, "{health} at {at:?}");
        }
    }

    #[test]
    fn every_tenth_monster_of_middle_age_is_a_brute_and_one_scavenger_comes_at_eight_minutes() {
        let come = arrivals(middle_age(), Duration::from_mins(10));
        let bosses: Vec<_> = come
            .iter()
            .filter(|(_, kind, _)| *kind == MonsterKind::Scavenger)
            .collect();
        assert_eq!(bosses.len(), 1);
        assert_eq!(bosses[0].0, SCAVENGER_ARRIVAL);
        assert!((bosses[0].2 - SCAVENGER.health).abs() < f32::EPSILON);
        let brutes: Vec<_> = come
            .iter()
            .filter(|(_, kind, _)| *kind == MonsterKind::Brute)
            .collect();
        assert_eq!(brutes.len(), (come.len() - 1) / 10);
        assert!(brutes.iter().all(|b| (b.2 - 100.0).abs() < f32::EPSILON));
    }

    #[test]
    fn a_grunt_that_is_hit_strikes_back_and_goes_on_once_its_attacker_dies() {
        let mut app = run_with(Upgrades::default());
        let start = Vec2::new(-30.0, 0.0);
        let grunt = grunt_at(&mut app, start);
        let unit = attacker(&mut app, grunt, start + Vec2::new(0.0, 1.0), 5.0);

        run_for(&mut app, Duration::from_millis(1000));
        assert!((health(&app, unit) - 2.0).abs() < f32::EPSILON);
        assert!(ground(&app, grunt).distance(start) < 0.1, "stands to fight");

        run_for(&mut app, Duration::from_millis(1100));
        assert!(app.world().get::<Fallen>(unit).is_some());
        assert!(app.world().get::<Unit>(unit).is_none());
        run_for(&mut app, Duration::from_secs(5));
        assert!(ground(&app, grunt).distance(start) > 3.0, "marches on");
    }

    #[test]
    fn a_monster_keeps_to_the_first_to_hit_it_and_gives_up_on_one_that_gets_away() {
        let mut app = run_with(Upgrades::default());
        let start = Vec2::new(-30.0, 0.0);
        let grunt = grunt_at(&mut app, start);
        let first = attacker(&mut app, grunt, start + Vec2::new(0.0, 1.2), 100.0);
        let second = attacker(&mut app, grunt, start - Vec2::new(0.0, 1.2), 100.0);
        run_for(&mut app, Duration::from_secs(3));
        assert!(health(&app, first) < 100.0);
        assert!((health(&app, second) - 100.0).abs() < f32::EPSILON);

        app.world_mut()
            .get_mut::<GroundPosition>(first)
            .expect("placed")
            .0 = start + Vec2::new(0.0, 5.0);
        let left_with = health(&app, first);
        run_for(&mut app, Duration::from_secs(4));
        assert!((health(&app, first) - left_with).abs() < f32::EPSILON);
        assert!(ground(&app, grunt).distance(start) > 3.0);
    }

    #[test]
    fn grunts_walk_past_units_that_leave_them_alone() {
        let mut app = run_with(Upgrades::default());
        let unit = app
            .world_mut()
            .spawn((villager(Vec2::new(-20.0, 0.8)), Health::full(25.0)))
            .id();
        let grunt = grunt_at(&mut app, Vec2::new(-22.0, 0.0));
        run_for(&mut app, Duration::from_secs(5));
        assert!((health(&app, unit) - 25.0).abs() < f32::EPSILON);
        assert!(ground(&app, grunt).length() < 18.0);
    }

    #[test]
    fn each_kind_hits_units_and_buildings_as_hard_as_its_numbers_say() {
        for kind in MonsterKind::ALL {
            let stats = kind.stats();
            let mut app = run_with(Upgrades::default());
            let start = Vec2::new(-30.0, 0.0);
            let fighting = spawn(&mut app, kind, start);
            let unit = attacker(&mut app, fighting, start + Vec2::new(0.0, 1.2), 1000.0);
            let at_wall = Vec2::new(kind.strike_range() * SQRT_2, 0.0);
            spawn(&mut app, kind, at_wall);
            run_for(&mut app, Duration::from_secs(2));
            let lost = 1000.0 - health(&app, unit);
            assert!((lost - 2.0 * stats.unit_damage).abs() < 0.01, "{kind:?}");
            let lost = BUILDING_MAX_HEALTH - town_center_health(&mut app);
            assert!(
                (lost - 2.0 * stats.building_damage).abs() < 0.01,
                "{kind:?}"
            );
        }
    }

    #[test]
    fn every_kind_walks_up_to_the_town_center_and_strikes_it() {
        for kind in MonsterKind::ALL {
            let stats = kind.stats();
            assert!(stats.reach > stats.radius, "{kind:?} can't get in reach");
            let mut app = run_with(Upgrades::default());
            spawn(&mut app, kind, Vec2::new(-18.0, 3.0));
            let struck = (0..200).any(|_| {
                run_for(&mut app, Duration::from_millis(100));
                town_center_health(&mut app) < BUILDING_MAX_HEALTH
            });
            assert!(struck, "{kind:?}");
        }
    }

    #[test]
    fn a_boss_dwarfs_every_ordinary_monster() {
        let widest = MonsterKind::ALL
            .into_iter()
            .filter(|kind| !kind.is_boss())
            .map(|kind| kind.stats().radius)
            .fold(0.0, f32::max);
        for boss in MonsterKind::ALL.into_iter().filter(|kind| kind.is_boss()) {
            assert!(boss.stats().radius >= 2.0 * widest, "{boss:?}");
        }
    }

    #[test]
    fn the_scavenger_banks_its_essence_the_moment_it_falls() {
        let mut app = run_with(middle_age());
        let boss = spawn(&mut app, MonsterKind::Scavenger, Vec2::new(40.0, 0.0));
        let brute = spawn(&mut app, MonsterKind::Brute, Vec2::new(-40.0, 0.0));
        for monster in [boss, brute] {
            app.world_mut()
                .get_mut::<Health>(monster)
                .expect("has health")
                .current = 0.0;
        }
        app.update();
        assert_eq!(app.world().resource::<GameSave>().data.dark_essence, 250);
        assert_eq!(app.world().resource::<RunEssence>().0, 5);
        run_for(&mut app, Duration::from_secs(1));
        assert_eq!(app.world().resource::<GameSave>().data.dark_essence, 250);
    }

    #[test]
    fn a_monster_shut_out_by_a_palisade_breaks_through_it_to_the_town_center() {
        let mut app = run_with(Upgrades::default());
        let gap = building_footprint().max + IVec2::new(12, -3);
        ring_of_rock(&mut app, 12, &[gap]);
        let section = Structure::Palisade.footprint(gap);
        app.world_mut()
            .resource_mut::<NavGrid>()
            .raise(section, 15 * STRAIGHT, false);
        let wall = app
            .world_mut()
            .spawn(site(Structure::Palisade, section))
            .insert(Health::full(30.0))
            .id();
        spawn(
            &mut app,
            MonsterKind::Grunt,
            cell_centre(gap + IVec2::new(4, 0)),
        );

        run_for(&mut app, Duration::from_secs(5));
        assert!(health(&app, wall) < 30.0, "strikes the wall");
        assert!((town_center_health(&mut app) - BUILDING_MAX_HEALTH).abs() < f32::EPSILON);
        run_for(&mut app, Duration::from_secs(25));
        assert!(app.world().get_entity(wall).is_err(), "broke through");
        assert!(town_center_health(&mut app) < BUILDING_MAX_HEALTH);
    }
}
