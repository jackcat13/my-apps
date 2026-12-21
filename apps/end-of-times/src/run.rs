//! The in-run gameplay slice: one main building under siege from a continuous, escalating
//! spawn of one enemy type (`apps/end-of-times/docs/design.md`'s MVP slice: "one resource, one
//! building type, one enemy type — but with the persistent meta-currency from the start"). A
//! run always ends when the main building's health reaches zero; essence earned from kills
//! along the way is persisted the moment that happens, so it carries into the next run even
//! if the process exits right after.
//!
//! Villagers gather around the building (`economy.rs`) and can be sent to fight grunts, which
//! takes a grunt's [`Health`] down a point a blow; one brought to nothing falls, banking its
//! essence. Grunts ignore villagers and never hit back. The main building itself has no attack:
//! it is a passive target. A grunt that reaches it strikes once, which costs the building health,
//! then collapses, banking its essence all the same. Defensive capabilities (walls, turrets,
//! garrisoned units) are future player-built structures, not something the building does for
//! free.
//!
//! Grunts walk round whatever stands on the map (trees, ore, farms) by following a flow field
//! toward the building (`nav.rs`), then straight in for the last few metres.
//!
//! Everything here is measured on the ground, in metres ([`GroundPosition`]); `iso.rs` turns
//! that into the screen pixels the baked art expects.

use core::f32::consts::TAU;
use core::time::Duration;

use bevy::prelude::*;
use bevy::state::app::StatesPlugin;

use crate::economy::EconomyPlugin;
use crate::iso::{self, GroundPosition, square_distance};
use crate::nav::{FlowField, NavGrid, refresh_flow_field};
use crate::save::{self, SaveData};

/// Which screen the app is showing.
#[derive(States, Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AppState {
    #[default]
    Menu,
    InRun,
}

pub(crate) const BUILDING_MAX_HEALTH: f32 = 200.0;
/// Half the width of the Main building's square base, in metres: the plinth's
/// `FOOTPRINT_HALF` in `tools/art-rig/eot/assets/main_building.py`. Its sides run along the
/// model's X/Y axes, diagonally across the screen (see [`iso::square_distance`]).
pub(crate) const BUILDING_FOOTPRINT_HALF_M: f32 = 2.15;
/// The building stands at the ground origin, so [`iso::depth`] would put it level with an enemy
/// right beside its left or right corner. Sitting a hair further back lets that enemy win the tie.
const BUILDING_Z: f32 = -0.0005;

const ENEMY_MAX_HEALTH: f32 = 20.0;
/// Metres per second. The grunt's walk clip plants each foot for 0.44 s of its 0.8 s cycle while
/// the body travels 0.54 m over it (`STANCE` and `STRIDE` in `tools/art-rig/eot/assets/grunt.py`),
/// so moving at this pace keeps its feet from sliding on the ground.
const ENEMY_WALK_SPEED_M: f32 = 2.0 * 0.27 / (0.55 * 0.8);
/// How far in front of its feet a striking grunt's claws land, in metres: enough for the attack
/// clip's lunge to meet the wall above the plinth.
const ENEMY_REACH_M: f32 = 0.4;
/// A grunt stops and strikes once its [`iso::square_distance`] from the building's centre is down
/// to this.
const ENEMY_STRIKE_RANGE_M: f32 = BUILDING_FOOTPRINT_HALF_M + ENEMY_REACH_M;
/// Within this [`iso::square_distance`] of the building's centre a grunt stops following the flow
/// field and walks straight at the wall: the ring of ground round the walls is kept clear
/// (`economy::farm_fits`, `map::CLEARING_M`), and the flow ends on the cells touching the walls.
const STRAIGHT_IN_M: f32 = ENEMY_STRIKE_RANGE_M + 2.5;
/// How close to [`ENEMY_STRIKE_RANGE_M`] counts as there, in metres: a grunt stopped on that line
/// by float arithmetic can sit a hair outside it.
const ARRIVAL_TOLERANCE_M: f32 = 1e-3;
/// How long a strike takes from the moment a grunt reaches the wall to the moment it lands:
/// the attack clip's length (6 frames at 12 fps, checked by a `world.rs` test).
pub(crate) const ENEMY_STRIKE_TIME: Duration = Duration::from_millis(500);
const ENEMY_STRIKE_DAMAGE: f32 = 10.0;
/// How long, in seconds, the first enemy of a run takes to reach the building from its spawn
/// ring — the time the player gets to start building before anything arrives. Drives
/// [`ENEMY_SPAWN_RADIUS`] below; the ground and the camera's pan range are in turn sized off
/// that radius.
const ENEMY_ARRIVAL_TIME_SECS: f32 = 120.0;
/// In metres from the building's centre. `pub(crate)` so `world.rs` can size the ground and
/// `camera.rs` the pan range off it without repeating the distance.
pub(crate) const ENEMY_SPAWN_RADIUS: f32 = ENEMY_WALK_SPEED_M * ENEMY_ARRIVAL_TIME_SECS;
const ENEMY_DARK_ESSENCE_REWARD: u32 = 1;
/// How long a fallen grunt lies on the ground before it is cleared away: long enough for its
/// death clip and a slow fade (`world.rs` checks both fit).
pub(crate) const FALLEN_LIFETIME: Duration = Duration::from_secs(5);

