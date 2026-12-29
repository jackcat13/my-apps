//! Isometric pixel-art base-building survival game with run-based incremental meta-progression

mod art;
mod balance;
mod boss_bar;
mod buildings;
mod camera;
mod control;
mod crowd;
mod cursor;
mod economy;
mod health_bar;
mod highlight;
mod hud;
mod iso;
mod keys;
mod map;
mod menu;
mod monsters;
mod nav;
mod palette;
mod run;
mod save;
mod settings;
mod skill_screen;
mod skills;
#[cfg(test)]
mod testing;
mod world;
mod xray;

use anyhow::{Result, anyhow};
use bevy::log::LogPlugin;
use bevy::prelude::*;
use boss_bar::BossBarPlugin;
use camera::CameraPlugin;
use control::ControlPlugin;
use cursor::CursorPlugin;
use health_bar::HealthBarPlugin;
use highlight::HighlightPlugin;
use hud::HudPlugin;
use keys::{KeysPlugin, Layout};
use menu::MenuPlugin;
use run::{GameSave, RunPlugin};
use settings::SettingsPlugin;
use skill_screen::SkillScreenPlugin;
use skills::SkillTree;
use world::WorldPlugin;
use xray::XrayPlugin;

/// Background behind the isometric scene: deep purple-blue ambient, per the design's
/// locked art direction (`apps/end-of-times/docs/design.md`).
const BACKGROUND: Color = Color::srgb(0.078, 0.059, 0.141);

/// Registers this app's own resources and systems, regardless of which plugin group runs
/// them. Kept separate from the windowed setup in [`run`] so it can be exercised under
/// [`MinimalPlugins`] in tests, with no window, GPU or audio device required.
fn configure(app: &mut App) {
    app.insert_resource(ClearColor(BACKGROUND))
        .add_systems(Startup, spawn_camera)
        .add_plugins(RunPlugin);
}

/// Runs the application to completion.
pub fn run() -> Result<()> {
    tracing::info!("end-of-times started");
    // `.context()` is ambiguous with `bevy_ecs::error::ContextExt` from the `bevy::prelude::*`
    // glob import above; call `anyhow::Context` explicitly to disambiguate.
    let save_path = anyhow::Context::context(save::path(), "failed to locate the save file")?;
    let save_data = anyhow::Context::context(save::load(&save_path), "failed to load save data")?;
    let skill_tree = anyhow::Context::context(SkillTree::load(), "failed to load the skill tree")?;

    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "End of Times".to_string(),
                    ..default()
                }),
                ..default()
            })
            // Pixel art requires nearest-neighbor texture sampling; Bevy's default linear filter
            // blurs sprite edges and downscaled tiles (matches Msaa::Off / UiAntiAlias::Off below).
            .set(ImagePlugin::default_nearest())
            // This app's own `tracing-subscriber` setup in `main.rs` already installs the
            // global subscriber; a second one from `LogPlugin` would only log an error.
            .disable::<LogPlugin>(),
    );
    configure(&mut app);
    app.insert_resource(GameSave::new(save_data, save_path));
    app.insert_resource(skill_tree);
    let locale = sys_locale::get_locale().unwrap_or_default();
    app.insert_resource(Layout::of_locale(&locale));
    add_screens(&mut app);
    match app.run() {
        AppExit::Success => Ok(()),
        AppExit::Error(code) => Err(anyhow!("app exited with code {code}")),
    }
}

/// Everything the player sees and controls. Unlike [`configure`], it needs what `DefaultPlugins`
/// sets up.
fn add_screens(app: &mut App) {
    app.add_plugins((
        MenuPlugin,
        SkillScreenPlugin,
        WorldPlugin,
        XrayPlugin,
        HighlightPlugin,
        HudPlugin,
        BossBarPlugin,
        HealthBarPlugin,
        CameraPlugin,
        ControlPlugin,
        CursorPlugin,
        KeysPlugin,
        SettingsPlugin,
    ));
}

fn spawn_camera(mut commands: Commands) {
    // Pixel art needs hard edges: smooth (anti-aliased) UI and multisampling would blur the
    // blocky look of the generated art and the pixel font (see `menu.rs`'s `FontSmoothing::None`).
    commands.spawn((Camera2d, Msaa::Off, UiAntiAlias::Off));
}

#[cfg(test)]
mod tests {
    use bevy::prelude::*;

    use super::{BACKGROUND, configure};
    use crate::buildings::{Building, PlaceBuilding, Structure};
    use crate::control::Selected;
    use crate::economy::{Stock, Terrain, fighter};
    use crate::monsters::{MonsterKind, fresh};
    use crate::run::{AppState, GameSave, Health, TownCenter};
    use crate::skills::SkillTree;
    use crate::testing::{frames, go_to, whole_game};

    fn all<F: bevy::ecs::query::QueryFilter>(app: &mut App) -> Vec<Entity> {
        let mut found = app.world_mut().query_filtered::<Entity, F>();
        found.iter(app.world()).collect()
    }

    #[test]
    fn a_run_draws_everything_that_can_stand_in_it_in_both_ages() {
        for middle_age in [false, true] {
            let mut app = whole_game(0);
            if middle_age {
                let tree = SkillTree::load().expect("the committed tree loads");
                app.world_mut().resource_mut::<GameSave>().data.skills = tree
                    .skills
                    .iter()
                    .map(|skill| (skill.id.clone(), skill.max_rank))
                    .collect();
            }
            // A run on the real map, then a second one with room to build.
            go_to(&mut app, AppState::InRun);
            go_to(&mut app, AppState::Menu);
            app.insert_resource(Terrain::Bare);
            go_to(&mut app, AppState::InRun);

            app.world_mut().resource_mut::<Stock>().fill(10_000);
            for (kind, x) in Structure::ALL.into_iter().zip([10, 15, 20, 25, 30]) {
                app.world_mut().write_message(PlaceBuilding {
                    kind,
                    sites: vec![IVec2::new(x, 10)],
                    builders: Vec::new(),
                });
            }
            for (kind, x) in MonsterKind::ALL.into_iter().zip([-20.0, -25.0, -30.0]) {
                app.world_mut().spawn(fresh(kind, Vec2::new(x, 0.0)));
            }
            app.world_mut()
                .spawn(fighter(Vec2::new(10.0, -10.0), Health::full(50.0)));
            frames(&mut app, 20);
            let built = all::<With<Building>>(&mut app);
            assert_eq!(built.len(), if middle_age { 5 } else { 0 });

            let town_center = all::<With<TownCenter>>(&mut app);
            for thing in built.into_iter().chain(town_center) {
                app.world_mut().entity_mut(thing).insert(Selected);
                app.world_mut()
                    .get_mut::<Health>(thing)
                    .expect("has health")
                    .current = 1.0;
                frames(&mut app, 3);
                app.world_mut().entity_mut(thing).remove::<Selected>();
            }
            go_to(&mut app, AppState::Menu);
        }
    }

    #[test]
    fn sets_the_background_and_spawns_a_camera() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        configure(&mut app);
        app.update();

        assert_eq!(app.world().resource::<ClearColor>().0, BACKGROUND);
        let mut cameras = app.world_mut().query::<&Camera2d>();
        assert_eq!(cameras.iter(app.world()).count(), 1);
    }
}
