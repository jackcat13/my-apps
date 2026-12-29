//! Shows units through whatever stands in front of them. A unit or monster that walks behind
//! a tree, an ore heap, the Town center, a building or a boss would otherwise vanish; while most of it is
//! hidden, a silhouette of it draws over everything: units in ember, monsters in essence (their eyes'
//! colour), so friend and foe still read apart. Bosses tower over all of it and need none.
//!
//! The silhouette is the unit's own frame with every solid pixel on a checkerboard set to white
//! and every other pixel cleared (the half-transparent contact shadow included), tinted by the
//! sprite colour. A dither rather than a translucent fill keeps every drawn pixel an exact palette
//! colour, as the art pipeline requires (`docs/asset-pipeline.md`), and still lets the occluder
//! show through. The mask sheets are built once, on the CPU, from the loaded sheets.
//!
//! Hidden means measured on the drawn pixels, not on gameplay shapes: a sample of the unit's
//! solid pixels is checked against the solid pixels of the sprites drawn in front of it, so a
//! thin trunk hides too little to count while a crown or a wall hides enough.
//!
//! Kept out of `configure` for the same reason as `world.rs`: it reads loaded images, which only
//! `DefaultPlugins` provides.

use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::sprite::Anchor;

use crate::buildings::Building;
use crate::economy::{ResourceNode, Unit};
use crate::iso::{GroundPosition, to_ground};
use crate::monsters::Enemy;
use crate::nav::{MAP_CELLS, cell_of};
use crate::palette::{EMBER4, ESSENCE3};
use crate::run::{Fallen, TownCenter};

/// Where silhouettes draw: above every sprite on the ground (`iso::depth` keeps those within a
/// few units of 0) and below the HUD's markers (`hud::MARKER_Z`).
const GHOST_Z: f32 = 50.0;
/// The share of a unit's solid pixels that must be covered before its silhouette shows. Low
/// enough that a unit with only its legs showing gets one, high enough that a trunk across its
/// middle doesn't.
const HIDDEN_SHARE: f32 = 0.4;
/// Every how many pixels, each way, a unit's frame is sampled.
const SAMPLE_STEP_PX: usize = 3;
/// How far from a unit, in screen pixels, a resource node can stand and still be drawn over it:
/// a tree reaches 127 px above its base and 60 px to one side (`trees.atlas.ron`), and a unit's
/// frame 38 px below its feet and 77 px to either side (`fighter.atlas.ron`, its spear lowered).
const REACH_UP_PX: f32 = 170.0;
const REACH_SIDE_PX: f32 = 140.0;
/// A solid pixel, as the bake writes it: the contact shadow is half transparent.
pub(crate) const SOLID: u8 = u8::MAX;

/// Adds the silhouettes. See the module doc comment.
#[derive(Debug, Default)]
pub struct XrayPlugin;

impl Plugin for XrayPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Masks>()
            .init_resource::<NodeCells>()
            .add_systems(
                PostUpdate,
                (index_nodes, add_ghosts, build_masks, show_ghosts)
                    .chain()
                    .before(TransformSystems::Propagate),
            );
    }
}

/// A unit's silhouette, a child of the unit.
#[derive(Component, Debug)]
struct Ghost;

/// The silhouette sheet for each unit sheet, reserved when the first unit using it is dressed
/// and filled in once that sheet has loaded.
#[derive(Resource, Debug, Default)]
struct Masks {
    by_source: HashMap<AssetId<Image>, Handle<Image>>,
    pending: Vec<(Handle<Image>, Handle<Image>)>,
}

impl Masks {
    fn for_source(&mut self, source: &Handle<Image>, images: &Assets<Image>) -> Handle<Image> {
        if let Some(mask) = self.by_source.get(&source.id()) {
            return mask.clone();
        }
        let mask = images.reserve_handle();
        self.by_source.insert(source.id(), mask.clone());
        self.pending.push((source.clone(), mask.clone()));
        mask
    }
}

/// The resource node standing on each cell, so finding what might stand in front of a unit
/// looks at a few dozen cells rather than every node on the map. Entries are never removed: a
/// felled tree's or a past run's entity simply fails to resolve.
#[derive(Resource, Debug)]
struct NodeCells(Vec<Option<Entity>>);

