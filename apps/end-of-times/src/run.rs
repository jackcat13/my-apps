//! The run: one Town center under siege from a continuous, escalating spawn of monsters. A run
//! always ends when the town center's health reaches zero; essence earned from kills
//! along the way is persisted the moment that happens, so it carries into the next run even
//! if the process exits right after.
//!
//! This module holds what a run is made of: the building itself, [`Health`], the save, and the
//! order everything happens in. The monsters are in `monsters.rs`, the player's units in
//! `economy.rs`, and what they build in `buildings.rs`. The Town center has no attack: it is a
//! passive target, and defending it is up to the player's units and walls.
//!
//! Everything here is measured on the ground, in metres ([`GroundPosition`]); `iso.rs` turns
//! that into the screen pixels the baked art expects.

use core::time::Duration;
use std::path::PathBuf;

use bevy::prelude::*;
use bevy::state::app::StatesPlugin;

use crate::buildings::BuildingsPlugin;
use crate::crowd::{Crowd, separate_bodies};
use crate::economy::EconomyPlugin;
use crate::iso;
use crate::monsters::{
    Siege, fell_slain_enemies, land_strikes, move_enemies, spawn_enemies, start_strikes,
};
use crate::nav::{FlowField, NavGrid, refresh_flow_field};
use crate::save::{self, SaveData, SaveError};
use crate::skills::{SkillTree, Stat, Upgrades, apply_skills};

/// Which screen the app is showing.
#[derive(States, Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AppState {
    #[default]
    Menu,
    SkillTree,
    InRun,
}

pub(crate) const BUILDING_MAX_HEALTH: f32 = 200.0;
/// Half the width of the Town center's square base, in metres: the platform's
/// `FOOTPRINT_HALF` in `tools/art-rig/eot/assets/town_center.py`. Its sides run along the
/// model's X/Y axes, diagonally across the screen (see [`iso::square_distance`]).
pub(crate) const BUILDING_FOOTPRINT_HALF_M: f32 = 2.9;
/// The building stands at the ground origin, so [`iso::depth`] would put it level with an enemy
/// right beside its left or right corner. Sitting a hair further back lets that enemy win the tie.
const BUILDING_Z: f32 = -0.0005;

/// How long a fallen unit lies on the ground before it is cleared away: long enough for its
/// death clip and a slow fade (`world.rs` checks both fit).
pub(crate) const FALLEN_LIFETIME: Duration = Duration::from_secs(5);

/// Health of the town center, enemies and villagers: what is left of it, out of `max`. Trees,
/// ore nodes and farms read theirs off what they hold, or how far they are built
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
pub(crate) struct TownCenter;

/// How far the settlement has come: which look the Town center wears (`world.rs`).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub(crate) enum Age {
    #[default]
    First,
    Middle,
}

impl Age {
    #[cfg(test)]
    pub(crate) const ALL: [Self; 2] = [Self::First, Self::Middle];

    /// The age every run starts in with those upgrades.
    pub(crate) fn of(upgrades: &Upgrades) -> Self {
        if upgrades.has(Stat::MiddleAge) {
            Self::Middle
        } else {
            Self::First
        }
    }
}

/// What is left of a slain monster, villager or fighter: no longer in the fight, cleared away once
/// the timer runs out. `pub(crate)` so `world.rs` plays the death clip and fades it out.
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

/// The persisted save data: loaded once at startup, and written back to disk whenever a run ends,
/// a skill is bought or the Scavenger falls.
#[derive(Resource, Debug, Default)]
pub struct GameSave {
    pub(crate) data: SaveData,
    /// Where it is written. `None` by default, so that a test can never overwrite the player's
    /// own save.
    path: Option<PathBuf>,
}

impl GameSave {
    pub fn new(data: SaveData, path: PathBuf) -> Self {
        Self {
            data,
            path: Some(path),
        }
    }

    /// Writes everything saved so far to disk.
    pub(crate) fn persist(&self) -> Result<(), SaveError> {
        self.path
            .as_deref()
            .map_or(Ok(()), |path| save::save(&self.data, path))
    }

    /// Adds Dark essence to what is banked.
    pub(crate) fn bank(&mut self, essence: u32) {
        self.data.dark_essence = self.data.dark_essence.saturating_add(essence);
    }