/// Fastest the spawn interval ever ramps down to, no matter how long the run lasts.
const MIN_SPAWN_INTERVAL: Duration = Duration::from_millis(400);
const INITIAL_SPAWN_INTERVAL: Duration = Duration::from_secs(3);
/// How much the spawn interval shortens per second survived — a steady ramp standing in for
/// the design doc's "mixed ramp/dip" pacing; the dip part is deferred past this first slice.
const SPAWN_RAMP_PER_SECOND: Duration = Duration::from_millis(30);
/// Scatters spawn angles around the building without a real RNG dependency, the same trick
/// `menu.rs` uses for its ambient star/ember placement.
const SCATTER_STEP: f32 = 0.618_034;

/// Health of the main building, enemies and villagers: what is left of it, out of `max`. Trees,
/// ore nodes and farms read theirs off what they hold or how far they are built
/// (`ResourceNode::health`, `Farm::health`). `pub(crate)` so `health_bar.rs` can draw it over the
/// damaged and `control.rs` can show it exactly for what is selected.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub(crate) struct Health {
    pub(crate) current: f32,
    pub(crate) max: f32,
}

impl Health {
    /// Untouched: `max` of `max`.
    pub(crate) const fn full(max: f32) -> Self {
        Self { current: max, max }
    }