impl Default for NodeCells {
    fn default() -> Self {
        Self(vec![
            None;
            usize::try_from(MAP_CELLS * MAP_CELLS).unwrap_or(0)
        ])
    }
}

impl NodeCells {
    fn index(cell: IVec2) -> Option<usize> {
        let inside = cell.cmpge(IVec2::ZERO).all() && cell.cmplt(IVec2::splat(MAP_CELLS)).all();
        inside
            .then(|| usize::try_from(cell.y * MAP_CELLS + cell.x).ok())
            .flatten()
    }

    fn get(&self, cell: IVec2) -> Option<Entity> {
        Self::index(cell).and_then(|i| self.0.get(i).copied().flatten())
    }

    fn set(&mut self, cell: IVec2, node: Entity) {
        if let Some(slot) = Self::index(cell).and_then(|i| self.0.get_mut(i)) {
            *slot = Some(node);
        }
    }
}

fn index_nodes(
    mut cells: ResMut<NodeCells>,
    nodes: Query<(Entity, &GroundPosition), Added<ResourceNode>>,
) {
    for (node, position) in &nodes {
        cells.set(cell_of(position.0), node);
    }
}

/// The cells whose nodes could be drawn over a unit standing at `screen`: those standing in
/// front of it (lower on screen), close enough to reach up over it.
fn cells_in_reach(screen: Vec2) -> impl Iterator<Item = IVec2> {
    let corners = [
        Vec2::new(-REACH_SIDE_PX, 0.0),
        Vec2::new(REACH_SIDE_PX, 0.0),
        Vec2::new(-REACH_SIDE_PX, -REACH_UP_PX),
        Vec2::new(REACH_SIDE_PX, -REACH_UP_PX),
    ]
    .map(|corner| cell_of(to_ground(screen + corner)));
    let min = corners.into_iter().fold(IVec2::MAX, IVec2::min);
    let max = corners.into_iter().fold(IVec2::MIN, IVec2::max);
    (min.y..=max.y).flat_map(move |y| (min.x..=max.x).map(move |x| IVec2::new(x, y)))
}

type NewUnit = (
    Entity,
    &'static Sprite,
    &'static Anchor,
    Has<Unit>,
    Option<&'static Enemy>,
);
type NewlyDressed = (Added<Sprite>, Or<(With<Unit>, With<Enemy>)>);
type SpriteData = (&'static Sprite, &'static Anchor, &'static Transform);
type UnitData = (
    &'static Sprite,
    &'static Anchor,
    &'static Transform,
    &'static Children,
    Has<Fallen>,
);
/// What might hide a unit besides the resource nodes: see [`towers`].
type WallData = (
    &'static Sprite,
    &'static Anchor,
    &'static Transform,
    Option<&'static Enemy>,
);
type Standing = (
    Or<(With<TownCenter>, With<Building>, With<Enemy>)>,
    Without<Ghost>,
);
type GhostData = (
    &'static mut Sprite,
    &'static mut Transform,
    &'static mut Visibility,
);

/// Whether `enemy` is a boss: big enough to hide units behind it, and too big to be hidden itself.
fn towers(enemy: &Enemy) -> bool {
    enemy.kind.is_boss()
}

/// Gives each newly dressed unit and monster its silhouette, hidden until needed. A boss gets none.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn add_ghosts(
    mut commands: Commands,
    mut masks: ResMut<Masks>,
    images: Res<Assets<Image>>,
    units: Query<NewUnit, NewlyDressed>,
) {
    for (unit, sprite, anchor, villager, enemy) in &units {
        if enemy.is_some_and(towers) {
            continue;
        }
        let tint = if villager { EMBER4 } else { ESSENCE3 };
        commands.entity(unit).with_child((
            Ghost,
            Sprite {
                image: masks.for_source(&sprite.image, &images),
                texture_atlas: sprite.texture_atlas.clone(),
                color: tint,
                ..default()
            },
            *anchor,
            Transform::from_xyz(0.0, 0.0, GHOST_Z),
            Visibility::Hidden,
        ));
    }
}

