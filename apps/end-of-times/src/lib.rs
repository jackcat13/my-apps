//! Isometric pixel-art base-building survival game with run-based incremental meta-progression

use anyhow::{Result, anyhow};
use bevy::log::LogPlugin;
use bevy::prelude::*;

/// Background behind the isometric scene: deep purple-blue ambient, per the design's
/// locked art direction (`docs/new-game-design.md`).
const BACKGROUND: Color = Color::srgb(0.078, 0.059, 0.141);

/// Registers this app's own resources and systems, regardless of which plugin group runs
/// them. Kept separate from the windowed setup in [`run`] so it can be exercised under
/// [`MinimalPlugins`] in tests, with no window, GPU or audio device required.
fn configure(app: &mut App) {
    app.insert_resource(ClearColor(BACKGROUND))
        .add_systems(Startup, spawn_camera);
}

/// Runs the application to completion.
pub fn run() -> Result<()> {
    tracing::info!("end-of-times started");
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
            // This app's own `tracing-subscriber` setup in `main.rs` already installs the
            // global subscriber; a second one from `LogPlugin` would only log an error.
            .disable::<LogPlugin>(),
    );
    configure(&mut app);
    match app.run() {
        AppExit::Success => Ok(()),
        AppExit::Error(code) => Err(anyhow!("app exited with code {code}")),
    }
}

fn spawn_camera(mut commands: Commands) {
    commands.spawn(Camera2d);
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
