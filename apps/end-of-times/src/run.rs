//! The in-run gameplay slice: one main building under siege from a continuous, escalating
//! spawn of one enemy type (`apps/end-of-times/docs/design.md`'s MVP slice: "one resource, one
//! building type, one enemy type — but with the persistent meta-currency from the start"). A
//! run always ends when the main building's health reaches zero; essence earned from kills
//! along the way is persisted the moment that happens, so it carries into the next run even
//! if the process exits right after.
//!
//! No player-controlled units, towers, or gathering exist yet — that's the design doc's "full
//! RTS-lite" scope, deferred past this first slice. The main building itself has no attack: it
//! is a passive target that only takes contact damage. Defensive capabilities (walls, turrets,
//! garrisoned units) are future player-built structures, not something the building does for
//! free — so this slice's survive-and-earn loop runs purely on the building's health pool
//! against the enemies' contact damage, with no combat on the player's side yet.

use core::f32::consts::TAU;
use core::time::Duration;

use bevy::prelude::*;
use bevy::state::app::StatesPlugin;

use crate::save::{self, SaveData};

/// Which screen the app is showing.
#[derive(States, Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AppState {
    #[default]
    Menu,
    InRun,
}

/// The main building never moves, so its position is a constant rather than a queried
/// `Transform` — this keeps every combat system free of a `MainBuilding`/`Enemy` query
/// conflict over `Transform` access. `pub(crate)` so `world::WorldPlugin` can derive an
/// enemy's facing direction (toward this point, matching `move_enemies` below) without
/// duplicating it.
pub(crate) const BUILDING_POSITION: Vec3 = Vec3::ZERO;

pub(crate) const BUILDING_MAX_HEALTH: f32 = 200.0;
/// Headless placeholder color for [`spawn_building`]'s `Sprite`, used as-is under
/// `MinimalPlugins` (tests); in the real, windowed app `world::WorldPlugin` swaps it for the
/// generated art the same frame the building spawns.
const BUILDING_COLOR: Color = Color::srgb(0.55, 0.42, 0.75);
/// Also the building's gameplay footprint (contact range, below) — kept in sync with the
/// display size `world::WorldPlugin` renders it at.
pub(crate) const BUILDING_SIZE: Vec2 = Vec2::splat(100.0);

const ENEMY_MAX_HEALTH: f32 = 20.0;
const ENEMY_MOVE_SPEED: f32 = 40.0;
const ENEMY_CONTACT_DAMAGE: f32 = 10.0;
/// Roughly `BUILDING_SIZE`'s half-extent plus `ENEMY_SIZE`'s, so contact fires when the two
/// sprites actually touch on screen rather than at an arbitrary distance.
const ENEMY_CONTACT_RADIUS: f32 = 70.0;
/// How long, in seconds, the first enemy of a run takes to reach the building from its spawn
/// ring — the time the player gets to start building before anything arrives. Drives
/// [`ENEMY_SPAWN_RADIUS`] below; `world::GROUND_SIZE` is in turn sized off that radius, so
/// changing either this or [`ENEMY_MOVE_SPEED`] grows or shrinks the ground to match.
const ENEMY_ARRIVAL_TIME_SECS: f32 = 120.0;
/// `pub(crate)` so `world::WorldPlugin` can size the ground texture to comfortably cover every
/// enemy's spawn ring without hard-coding this distance a second time.
pub(crate) const ENEMY_SPAWN_RADIUS: f32 = ENEMY_MOVE_SPEED * ENEMY_ARRIVAL_TIME_SECS;
const ENEMY_DARK_ESSENCE_REWARD: u32 = 1;
/// See [`BUILDING_COLOR`]'s doc comment — same headless-placeholder arrangement.
const ENEMY_COLOR: Color = Color::srgb(0.05, 0.05, 0.07);
pub(crate) const ENEMY_SIZE: Vec2 = Vec2::splat(40.0);
/// How far a spawned enemy's size can stray from [`ENEMY_SIZE`], as a fraction of it — 0.5
/// means anywhere from half to one-and-a-half times the base size.
const ENEMY_SIZE_VARIANCE: f32 = 0.5;

/// Brief bright flash where an enemy dies on contact, so a kill reads as an impact instead of
/// a silent despawn. An ember tone (not a flat white square) so it reads as deliberate VFX
/// rather than a missing-texture glitch; it also shrinks and fades out over its lifetime
/// (`despawn_expired_fx`) instead of popping in and out at full size.
const DEATH_FLASH_COLOR: Color = Color::srgb(1.0, 0.55, 0.2);
const DEATH_FLASH_SIZE: Vec2 = Vec2::splat(34.0);
const DEATH_FLASH_LIFETIME: Duration = Duration::from_millis(160);

