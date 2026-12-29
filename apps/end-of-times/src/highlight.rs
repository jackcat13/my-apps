//! Outlines the tree or ore node a right click would send the selected villagers to, so it is clear
//! which one of a dense forest the cursor is on. `control.rs` says which ([`AimedNode`]).
//!
//! The outline follows the drawn pixels, in one palette colour, and draws over whatever stands in
//! front, so all of it shows. The outline sheets are cut from the loaded sheets on the CPU, the
//! first time something on each is pointed at. Reads loaded images, so like `xray.rs` it is kept
//! out of `configure`.

use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::sprite::Anchor;

use crate::economy::ResourceNode;
use crate::palette::EMBER5;
use crate::xray::{SOLID, is_rgba8};

/// Where the outline draws: above the silhouettes (`xray::GHOST_Z`) and below the health bars
/// (`health_bar::BAR_Z`).
const OUTLINE_Z: f32 = 55.0;

/// The tree or ore node a right click would send the selected villagers to, if any.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AimedNode(pub(crate) Option<Entity>);

/// Adds the outline. See the module doc comment.
#[derive(Debug, Default)]
pub struct HighlightPlugin;

impl Plugin for HighlightPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AimedNode>()
            .init_resource::<OutlineSheets>()
            .add_systems(PostUpdate, show_outline.before(TransformSystems::Propagate));
    }
}

/// The outline, a child of the node it is round.
#[derive(Component, Debug)]
struct Outline;

/// The outline sheet cut from each sheet so far.
#[derive(Resource, Debug, Default)]
struct OutlineSheets(HashMap<AssetId<Image>, Handle<Image>>);

impl OutlineSheets {
    /// The outlines of `source`'s frames, or `None` until it has loaded.
    fn of(&mut self, source: &Handle<Image>, images: &mut Assets<Image>) -> Option<Handle<Image>> {
        if let Some(sheet) = self.0.get(&source.id()) {
            return Some(sheet.clone());
        }
        let outlines = outlines_of(images.get(source)?)?;
        let sheet = images.add(outlines);
        self.0.insert(source.id(), sheet.clone());
        Some(sheet)
    }
}

type NodeData = (&'static Sprite, &'static Anchor, &'static Transform);

/// Keeps the outline round the [`AimedNode`], and round nothing else.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn show_outline(
    mut commands: Commands,
    aimed: Res<AimedNode>,
    mut sheets: ResMut<OutlineSheets>,
    mut images: ResMut<Assets<Image>>,
    nodes: Query<NodeData, With<ResourceNode>>,
    outlines: Query<(Entity, &ChildOf), With<Outline>>,
) {
    let mut already = false;
    for (outline, node) in &outlines {
        if Some(node.parent()) == aimed.0 {
            already = true;
        } else {
            commands.entity(outline).despawn();
        }
    }
    if already {
        return;
    }
    let Some(node) = aimed.0 else {
        return;
    };
    // Felled since it was pointed at, or not dressed yet.
    let Ok((sprite, anchor, transform)) = nodes.get(node) else {
        return;
    };
    let Some(image) = sheets.of(&sprite.image, &mut images) else {
        return;
    };
    commands.entity(node).with_child((
        Outline,
        Sprite {
            image,
            texture_atlas: sprite.texture_atlas.clone(),
            color: EMBER5,
            ..default()
        },
        *anchor,
        Transform::from_xyz(0.0, 0.0, OUTLINE_Z - transform.translation.z),
    ));
}

/// `image` with the pixels on either side of its solid shapes' edges white, making a line two
/// pixels wide, and every other pixel clear. The half-transparent contact shadow is no part of the
/// shape. `None` for an image that isn't 8-bit RGBA with its pixels in the main world.
fn outlines_of(image: &Image) -> Option<Image> {
    if !is_rgba8(image) {
        return None;
    }
    let width = usize::try_from(image.width()).ok()?;
    let solid: Vec<bool> = (image.data.as_ref()?.as_chunks::<4>().0.iter())
        .map(|&[.., alpha]| alpha == SOLID)
        .collect();
    let mut outlines = image.clone();
    let pixels = outlines.data.as_mut()?.as_chunks_mut::<4>().0;
    for (i, pixel) in pixels.iter_mut().enumerate() {
        let x = i % width;
        let beside = [
            (x > 0).then(|| i - 1),
            (x + 1 < width).then_some(i + 1),
            i.checked_sub(width),
            Some(i + width),
        ];
        let inside = solid.get(i);
        let on_edge = (beside.into_iter().flatten())
            .filter_map(|j| solid.get(j))
            .any(|other| Some(other) != inside);
        pixel.fill(if on_edge { u8::MAX } else { 0 });
    }
    Some(outlines)
}