/// Fills in each reserved silhouette sheet once its unit sheet has loaded.
fn build_masks(mut masks: ResMut<Masks>, mut images: ResMut<Assets<Image>>) {
    if masks.pending.is_empty() {
        return;
    }
    let mut waiting = Vec::new();
    for (source, mask) in core::mem::take(&mut masks.pending) {
        let Some(image) = images.get(&source) else {
            waiting.push((source, mask));
            continue;
        };
        let Some(silhouette) = silhouette_of(image) else {
            warn!(
                "can't draw a silhouette of a {:?} image",
                image.texture_descriptor.format
            );
            continue;
        };
        if let Err(error) = images.insert(mask.id(), silhouette) {
            warn!("can't store a silhouette: {error}");
        }
    }
    masks.pending = waiting;
}

/// `image` with every solid pixel on a checkerboard turned white and every other pixel cleared;
/// `None` for an image that isn't 8-bit RGBA with its pixels in the main world.
fn silhouette_of(image: &Image) -> Option<Image> {
    if !is_rgba8(image) {
        return None;
    }
    let width = usize::try_from(image.width()).ok()?;
    let mut silhouette = image.clone();
    let data = silhouette.data.as_mut()?;
    for (i, pixel) in data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (i % width, i / width);
        let keep = pixel.get(3) == Some(&SOLID) && (x + y) % 2 == 0;
        let value = if keep { u8::MAX } else { 0 };
        pixel.fill(value);
    }
    Some(silhouette)
}

pub(crate) fn is_rgba8(image: &Image) -> bool {
    matches!(
        image.texture_descriptor.format,
        TextureFormat::Rgba8Unorm | TextureFormat::Rgba8UnormSrgb
    )
}

/// One sprite as it is drawn: which pixels of which image, placed where.
#[derive(Debug, Clone, Copy)]
struct Drawn<'a> {
    image: &'a Image,
    /// The frame's pixels within `image`.
    frame: URect,
    /// The pixel of `image` the sprite's position falls on.
    origin: Vec2,
    /// Where the sprite is drawn, in screen pixels (+y up).
    at: Vec2,
    z: f32,
}

impl<'a> Drawn<'a> {
    fn of(
        sprite: &Sprite,
        anchor: Anchor,
        translation: Vec3,
        images: &'a Assets<Image>,
        layouts: &Assets<TextureAtlasLayout>,
    ) -> Option<Self> {
        let image = images.get(&sprite.image)?;
        if !is_rgba8(image) {
            return None;
        }
        let frame = match &sprite.texture_atlas {
            Some(atlas) => *layouts.get(&atlas.layout)?.textures.get(atlas.index)?,
            None => URect::from_corners(UVec2::ZERO, image.size()),
        };
        let size = frame.size().as_vec2();
        let origin = frame.min.as_vec2() + Vec2::new(anchor.0.x + 0.5, 0.5 - anchor.0.y) * size;
        Some(Self {
            image,
            frame,
            origin,
            at: translation.truncate(),
            z: translation.z,
        })
    }

    /// Whether the sprite draws a solid pixel at `screen`.
    fn solid_at(&self, screen: Vec2) -> bool {
        let offset = screen - self.at;
        let pixel = (self.origin + Vec2::new(offset.x, -offset.y)).floor();
        if pixel.cmplt(self.frame.min.as_vec2()).any()
            || pixel.cmpge(self.frame.max.as_vec2()).any()
        {
            return false;
        }
        let pixel = pixel.as_uvec2();
        self.alpha(pixel) == Some(SOLID)
    }

    fn alpha(&self, pixel: UVec2) -> Option<u8> {
        let width = usize::try_from(self.image.width()).ok()?;
        let x = usize::try_from(pixel.x).ok()?;
        let y = usize::try_from(pixel.y).ok()?;
        let i = (y.checked_mul(width)?.checked_add(x)?)
            .checked_mul(4)?
            .checked_add(3)?;
        self.image.data.as_ref()?.get(i).copied()
    }

    /// The screen area the frame covers.
    fn screen_rect(&self) -> Rect {
        let top_left = self.at + (self.frame.min.as_vec2() - self.origin) * Vec2::new(1.0, -1.0);
        let bottom_right =
            self.at + (self.frame.max.as_vec2() - self.origin) * Vec2::new(1.0, -1.0);
        Rect::from_corners(top_left, bottom_right)
    }

