//! The mouse cursor: a pointer, a pointing finger over a unit, a sword over an enemy there is
//! someone to send against. The images are drawn by `tools/art-rig/eot/assets/cursors.py`;
//! `control.rs` decides which one it is, and this module hands it to the window.

use bevy::prelude::*;
use bevy::window::{CursorIcon, CustomCursor, CustomCursorImage, PrimaryWindow};

/// Which cursor is showing.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Cursor {
    #[default]
    Pointer,
    Finger,
    Sword,
}

impl Cursor {
    const ALL: [Self; 3] = [Self::Pointer, Self::Finger, Self::Sword];

    const fn image(self) -> &'static str {
        match self {
            Self::Pointer => "images/ui/cursor_pointer.png",
            Self::Finger => "images/ui/cursor_finger.png",
            Self::Sword => "images/ui/cursor_sword.png",
        }
    }

    /// The pixel of the image that points, from its top-left.
    const fn hotspot(self) -> (u16, u16) {
        match self {
            Self::Pointer | Self::Sword => (0, 0),
            Self::Finger => (12, 0),
        }
    }
}

/// Every cursor's image, kept loaded so that a change shows at once.
#[derive(Resource, Debug)]
struct CursorImages([(Cursor, Handle<Image>); 3]);

/// Owns the window's cursor, in every state.
#[derive(Debug, Default)]
pub struct CursorPlugin;

impl Plugin for CursorPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Cursor>()
            .add_systems(Startup, load_images)
            .add_systems(PostUpdate, show_cursor);
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn load_images(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands.insert_resource(CursorImages(
        Cursor::ALL.map(|cursor| (cursor, asset_server.load(cursor.image()))),
    ));
}

/// Gives the window the cursor chosen, once its image is loaded, and only when it changes: each
/// write makes the window set its cursor again.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn show_cursor(
    mut commands: Commands,
    cursor: Res<Cursor>,
    cursors: Res<CursorImages>,
    images: Res<Assets<Image>>,
    windows: Query<Entity, With<PrimaryWindow>>,
    mut shown: Local<Option<Cursor>>,
) {
    if *shown == Some(*cursor) {
        return;
    }
    let Ok(window) = windows.single() else {
        return;
    };
    let loaded = cursors
        .0
        .iter()
        .find(|(kind, image)| *kind == *cursor && images.contains(image));
    let Some((kind, image)) = loaded else {
        return;
    };
    let icon = CursorIcon::Custom(CustomCursor::Image(CustomCursorImage {
        handle: image.clone(),
        hotspot: kind.hotspot(),
        ..default()
    }));
    commands.entity(window).insert(icon);
    *shown = Some(*cursor);
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::Duration;

    use bevy::asset::RenderAssetUsages;
    use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
    use bevy::prelude::*;
    use bevy::window::{CursorIcon, CustomCursor, PrimaryWindow};

    use super::Cursor;
    use crate::testing::whole_game;

    #[test]
    fn every_cursor_is_an_image_that_points_with_a_drawn_pixel() {
        for cursor in Cursor::ALL {
            let path = Path::new("assets").join(cursor.image());
            let bytes = std::fs::read(&path).expect("the cursor is baked");
            let image = Image::from_buffer(
                &bytes,
                ImageType::Extension("png"),
                CompressedImageFormats::NONE,
                true,
                ImageSampler::nearest(),
                RenderAssetUsages::default(),
            )
            .expect("a PNG");
            assert_eq!(image.size(), UVec2::splat(32), "{cursor:?}");
            let (x, y) = cursor.hotspot();
            let tip = image
                .get_color_at(x.into(), y.into())
                .expect("the hotspot is on the image");
            assert_eq!(tip.alpha(), 1.0, "{cursor:?} points with a clear pixel");
        }
    }

    #[test]
    fn the_window_takes_the_cursor_chosen() {
        let mut app = whole_game(0);
        for cursor in [Cursor::Pointer, Cursor::Sword, Cursor::Finger] {
            app.insert_resource(cursor);
            let shown = (0..500).any(|_| {
                app.update();
                std::thread::sleep(Duration::from_millis(2));
                let mut windows = app
                    .world_mut()
                    .query_filtered::<&CursorIcon, With<PrimaryWindow>>();
                matches!(
                    windows.single(app.world()),
                    Ok(CursorIcon::Custom(CustomCursor::Image(image)))
                        if image.handle.path().is_some_and(|path| path.path() == Path::new(cursor.image()))
                            && image.hotspot == cursor.hotspot()
                )
            });
            assert!(shown, "{cursor:?}");
        }
    }
}
