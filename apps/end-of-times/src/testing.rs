//! What the tests of several modules need to drive a run with no window.

use core::time::Duration;

use bevy::audio::AudioPlugin;
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::log::LogPlugin;
use bevy::prelude::*;
use bevy::render::RenderPlugin;
use bevy::render::settings::{RenderCreation, WgpuSettings};
use bevy::time::TimeUpdateStrategy;
use bevy::window::PrimaryWindow;
use bevy::winit::WinitPlugin;

use crate::economy::{Stock, Terrain};
use crate::iso::GroundPosition;
use crate::nav::{Footprint, NavGrid, building_footprint};
use crate::run::{AppState, GameSave, Health, RunPlugin, TownCenter};
use crate::save::SaveData;
use crate::skills::{SkillTree, Upgrades};
use crate::{add_screens, configure};

/// How far the clock goes each update.
pub(crate) const STEP: Duration = Duration::from_millis(100);

/// A run in progress on bare ground with `upgrades` bought, a full stock, and a clock that goes
/// on [`STEP`] per update.
pub(crate) fn run_with(upgrades: Upgrades) -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.insert_resource(GameSave::default());
    app.add_plugins(RunPlugin);
    app.insert_resource(Terrain::Bare);
    app.insert_resource(TimeUpdateStrategy::ManualDuration(STEP));
    app.insert_state(AppState::InRun);
    app.update();
    app.insert_resource(upgrades);
    app.world_mut().resource_mut::<Stock>().fill(10_000);
    app
}

pub(crate) fn run_for(app: &mut App, time: Duration) {
    for _ in 0..time.as_millis() / STEP.as_millis() {
        app.update();
    }
}

pub(crate) fn ground(app: &App, entity: Entity) -> Vec2 {
    app.world()
        .get::<GroundPosition>(entity)
        .expect("placed on the ground")
        .0
}

pub(crate) fn health(app: &App, entity: Entity) -> f32 {
    app.world()
        .get::<Health>(entity)
        .expect("has health")
        .current
}

pub(crate) fn town_center_health(app: &mut App) -> f32 {
    app.world_mut()
        .query_filtered::<&Health, With<TownCenter>>()
        .single(app.world())
        .expect("the town center is still standing")
        .current
}

/// Blocks a ring of cells `out` metres from the Town center for everyone, but for `gaps`.
pub(crate) fn ring_of_rock(app: &mut App, out: i32, gaps: &[IVec2]) {
    let base = building_footprint();
    let outer = Footprint {
        min: base.min - out,
        max: base.max + out,
    };
    let mut grid = app.world_mut().resource_mut::<NavGrid>();
    for cell in outer.cells() {
        let edge = cell.x == outer.min.x
            || cell.x == outer.max.x
            || cell.y == outer.min.y
            || cell.y == outer.max.y;
        if edge && !gaps.contains(&cell) {
            grid.block(Footprint::cell(cell));
        }
    }
}

/// The whole game as [`crate::run`] builds it, but with no window, GPU, sound or save file.
pub(crate) fn whole_game(dark_essence: u32) -> App {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(RenderPlugin {
                render_creation: RenderCreation::Automatic(Box::new(WgpuSettings {
                    backends: None,
                    ..default()
                })),
                ..default()
            })
            .disable::<WinitPlugin>()
            .disable::<AudioPlugin>()
            .disable::<LogPlugin>(),
    );
    configure(&mut app);
    let mut save = GameSave::default();
    save.data = SaveData {
        dark_essence,
        ..default()
    };
    app.insert_resource(save);
    app.insert_resource(SkillTree::load().expect("the committed tree loads"));
    add_screens(&mut app);
    app.finish();
    app.cleanup();
    app.update();
    app
}

pub(crate) fn go_to(app: &mut App, state: AppState) {
    app.world_mut()
        .resource_mut::<NextState<AppState>>()
        .set(state);
    frames(app, 5);
}

pub(crate) fn frames(app: &mut App, count: usize) {
    for _ in 0..count {
        app.update();
    }
}

/// Presses the key at `position`, which types `typed`, runs one frame with it down, then has it let
/// go for the next.
pub(crate) fn press(app: &mut App, position: KeyCode, typed: &str) {
    let window = app
        .world_mut()
        .query_filtered::<Entity, With<PrimaryWindow>>()
        .single(app.world())
        .expect("the game's window");
    let logical_key = match position {
        KeyCode::Escape => Key::Escape,
        _ => Key::Character(typed.into()),
    };
    let stroke = |state| KeyboardInput {
        key_code: position,
        logical_key: logical_key.clone(),
        state,
        text: None,
        repeat: false,
        window,
    };
    app.world_mut().write_message(stroke(ButtonState::Pressed));
    app.update();
    app.world_mut().write_message(stroke(ButtonState::Released));
}