    /// The screen points of a sample of the sprite's solid pixels, at their centres.
    fn solid_samples(&self) -> impl Iterator<Item = Vec2> + '_ {
        let (min, max) = (self.frame.min, self.frame.max);
        (min.y..max.y).step_by(SAMPLE_STEP_PX).flat_map(move |y| {
            (min.x..max.x).step_by(SAMPLE_STEP_PX).filter_map(move |x| {
                let pixel = UVec2::new(x, y);
                (self.alpha(pixel) == Some(SOLID)).then(|| {
                    let from_origin = pixel.as_vec2() + Vec2::splat(0.5) - self.origin;
                    self.at + Vec2::new(from_origin.x, -from_origin.y)
                })
            })
        })
    }
}

/// The share of `unit`'s solid pixels that a sprite drawn in front of it covers.
fn hidden_share(unit: &Drawn, occluders: &[Drawn]) -> f32 {
    let area = unit.screen_rect();
    let in_front: Vec<&Drawn> = occluders
        .iter()
        .filter(|other| other.z > unit.z && !other.screen_rect().intersect(area).is_empty())
        .collect();
    if in_front.is_empty() {
        return 0.0;
    }
    let (mut solid, mut covered) = (0_u32, 0_u32);
    for point in unit.solid_samples() {
        solid += 1;
        if in_front.iter().any(|other| other.solid_at(point)) {
            covered += 1;
        }
    }
    if solid == 0 {
        return 0.0;
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "a frame holds a few hundred samples, exact in f32"
    )]
    let share = covered as f32 / solid as f32;
    share
}