#[cfg(test)]
mod tests {
    use bevy::asset::RenderAssetUsages;
    use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
    use bevy::prelude::*;
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    use bevy::sprite::Anchor;

    use super::{AimedNode, HighlightPlugin, Outline, outlines_of};
    use crate::economy::{ResourceKind, ResourceNode};

    const NONE: [Entity; 0] = [];

    /// A `size`×`size` image from the alpha of each pixel.
    fn image(size: u32, alphas: &[u8]) -> Image {
        Image::new(
            Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            alphas.iter().flat_map(|&alpha| [9, 9, 9, alpha]).collect(),
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        )
    }

    fn alphas(image: &Image) -> Vec<u8> {
        let data = image.data.as_ref().expect("has pixels");
        data.as_chunks::<4>().0.iter().map(|p| p[3]).collect()
    }

    #[test]
    fn the_outline_runs_along_both_sides_of_the_edge_and_ignores_the_shadow() {
        // A solid 3×3 block in the top-left corner, and a shadow in the bottom-right one.
        #[rustfmt::skip]
        let source = image(5, &[
            255, 255, 255, 0, 0,
            255, 255, 255, 0, 0,
            255, 255, 255, 0, 0,
            0,   0,   0,   0, 0,
            0,   0,   0,   0, 150,
        ]);
        #[rustfmt::skip]
        let expected = [
            0,   0,   255, 255, 0,
            0,   0,   255, 255, 0,
            255, 255, 255, 255, 0,
            255, 255, 255, 0,   0,
            0,   0,   0,   0,   0,
        ];
        let outlines = outlines_of(&source).expect("8-bit RGBA");
        assert_eq!(alphas(&outlines), expected);
    }

    #[test]
    fn the_baked_sheets_can_be_outlined_without_cutting_a_frame_short() {
        for (bytes, frame) in [
            (&include_bytes!("../assets/images/world/trees.png")[..], 101),
            (&include_bytes!("../assets/images/world/ores.png")[..], 36),
        ] {
            let sheet = Image::from_buffer(
                bytes,
                ImageType::Extension("png"),
                CompressedImageFormats::NONE,
                true,
                ImageSampler::nearest(),
                RenderAssetUsages::default(),
            )
            .expect("a PNG");
            assert!(outlines_of(&sheet).is_some());
            let (width, height) = (sheet.width() as usize, sheet.height() as usize);
            for (i, alpha) in alphas(&sheet).into_iter().enumerate() {
                let (x, y) = (i % width % frame, i / width);
                let border = x == 0 || x + 1 == frame || y == 0 || y + 1 == height;
                assert!(!border || alpha < 255, "solid at {x}, {y} on the border");
            }
        }
    }

    /// The nodes with an outline.
    fn outlined(app: &mut App) -> Vec<Entity> {
        app.update();
        let mut outlines = app.world_mut().query_filtered::<&ChildOf, With<Outline>>();
        outlines.iter(app.world()).map(ChildOf::parent).collect()
    }

    #[test]
    fn only_the_node_pointed_at_is_outlined() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .add_plugins(HighlightPlugin);
        let sheet = app
            .world_mut()
            .resource_mut::<Assets<Image>>()
            .add(image(1, &[255]));
        let [first, second] = [(); 2].map(|()| {
            app.world_mut()
                .spawn((
                    ResourceNode {
                        kind: ResourceKind::Wood,
                        remaining: 1,
                    },
                    Sprite::from_image(sheet.clone()),
                    Anchor::BOTTOM_CENTER,
                ))
                .id()
        });
        assert_eq!(outlined(&mut app), NONE);

        app.insert_resource(AimedNode(Some(first)));
        assert_eq!(outlined(&mut app), [first]);
        assert_eq!(outlined(&mut app), [first], "one outline, not one a frame");
        app.insert_resource(AimedNode(Some(second)));
        assert_eq!(outlined(&mut app), [second]);

        // Felled while pointed at.
        app.world_mut().despawn(second);
        assert_eq!(outlined(&mut app), NONE);
        app.insert_resource(AimedNode(Some(first)));
        assert_eq!(outlined(&mut app), [first]);
        app.insert_resource(AimedNode(None));
        assert_eq!(outlined(&mut app), NONE);
    }
}