    /// The share left, from 0 (none) to 1 (untouched).
    pub(crate) fn fraction(self) -> f32 {
        if self.max > 0.0 {
            (self.current / self.max).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// Whether it has taken damage and is still standing.
    pub(crate) fn is_damaged(self) -> bool {
        self.current > 0.0 && self.current < self.max
    }
}

/// Marks the player's single core structure, standing at the ground origin; the run ends the
/// moment its [`Health`] reaches zero. `pub(crate)` so `world.rs` can dress it in its art.
#[derive(Component, Debug)]
pub(crate) struct MainBuilding;

/// Marks a grunt still on its feet: walking at the building or striking it. `pub(crate)` so
/// `world.rs` can dress it in its art and `hud.rs` can point at the closest one.
#[derive(Component, Debug)]
pub(crate) struct Enemy;

/// A grunt that has reached the wall and is mid-strike; the strike lands when the timer runs
/// out. `pub(crate)` so `world.rs` plays the attack clip meanwhile.
#[derive(Component, Debug)]
pub(crate) struct Striking(Timer);

/// What is left of a grunt after its strike: no longer an [`Enemy`], cleared away once the timer
/// runs out. `pub(crate)` so `world.rs` plays the death clip and fades it out.
#[derive(Component, Debug)]
pub(crate) struct Fallen(Timer);

impl Fallen {
    /// Just fallen: cleared away after [`FALLEN_LIFETIME`].
    pub(crate) fn new() -> Self {
        Self(Timer::new(FALLEN_LIFETIME, TimerMode::Once))
    }

    /// How long until this one is cleared away.
    pub(crate) fn remaining(&self) -> Duration {
        self.0.remaining()
    }
}

/// The persisted save data, loaded once at startup and written back to disk whenever a run
/// ends.
#[derive(Resource, Debug, Default)]
pub struct GameSave(pub SaveData);

/// Dark essence earned so far in the current run; folded into [`GameSave`] and written to
/// disk when the run ends.
#[derive(Resource, Debug, Default)]
struct RunEssence(u32);

/// Ticks down to the next enemy spawn; the interval shortens as the run goes on.
#[derive(Resource, Debug)]
struct EnemySpawnTimer {
    timer: Timer,
    run_elapsed: Duration,
    scatter: u32,
}

impl Default for EnemySpawnTimer {
    fn default() -> Self {
        Self {
            timer: Timer::new(INITIAL_SPAWN_INTERVAL, TimerMode::Repeating),
            run_elapsed: Duration::ZERO,
            scatter: 0,
        }
    }
}

/// The run's gameplay systems, everything that moves things on the ground. Drawing them where
/// they stand (`iso::place_on_screen`) runs after.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Simulation;

/// Owns the in-run gameplay: spawning the building and enemies, combat, gathering (through
/// [`EconomyPlugin`]), and ending the run.
#[derive(Debug, Default)]
pub struct RunPlugin;

impl Plugin for RunPlugin {
    fn build(&self, app: &mut App) {
        // `DefaultPlugins` already includes `StatesPlugin`; under `MinimalPlugins` (tests,
        // and this app's own `configure()`) it isn't there yet, and states need it.
        if !app.is_plugin_added::<StatesPlugin>() {
            app.add_plugins(StatesPlugin);
        }
        app.init_state::<AppState>()
            .init_resource::<RunEssence>()
            .init_resource::<EnemySpawnTimer>()
            .init_resource::<NavGrid>()
            .init_resource::<FlowField>()
            .add_plugins(EconomyPlugin)
            .add_systems(OnEnter(AppState::InRun), (spawn_building, reset_run))
            .add_systems(
                Update,
                (
                    spawn_enemies,
                    fell_slain_enemies,
                    refresh_flow_field,
                    move_enemies,
                    start_strikes,
                    land_strikes,
                    clear_fallen,
                    end_run_if_building_destroyed,
                )
                    .chain()
                    .in_set(Simulation)
                    .run_if(in_state(AppState::InRun)),
            )
            .add_systems(
                Update,
                iso::place_on_screen
                    .after(Simulation)
                    .run_if(in_state(AppState::InRun)),
            );
    }
}

fn reset_run(mut essence: ResMut<RunEssence>, mut spawn_timer: ResMut<EnemySpawnTimer>) {
    *essence = RunEssence::default();
    *spawn_timer = EnemySpawnTimer::default();
}

/// The Main building where it always stands, with no gameplay attached. `pub(crate)` so the main
/// menu's scene (`menu.rs`) can show the same keep the run defends.
pub(crate) fn main_building() -> impl Bundle {
    (MainBuilding, Transform::from_xyz(0.0, 0.0, BUILDING_Z))
}

fn spawn_building(mut commands: Commands) {
    commands.spawn((
        main_building(),
        Health::full(BUILDING_MAX_HEALTH),
        DespawnOnExit(AppState::InRun),
    ));
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T>/ResMut<T> are Bevy SystemParams; systems take them by value, not by reference"
)]
fn spawn_enemies(
    mut commands: Commands,
    time: Res<Time>,
    mut spawn_timer: ResMut<EnemySpawnTimer>,
) {
    spawn_timer.run_elapsed = spawn_timer.run_elapsed.saturating_add(time.delta());
    let ramp = SPAWN_RAMP_PER_SECOND.mul_f32(spawn_timer.run_elapsed.as_secs_f32());
    let interval = INITIAL_SPAWN_INTERVAL
        .saturating_sub(ramp)
        .max(MIN_SPAWN_INTERVAL);
    spawn_timer.timer.set_duration(interval);
    spawn_timer.timer.tick(time.delta());
    if !spawn_timer.timer.just_finished() {
        return;
    }

    spawn_timer.scatter = spawn_timer.scatter.wrapping_add(1);
    #[expect(
        clippy::cast_precision_loss,
        reason = "the scatter counter stays small across one run; exact f32 conversion is not \
                   required for a scatter angle"
    )]
    let scatter = spawn_timer.scatter as f32;
    let angle = scatter * SCATTER_STEP * TAU;

    commands.spawn((
        Enemy,
        Health::full(ENEMY_MAX_HEALTH),
        GroundPosition(Vec2::from_angle(angle) * ENEMY_SPAWN_RADIUS),
        DespawnOnExit(AppState::InRun),
    ));
}