    #[cfg(test)]
    pub(crate) fn holding(data: SaveData) -> Self {
        Self { data, path: None }
    }
}

/// Dark essence earned so far in the current run; folded into [`GameSave`] and written to
/// disk when the run ends.
#[derive(Resource, Debug, Default)]
pub(crate) struct RunEssence(pub(crate) u32);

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
            .init_resource::<Siege>()
            .init_resource::<NavGrid>()
            .init_resource::<FlowField>()
            .init_resource::<Crowd>()
            .init_resource::<SkillTree>()
            .init_resource::<Upgrades>()
            .add_plugins((EconomyPlugin, BuildingsPlugin))
            .add_systems(
                OnEnter(AppState::InRun),
                (apply_skills, spawn_building, reset_run).chain(),
            )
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
                (separate_bodies, iso::place_on_screen)
                    .chain()
                    .after(Simulation)
                    .run_if(in_state(AppState::InRun)),
            );
    }
}

fn reset_run(mut essence: ResMut<RunEssence>, mut siege: ResMut<Siege>) {
    *essence = RunEssence::default();
    *siege = Siege::default();
}

/// The Town center where it always stands, with no gameplay attached. `pub(crate)` so the main
/// menu's scene (`menu.rs`) can show the same one the run defends.
pub(crate) fn town_center(age: Age) -> impl Bundle {
    (age, TownCenter, Transform::from_xyz(0.0, 0.0, BUILDING_Z))
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn spawn_building(mut commands: Commands, upgrades: Res<Upgrades>) {
    commands.spawn((
        town_center(Age::of(&upgrades)),
        Health::full(BUILDING_MAX_HEALTH + upgrades.bonus(Stat::TownCenterHealth)),
        DespawnOnExit(AppState::InRun),
    ));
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
    building: Query<(Entity, &Health), With<TownCenter>>,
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
    game_save.bank(run_essence.0);
    game_save.persist()?;
    next_state.set(AppState::Menu);
    Ok(())
}

#[cfg(test)]
mod tests {
    use core::time::Duration;

    use bevy::prelude::*;
    use bevy::time::TimeUpdateStrategy;

    use super::{
        Age, AppState, BUILDING_MAX_HEALTH, FALLEN_LIFETIME, Fallen, GameSave, Health, RunEssence,
        RunPlugin, TownCenter,
    };
    use crate::economy::Terrain;
    use crate::save::SaveData;
    use crate::skills::SkillTree;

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
            .query_filtered::<&Health, With<TownCenter>>();
        buildings
            .single(app.world())
            .expect("the town center is still standing")
            .current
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
    fn entering_the_run_state_spawns_the_town_center_at_full_health() {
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
            let mut buildings = app.world_mut().query_filtered::<Entity, With<TownCenter>>();
            buildings
                .single(app.world())
                .expect("spawn_building runs on entering InRun")
        };
        app.world_mut()
            .get_mut::<Health>(building)
            .expect("the town center has a Health component")
            .current = 0.0;
        app.world_mut().resource_mut::<GameSave>().bank(5);
        app.insert_resource(RunEssence(7));

        app.update();
        // `NextState` only takes effect in the following frame's `StateTransition` schedule.
        app.update();

        assert_eq!(
            *app.world().resource::<State<AppState>>().get(),
            AppState::Menu
        );
        assert_eq!(app.world().resource::<GameSave>().data.dark_essence, 12);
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

    #[test]
    fn middle_age_starts_the_run_in_it_with_a_sturdier_town_center() {
        let mut app = test_app();
        app.insert_resource(SkillTree::load().expect("the tree loads"));
        let mut save = SaveData::default();
        save.skills.insert("unlock_middle_age".to_owned(), 1);
        app.insert_resource(GameSave::holding(save));
        app.insert_state(AppState::InRun);
        app.update();

        let health = building_health(&mut app);
        assert!((health - 400.0).abs() < f32::EPSILON, "{health}");
        let age = app
            .world_mut()
            .query_filtered::<&Age, With<TownCenter>>()
            .single(app.world())
            .copied();
        assert_eq!(age.ok(), Some(Age::Middle));
    }
}