/// Keeps each silhouette on its unit's frame, and shows it while the unit is mostly hidden.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn show_ghosts(
    images: Res<Assets<Image>>,
    layouts: Res<Assets<TextureAtlasLayout>>,
    cells: Res<NodeCells>,
    units: Query<UnitData, Without<Ghost>>,
    nodes: Query<SpriteData, (With<ResourceNode>, Without<Ghost>)>,
    standing: Query<WallData, Standing>,
    mut ghosts: Query<GhostData, With<Ghost>>,
) {
    let walls: Vec<(Drawn, Rect)> = standing
        .iter()
        .filter(|(.., enemy)| enemy.is_none_or(towers))
        .filter_map(|(sprite, anchor, transform, _)| {
            Drawn::of(sprite, *anchor, transform.translation, &images, &layouts)
        })
        .map(|wall| (wall, wall.screen_rect()))
        .collect();
    for (sprite, anchor, transform, children, fallen) in &units {
        let Some(child) = children.iter().find(|&child| ghosts.contains(child)) else {
            continue;
        };
        let Ok((mut ghost, mut ghost_transform, mut visibility)) = ghosts.get_mut(child) else {
            continue;
        };
        if ghost.texture_atlas.as_ref().map(|atlas| atlas.index)
            != sprite.texture_atlas.as_ref().map(|atlas| atlas.index)
        {
            ghost.texture_atlas.clone_from(&sprite.texture_atlas);
        }
        let z = GHOST_Z - transform.translation.z;
        if (ghost_transform.translation.z - z).abs() > f32::EPSILON {
            ghost_transform.translation.z = z;
        }

        let hidden = !fallen
            && Drawn::of(sprite, *anchor, transform.translation, &images, &layouts).is_some_and(
                |unit| {
                    let area = unit.screen_rect();
                    // A long palisade is hundreds of sprites, few of them near any one unit.
                    let mut occluders: Vec<Drawn> = walls
                        .iter()
                        .filter(|(_, wall)| !wall.intersect(area).is_empty())
                        .map(|&(wall, _)| wall)
                        .collect();
                    occluders.extend(
                        cells_in_reach(unit.at)
                            .filter_map(|cell| cells.get(cell))
                            .filter_map(|node| nodes.get(node).ok())
                            .filter_map(|(sprite, anchor, transform)| {
                                Drawn::of(sprite, *anchor, transform.translation, &images, &layouts)
                            }),
                    );
                    hidden_share(&unit, &occluders) >= HIDDEN_SHARE
                },
            );
        visibility.set_if_neq(if hidden {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

#[cfg(test)]
mod tests {
    use bevy::asset::RenderAssetUsages;
    use bevy::prelude::*;
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

    use bevy::sprite::Anchor;

    use super::{
        Drawn, Ghost, HIDDEN_SHARE, Masks, NodeCells, SOLID, XrayPlugin, cells_in_reach,
        hidden_share, silhouette_of,
    };
    use crate::buildings::{Building, Structure};
    use crate::economy::Unit;
    use crate::iso::{to_ground, to_screen};
    use crate::monsters::{Enemy, MonsterKind};
    use crate::nav::cell_of;
    use crate::run::TownCenter;

    /// A `width`×`height` image, solid where `solid(x, y)`, clear elsewhere.
    fn image(width: u32, height: u32, solid: impl Fn(u32, u32) -> bool) -> Image {
        let mut image = Image::new_fill(
            Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            &[0, 0, 0, 0],
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        );
        if let Some(data) = image.data.as_mut() {
            for (i, pixel) in data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let i = u32::try_from(i).unwrap_or(0);
                if solid(i % width, i / width) {
                    pixel.copy_from_slice(&[10, 20, 30, SOLID]);
                }
            }
        }
        image
    }

    /// The whole of `image`, its bottom-centre pixel corner on `at`.
    fn standing(image: &Image, at: Vec2, z: f32) -> Drawn<'_> {
        Drawn {
            image,
            frame: URect::from_corners(UVec2::ZERO, image.size()),
            origin: image.size().as_vec2() * Vec2::new(0.5, 1.0),
            at,
            z,
        }
    }

    #[test]
    fn a_silhouette_keeps_every_other_solid_pixel_and_drops_the_shadow() {
        let mut source = image(2, 2, |x, _| x == 0);
        if let Some(pixel) = source.data.as_mut().and_then(|data| data.get_mut(4..8)) {
            // The pixel at (1, 0): a half-transparent shadow.
            pixel.copy_from_slice(&[0, 0, 0, 150]);
        }
        let silhouette = silhouette_of(&source).and_then(|image| image.data);

        assert_eq!(
            silhouette.as_deref(),
            Some(
                [
                    [255, 255, 255, 255], // (0, 0): solid, on the checkerboard
                    [0, 0, 0, 0],         // (1, 0): shadow
                    [0, 0, 0, 0],         // (0, 1): solid, off the checkerboard
                    [0, 0, 0, 0],         // (1, 1): clear
                ]
                .as_flattened()
            )
        );
    }

    #[test]
    fn a_unit_behind_a_wall_is_hidden_and_one_in_front_is_not() {
        let unit = image(10, 20, |_, _| true);
        let wall = image(40, 40, |_, _| true);
        let behind = standing(&unit, Vec2::new(0.0, 10.0), -0.01);
        let in_front = standing(&unit, Vec2::new(0.0, -10.0), 0.01);
        let wall = standing(&wall, Vec2::ZERO, 0.0);

        assert!((hidden_share(&behind, &[wall]) - 1.0).abs() < f32::EPSILON);
        assert!(hidden_share(&in_front, &[wall]).abs() < f32::EPSILON);
    }

    #[test]
    fn a_thin_trunk_hides_too_little_and_a_crown_enough() {
        let unit = image(12, 24, |_, _| true);
        // A 2 px trunk up to 24 px, then a 30 px wide crown up to 50 px.
        let tree = image(30, 50, |x, y| y < 26 || (14..16).contains(&x));
        let tree = standing(&tree, Vec2::ZERO, 0.0);
        // Just behind the trunk: its body is below the crown.
        let by_the_trunk = standing(&unit, Vec2::new(0.0, 1.0), -0.001);
        // Further back, where the crown covers its body.
        let under_the_crown = standing(&unit, Vec2::new(0.0, 26.0), -0.026);

        assert!(hidden_share(&by_the_trunk, &[tree]) < HIDDEN_SHARE);
        assert!(hidden_share(&under_the_crown, &[tree]) >= HIDDEN_SHARE);
    }

    #[test]
    fn the_cells_in_reach_hold_every_node_that_could_stand_in_front() {
        let unit = Vec2::new(3.0, -5.0);
        let screen = to_screen(unit);
        let reach: Vec<IVec2> = cells_in_reach(screen).collect();
        for (dx, dy) in [(0.0, 0.0), (-90.0, -5.0), (90.0, -140.0), (0.0, -140.0)] {
            let node = cell_of(to_ground(screen + Vec2::new(dx, dy)));
            assert!(reach.contains(&node), "{node} is out of reach");
        }
    }

    #[test]
    fn node_cells_ignore_cells_off_the_map() {
        let mut cells = NodeCells::default();
        let node = Entity::from_raw_u32(7).unwrap_or(Entity::PLACEHOLDER);
        cells.set(IVec2::new(-1, 0), node);
        cells.set(IVec2::new(3, 4), node);

        assert_eq!(cells.get(IVec2::new(-1, 0)), None);
        assert_eq!(cells.get(IVec2::new(3, 4)), Some(node));
    }

    /// Whether `unit`'s silhouette is showing.
    fn ghost_shows(app: &mut App, unit: Entity) -> bool {
        let world = app.world_mut();
        let mut ghosts = world.query_filtered::<(&ChildOf, &Visibility), With<Ghost>>();
        ghosts
            .iter(world)
            .any(|(parent, visibility)| parent.parent() == unit && visibility != Visibility::Hidden)
    }

    #[test]
    fn a_unit_behind_a_building_or_a_boss_shows_through_it_and_one_in_front_does_not() {
        for wall_is in ["the Town center", "a barracks", "a boss"] {
            let mut app = App::new();
            app.add_plugins(MinimalPlugins)
                .init_resource::<Assets<Image>>()
                .init_resource::<Assets<TextureAtlasLayout>>()
                .add_plugins(XrayPlugin);
            let (wall, body) = {
                let mut images = app.world_mut().resource_mut::<Assets<Image>>();
                let wall = images.add(image(40, 40, |_, _| true));
                let body = images.add(image(10, 20, |_, _| true));
                (wall, body)
            };
            let mut standing = app.world_mut().spawn((
                Sprite::from_image(wall),
                Anchor::BOTTOM_CENTER,
                Transform::default(),
            ));
            match wall_is {
                "a barracks" => standing.insert(Building::site(Structure::Barracks)),
                "a boss" => standing.insert(Enemy::new(MonsterKind::Scavenger)),
                _ => standing.insert(TownCenter),
            };
            let mut villager = |at: Vec3| {
                app.world_mut()
                    .spawn((
                        Unit::default(),
                        Sprite::from_image(body.clone()),
                        Anchor::BOTTOM_CENTER,
                        Transform::from_translation(at),
                    ))
                    .id()
            };
            let behind = villager(Vec3::new(0.0, 10.0, -0.01));
            let in_front = villager(Vec3::new(0.0, -10.0, 0.01));
            app.update();

            assert!(ghost_shows(&mut app, behind), "{wall_is}");
            assert!(!ghost_shows(&mut app, in_front), "{wall_is}");
            let masks = app.world().resource::<Masks>();
            let mask = masks.by_source.get(&body.id());
            let images = app.world().resource::<Assets<Image>>();
            assert!(
                mask.is_some_and(|mask| images.contains(mask)),
                "the villager sheet's silhouette was built"
            );
        }
    }

    #[test]
    fn a_boss_gets_no_silhouette_of_its_own() {
        for kind in MonsterKind::ALL {
            let mut app = App::new();
            app.add_plugins(MinimalPlugins)
                .init_resource::<Assets<Image>>()
                .init_resource::<Assets<TextureAtlasLayout>>()
                .add_plugins(XrayPlugin);
            app.world_mut().spawn((
                Enemy::new(kind),
                Sprite::default(),
                Anchor::BOTTOM_CENTER,
                Transform::default(),
            ));
            app.update();
            let mut ghosts = app.world_mut().query::<&Ghost>();
            let has_one = ghosts.iter(app.world()).next().is_some();
            assert_eq!(has_one, !kind.is_boss(), "{kind:?}");
        }
    }
}