/// Walks every enemy toward the building: round whatever stands in the way along the
/// [`FlowField`], then straight in, stopping on the line where it can strike
/// ([`ENEMY_STRIKE_RANGE_M`]) instead of letting it overlap the wall. A grunt with no way
/// through (walled in) walks straight and pushes against what blocks it.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn move_enemies(
    time: Res<Time>,
    grid: Res<NavGrid>,
    field: Res<FlowField>,
    mut enemies: Query<&mut GroundPosition, (With<Enemy>, Without<Striking>)>,
) {
    for mut position in &mut enemies {
        let mut step = ENEMY_WALK_SPEED_M * time.delta_secs();
        // A step can carry a grunt past a waypoint; it walks the rest toward the next one.
        for _ in 0..3 {
            if step <= 0.0 {
                break;
            }
            let to_wall = distance_to_strike_range(position.0);
            if to_wall <= ARRIVAL_TOLERANCE_M {
                break;
            }
            let waypoint = (square_distance(position.0) > STRAIGHT_IN_M)
                .then(|| field.waypoint(&grid, position.0))
                .flatten();
            let Some(target) = waypoint else {
                let heading = -position.0.normalize_or_zero();
                position.0 += heading * step.min(to_wall);
                break;
            };
            let ahead = target - position.0;
            let distance = ahead.length();
            if distance <= step {
                position.0 = target;
                step -= distance;
            } else {
                position.0 += ahead / distance * step;
                step = 0.0;
            }
        }
    }
}

/// How far `ground` still has to walk, straight toward the building's centre, before it is in
/// striking range. [`square_distance`] grows in proportion along any line from the centre, so the
/// range is crossed at the fraction `ENEMY_STRIKE_RANGE_M / square_distance` of the way out.
fn distance_to_strike_range(ground: Vec2) -> f32 {
    let out = square_distance(ground);
    if out <= ENEMY_STRIKE_RANGE_M {
        return 0.0;
    }
    ground.length() * (1.0 - ENEMY_STRIKE_RANGE_M / out)
}

/// Lays down every grunt the villagers have brought to nothing (`economy.rs`), banking its essence
/// reward as a strike would.
fn fell_slain_enemies(
    mut commands: Commands,
    enemies: Query<(Entity, &Health), With<Enemy>>,
    mut run_essence: ResMut<RunEssence>,
) {
    for (entity, health) in &enemies {
        if health.current <= 0.0 {
            run_essence.0 = run_essence.0.saturating_add(ENEMY_DARK_ESSENCE_REWARD);
            commands
                .entity(entity)
                .remove::<(Enemy, Striking)>()
                .insert(Fallen::new());
        }
    }
}