/// Fastest the spawn interval ever ramps down to, no matter how long the run lasts.
const MIN_SPAWN_INTERVAL: Duration = Duration::from_millis(400);
const INITIAL_SPAWN_INTERVAL: Duration = Duration::from_secs(3);
/// How much the spawn interval shortens per second survived — a steady ramp standing in for
/// the design doc's "mixed ramp/dip" pacing; the dip part is deferred past this first slice.
const SPAWN_RAMP_PER_SECOND: Duration = Duration::from_millis(30);
/// Scatters spawn angles around the building without a real RNG dependency, the same trick
/// `menu.rs` uses for its ambient star/ember placement.
const SCATTER_STEP: f32 = 0.618_034;
/// Scatters enemy size scale the same way as `SCATTER_STEP`, but through a different
/// irrational step so the two sequences don't stay in lockstep (an enemy's size ending up
/// visibly correlated with its spawn angle).
const SIZE_SCATTER_STEP: f32 = 0.381_966;

/// Health shared by the main building and enemies. `pub(crate)` so `hud::update_building_hp_tooltip`
/// can read the building's current HP to show alongside `BUILDING_MAX_HEALTH`.
#[derive(Component, Debug)]
pub(crate) struct Health {
    pub(crate) current: f32,
}

/// Marks the player's single core structure; the run ends the moment its [`Health`] reaches
/// zero. `pub(crate)` so `world::WorldPlugin` can find it to swap in its real sprite.
#[derive(Component, Debug)]
pub(crate) struct MainBuilding;

/// How much bigger or smaller than [`ENEMY_SIZE`] one specific enemy renders, set once at spawn
/// so it keeps the same scale for its whole lifetime. `pub(crate)` so `world::WorldPlugin` can
/// read it when it swaps in the real sprite.
#[derive(Component, Debug)]
pub(crate) struct EnemySizeScale(pub(crate) f32);

/// Marks the one enemy type in this slice. `pub(crate)` so `world::WorldPlugin` can find it to
/// swap in its real sprite.
#[derive(Component, Debug)]
pub(crate) struct Enemy;

/// Marks a transient piece of combat feedback (an attack bolt or a death flash); despawned once
/// its timer runs out so these don't pile up over a long run.
#[derive(Component, Debug)]
struct FxLifetime(Timer);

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

/// Owns the in-run gameplay: spawning the building and enemies, combat, and ending the run.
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
            .add_systems(OnEnter(AppState::InRun), (spawn_building, reset_run))
            .add_systems(
                Update,
                (
                    spawn_enemies,
                    move_enemies,
                    enemy_contact_damage,
                    end_run_if_building_destroyed,
                    despawn_expired_fx,
                )
                    .chain()
                    .run_if(in_state(AppState::InRun)),
            );
    }
}

fn reset_run(mut essence: ResMut<RunEssence>, mut spawn_timer: ResMut<EnemySpawnTimer>) {
    *essence = RunEssence::default();
    *spawn_timer = EnemySpawnTimer::default();
}

