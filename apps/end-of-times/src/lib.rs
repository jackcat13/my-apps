//! Isometric pixel-art base-building survival game with run-based incremental meta-progression

mod camera;
mod control;
mod crowd;
mod economy;
mod health_bar;
mod hud;
mod iso;
mod map;
mod menu;
mod nav;
mod palette;
mod run;
mod save;
mod world;
mod xray;

use anyhow::{Result, anyhow};
use bevy::log::LogPlugin;
use bevy::prelude::*;
use camera::CameraPlugin;
use control::ControlPlugin;
use health_bar::HealthBarPlugin;
use hud::HudPlugin;
use menu::MenuPlugin;
use run::{GameSave, RunPlugin};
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
    let save_data = anyhow::Context::context(save::load(), "failed to load save data")?;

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
    app.insert_resource(GameSave(save_data));
    app.add_plugins((
        MenuPlugin,
        WorldPlugin,
        XrayPlugin,
        HudPlugin,
        HealthBarPlugin,
        CameraPlugin,
        ControlPlugin,
    ));
    match app.run() {
        AppExit::Success => Ok(()),
        AppExit::Error(code) => Err(anyhow!("app exited with code {code}")),
    }
}

fn spawn_camera(mut commands: Commands) {
    // Pixel art needs hard edges: smooth (anti-aliased) UI and multisampling would blur the
    // blocky look of the generated art and the pixel font (see `menu.rs`'s `FontSmoothing::None`).
    commands.spawn((Camera2d, Msaa::Off, UiAntiAlias::Off));
}

#[cfg(test)]
mod tests {
    use super::{BACKGROUND, configure};
    use bevy::prelude::*;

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