/// The building has no attack of its own; an enemy that reaches it stops and starts a strike.
#[expect(
    clippy::type_complexity,
    reason = "a Bevy query tuple reads clearly as-is; a type alias would just hide the With/\
               Without filter at the call site"
)]
fn start_strikes(
    mut commands: Commands,
    enemies: Query<(Entity, &GroundPosition), (With<Enemy>, Without<Striking>)>,
) {
    for (entity, position) in &enemies {
        if distance_to_strike_range(position.0) <= ARRIVAL_TOLERANCE_M {
            commands
                .entity(entity)
                .insert(Striking(Timer::new(ENEMY_STRIKE_TIME, TimerMode::Once)));
        }
    }
}

/// A strike that lands costs the building health; the grunt collapses with it, banking its
/// essence reward. A grunt slain mid-strike never lands it: [`fell_slain_enemies`] lays it down.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn land_strikes(
    time: Res<Time>,
    mut commands: Commands,
    mut strikers: Query<(Entity, &mut Striking, &Health), Without<MainBuilding>>,
    mut building: Query<&mut Health, With<MainBuilding>>,
    mut run_essence: ResMut<RunEssence>,
) {
    let Ok(mut health) = building.single_mut() else {
        return;
    };
    for (entity, mut striking, enemy_health) in &mut strikers {
        striking.0.tick(time.delta());
        if !striking.0.is_finished() || enemy_health.current <= 0.0 {
            continue;
        }
        health.current -= ENEMY_STRIKE_DAMAGE;
        run_essence.0 = run_essence.0.saturating_add(ENEMY_DARK_ESSENCE_REWARD);
        commands
            .entity(entity)
            .remove::<(Enemy, Striking)>()
            .insert(Fallen::new());
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn clear_fallen(time: Res<Time>, mut commands: Commands, mut fallen: Query<(Entity, &mut Fallen)>) {
    for (entity, mut fallen) in &mut fallen {
        fallen.0.tick(time.delta());
        if fallen.0.is_finished() {
            commands.entity(entity).despawn();
        }
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T>/ResMut<T> are Bevy SystemParams; systems take them by value, not by reference"
)]
fn end_run_if_building_destroyed(
    mut commands: Commands,
    building: Query<(Entity, &Health), With<MainBuilding>>,
    mut game_save: ResMut<GameSave>,
    run_essence: Res<RunEssence>,
    mut next_state: ResMut<NextState<AppState>>,
) -> Result {
    let Ok((entity, health)) = building.single() else {
        return Ok(());
    };
    if health.current > 0.0 {
        return Ok(());
    }

    // Despawned here, not left for `DespawnOnExit` cleanup on the state transition: that
    // transition only applies next frame, and this system would otherwise run again before
    // then and double-bank `run_essence`.
    commands.entity(entity).despawn();
    game_save.0.dark_essence = game_save.0.dark_essence.saturating_add(run_essence.0);
    save::save(game_save.0)?;
    next_state.set(AppState::Menu);
    Ok(())
}

#[cfg(test)]
mod tests {
    use core::f32::consts::SQRT_2;
    use core::time::Duration;

    use bevy::prelude::*;
    use bevy::time::TimeUpdateStrategy;

    use super::{
        AppState, BUILDING_MAX_HEALTH, ENEMY_MAX_HEALTH, ENEMY_SPAWN_RADIUS, ENEMY_STRIKE_DAMAGE,
        ENEMY_STRIKE_RANGE_M, ENEMY_STRIKE_TIME, ENEMY_WALK_SPEED_M, Enemy, FALLEN_LIFETIME,
        Fallen, GameSave, Health, MainBuilding, RunEssence, RunPlugin, Striking,
    };
    use crate::economy::Terrain;
    use crate::iso::{GroundPosition, square_distance, to_screen};
    use crate::nav::{Footprint, NavGrid, cell_of};

    const STEP: Duration = Duration::from_millis(100);

    fn test_app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.insert_resource(GameSave::default());
        app.add_plugins(RunPlugin);
        app.insert_resource(Terrain::Bare);
        app
    }

    /// A run in progress whose clock advances [`STEP`] per update, so tests can count time.
    fn running_app() -> App {
        let mut app = test_app();
        app.insert_resource(TimeUpdateStrategy::ManualDuration(STEP));
        app.insert_state(AppState::InRun);
        // The first update enters the run; time only starts advancing from the next one.
        app.update();
        app
    }

    fn building_health(app: &mut App) -> f32 {
        let mut buildings = app
            .world_mut()
            .query_filtered::<&Health, With<MainBuilding>>();
        buildings
            .single(app.world())
            .expect("the main building is still standing")
            .current
    }

    fn spawn_enemy_at(app: &mut App, ground: Vec2) -> Entity {
        app.world_mut()
            .spawn((
                Enemy,
                Health::full(ENEMY_MAX_HEALTH),
                GroundPosition(ground),
            ))
            .id()
    }

    fn ground_position(app: &App, entity: Entity) -> Vec2 {
        app.world()
            .get::<GroundPosition>(entity)
            .expect("the enemy has a ground position")
            .0
    }

    #[test]
    fn health_is_damaged_only_between_untouched_and_gone() {
        let full = Health::full(200.0);
        assert!(!full.is_damaged());
        assert!((full.fraction() - 1.0).abs() < f32::EPSILON);

        let hit = Health {
            current: 150.0,
            ..full
        };
        assert!(hit.is_damaged());
        assert!((hit.fraction() - 0.75).abs() < f32::EPSILON);

        let gone = Health {
            current: -10.0,
            ..full
        };
        assert!(!gone.is_damaged());
        assert!(gone.fraction().abs() < f32::EPSILON);
    }

    #[test]
    fn entering_the_run_state_spawns_the_main_building_at_full_health() {
        let mut app = test_app();
        app.insert_state(AppState::InRun);
        app.update();

        assert!((building_health(&mut app) - BUILDING_MAX_HEALTH).abs() < f32::EPSILON);
    }

    #[test]
    fn building_destroyed_ends_the_run_and_banks_earned_essence() {
        let mut app = test_app();
        app.insert_state(AppState::InRun);
        app.update();

        let building = {
            let mut buildings = app
                .world_mut()
                .query_filtered::<Entity, With<MainBuilding>>();
            buildings
                .single(app.world())
                .expect("spawn_building runs on entering InRun")
        };
        app.world_mut()
            .get_mut::<Health>(building)
            .expect("the main building has a Health component")
            .current = 0.0;
        app.insert_resource({
            let mut save = app.world().resource::<GameSave>().0;
            save.dark_essence = 5;
            GameSave(save)
        });

        app.update();
        // `NextState` only takes effect in the following frame's `StateTransition` schedule.
        app.update();

        assert_eq!(
            *app.world().resource::<State<AppState>>().get(),
            AppState::Menu
        );
    }

    #[test]
    fn enemies_spawn_on_the_ring_and_are_drawn_where_they_stand() {
        let mut app = running_app();
        for _ in 0..35 {
            app.update();
        }

        let mut enemies = app
            .world_mut()
            .query_filtered::<(&GroundPosition, &Transform), With<Enemy>>();
        let (ground, transform) = enemies
            .iter(app.world())
            .next()
            .expect("the first enemy spawns three seconds in");
        // Spawned a little under three seconds in, it has walked under a metre since.
        let walked = ENEMY_SPAWN_RADIUS - ground.0.length();
        assert!((0.0..1.0).contains(&walked), "walked {walked} m");
        assert!(
            transform
                .translation
                .truncate()
                .distance(to_screen(ground.0))
                < 1e-3
        );
    }

    #[test]
    fn enemies_walk_at_the_pace_their_walk_clip_was_animated_for() {
        let mut app = running_app();
        let start = Vec2::new(-60.0, 20.0);
        let enemy = spawn_enemy_at(&mut app, start);

        let mut walked = 0.0;
        let mut at = start;
        for _ in 0..10 {
            app.update();
            let now = ground_position(&app, enemy);
            walked += at.distance(now);
            at = now;
        }

        assert!(
            (walked - ENEMY_WALK_SPEED_M).abs() < 1e-3,
            "walked {walked} m"
        );
        // Across open ground the flow leads it more or less straight in.
        let off_line = at.perp_dot(start.normalize()).abs();
        assert!(off_line < 0.8, "{off_line} m off the straight line");
    }

    #[test]
    fn enemies_walk_round_what_stands_between_them_and_the_building() {
        let mut app = running_app();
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
        let enemy = spawn_enemy_at(&mut app, start);

        let mut struck = false;
        for _ in 0..400 {
            app.update();
            if app.world().get::<Enemy>(enemy).is_none()
                || app.world().get::<Striking>(enemy).is_some()
            {
                struck = true;
                break;
            }
            let at = ground_position(&app, enemy);
            assert!(
                !wall.contains(cell_of(at)),
                "walked through the wall at {at}"
            );
        }
        assert!(struck, "never reached the building");
    }

    #[test]
    fn enemies_stop_at_the_wall_wherever_they_come_from() {
        let mut app = running_app();
        let face = spawn_enemy_at(&mut app, Vec2::new(3.0, 3.0));
        let corner = spawn_enemy_at(&mut app, Vec2::new(4.0 * SQRT_2, 0.0));

        for _ in 0..30 {
            app.update();
        }

        for enemy in [face, corner] {
            let stopped_at = square_distance(ground_position(&app, enemy));
            assert!(
                (stopped_at - ENEMY_STRIKE_RANGE_M).abs() < 1e-4,
                "stopped at {stopped_at}"
            );
        }
    }

    #[test]
    fn a_strike_lands_once_after_the_attack_then_the_grunt_falls() {
        let mut app = running_app();
        let enemy = spawn_enemy_at(&mut app, Vec2::new(ENEMY_STRIKE_RANGE_M * SQRT_2, 0.0));

        app.update();
        assert!(app.world().get::<Striking>(enemy).is_some());
        assert!((building_health(&mut app) - BUILDING_MAX_HEALTH).abs() < f32::EPSILON);

        let strike_updates = ENEMY_STRIKE_TIME.as_millis() / STEP.as_millis();
        for _ in 0..strike_updates + 5 {
            app.update();
        }

        let health = building_health(&mut app);
        assert!((health - (BUILDING_MAX_HEALTH - ENEMY_STRIKE_DAMAGE)).abs() < f32::EPSILON);
        assert!(app.world().get::<Enemy>(enemy).is_none());
        assert!(app.world().get::<Fallen>(enemy).is_some());
        assert_eq!(app.world().resource::<RunEssence>().0, 1);
    }

    #[test]
    fn a_grunt_slain_mid_strike_falls_without_landing_it_and_banks_its_essence() {
        let mut app = running_app();
        let enemy = spawn_enemy_at(&mut app, Vec2::new(ENEMY_STRIKE_RANGE_M * SQRT_2, 0.0));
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

        assert!((building_health(&mut app) - BUILDING_MAX_HEALTH).abs() < f32::EPSILON);
        assert!(app.world().get::<Enemy>(enemy).is_none());
        assert!(app.world().get::<Striking>(enemy).is_none());
        assert!(app.world().get::<Fallen>(enemy).is_some());
        assert_eq!(app.world().resource::<RunEssence>().0, 1);
    }

    #[test]
    fn fallen_grunts_are_cleared_away_after_their_lifetime() {
        let mut app = running_app();
        let fallen = app.world_mut().spawn(Fallen::new()).id();

        let lifetime_updates = FALLEN_LIFETIME.as_millis() / STEP.as_millis();
        for _ in 1..lifetime_updates {
            app.update();
        }
        assert!(app.world().get_entity(fallen).is_ok());

        app.update();
        assert!(app.world().get_entity(fallen).is_err());
    }
}