fn spawn_building(mut commands: Commands) {
    commands.spawn((
        MainBuilding,
        Health {
            current: BUILDING_MAX_HEALTH,
        },
        Sprite::from_color(BUILDING_COLOR, BUILDING_SIZE),
        Transform::from_translation(BUILDING_POSITION),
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
                   required for a scatter angle or size scale"
    )]
    let scatter = spawn_timer.scatter as f32;
    let angle = scatter * SCATTER_STEP * TAU;
    let position =
        BUILDING_POSITION + Vec3::new(angle.cos(), angle.sin(), 0.0) * ENEMY_SPAWN_RADIUS;
    let size_scale =
        1.0 + ((scatter * SIZE_SCATTER_STEP).fract() - 0.5) * (2.0 * ENEMY_SIZE_VARIANCE);

    commands.spawn((
        Enemy,
        EnemySizeScale(size_scale),
        Health {
            current: ENEMY_MAX_HEALTH,
        },
        Sprite::from_color(ENEMY_COLOR, ENEMY_SIZE * size_scale),
        Transform::from_translation(position),
        DespawnOnExit(AppState::InRun),
    ));
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn move_enemies(time: Res<Time>, mut enemies: Query<&mut Transform, With<Enemy>>) {
    let delta = time.delta_secs();
    for mut transform in &mut enemies {
        let to_building = BUILDING_POSITION - transform.translation;
        let distance = to_building.length();
        if distance <= f32::EPSILON {
            continue;
        }
        let step = (ENEMY_MOVE_SPEED * delta).min(distance);
        transform.translation += to_building / distance * step;
    }
}

/// The building has no attack of its own — contact with an enemy is mutual: it damages the
/// building and destroys the enemy, banking its essence reward. A future player-built defense
/// (wall, turret, garrisoned unit) is what will stop enemies before they reach this point.
fn enemy_contact_damage(
    enemies: Query<(Entity, &Transform), With<Enemy>>,
    mut building: Query<&mut Health, With<MainBuilding>>,
    mut commands: Commands,
    mut run_essence: ResMut<RunEssence>,
) {
    let Ok(mut health) = building.single_mut() else {
        return;
    };
    for (entity, transform) in &enemies {
        if transform.translation.distance(BUILDING_POSITION) <= ENEMY_CONTACT_RADIUS {
            health.current -= ENEMY_CONTACT_DAMAGE;
            spawn_death_flash(&mut commands, transform.translation);
            commands.entity(entity).despawn();
            run_essence.0 = run_essence.0.saturating_add(ENEMY_DARK_ESSENCE_REWARD);
        }
    }
}

/// Spawns a brief bright flash at `at` — visual proof that a kill just happened there, instead
/// of the enemy simply disappearing.
fn spawn_death_flash(commands: &mut Commands, at: Vec3) {
    commands.spawn((
        Sprite::from_color(DEATH_FLASH_COLOR, DEATH_FLASH_SIZE),
        Transform::from_translation(at),
        FxLifetime(Timer::new(DEATH_FLASH_LIFETIME, TimerMode::Once)),
        DespawnOnExit(AppState::InRun),
    ));
}

/// Also shrinks and fades each FX sprite out over its lifetime (see [`DEATH_FLASH_COLOR`]'s
/// doc comment) rather than just deleting it once the timer runs out, so it reads as a quick
/// burst instead of a flat rectangle that's there one frame and gone the next.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn despawn_expired_fx(
    time: Res<Time>,
    mut commands: Commands,
    mut fx: Query<(Entity, &mut FxLifetime, &mut Sprite)>,
) {
    for (entity, mut fx, mut sprite) in &mut fx {
        fx.0.tick(time.delta());
        let remaining = fx.0.fraction_remaining();
        sprite.color.set_alpha(remaining);
        // Scaled from the fixed `DEATH_FLASH_SIZE` (the only FX today), not the sprite's own
        // current size, so this shrinks linearly with `remaining` instead of compounding frame
        // over frame.
        sprite.custom_size = Some(DEATH_FLASH_SIZE * remaining);
        if fx.0.just_finished() {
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
    use bevy::prelude::*;

    use super::{
        AppState, BUILDING_MAX_HEALTH, ENEMY_CONTACT_RADIUS, Enemy, GameSave, Health, MainBuilding,
        RunPlugin,
    };

    fn test_app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.insert_resource(GameSave::default());
        app.add_plugins(RunPlugin);
        app
    }

    #[test]
    fn entering_the_run_state_spawns_the_main_building_at_full_health() {
        let mut app = test_app();
        app.insert_state(AppState::InRun);
        app.update();

        let mut buildings = app.world_mut().query::<(&Health, &MainBuilding)>();
        let (health, _) = buildings
            .single(app.world())
            .expect("spawn_building runs on entering InRun");
        assert!((health.current - BUILDING_MAX_HEALTH).abs() < f32::EPSILON);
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
    fn enemies_only_damage_the_building_once_in_contact_range() {
        let mut app = test_app();
        app.insert_state(AppState::InRun);
        app.update();
        app.world_mut().spawn((
            Enemy,
            Health { current: 20.0 },
            Transform::from_xyz(ENEMY_CONTACT_RADIUS - 1.0, 0.0, 0.0),
        ));

        app.update();

        let mut buildings = app
            .world_mut()
            .query_filtered::<&Health, With<MainBuilding>>();
        let health = buildings
            .single(app.world())
            .expect("the main building is still alive after one hit");
        assert!(health.current < BUILDING_MAX_HEALTH);
        let mut enemies = app.world_mut().query_filtered::<Entity, With<Enemy>>();
        assert_eq!(enemies.iter(app.world()).count(), 0);
    }
}
