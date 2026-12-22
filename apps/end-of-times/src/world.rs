//! Dresses the game in its baked art: the tiled ground, the Town center with its firelit ground
//! layer and burning fires, the grunts' and villagers' animated sprite sheets, and the still
//! trees, ore heaps and farms, in the run and in the main menu's scene alike (`menu.rs` spawns the same markers the run does). Every image here is
//! rendered by `tools/art-rig/bake.py` (see `docs/asset-pipeline.md`), which writes a RON manifest
//! next to it; the manifests are compiled in, so a sheet's layout can never drift from the code
//! that plays it without a test failing.
//!
//! Kept out of `run::RunPlugin` and never added under `MinimalPlugins` — same reasoning as
//! `lib.rs`'s own split between `configure` and `run`: this needs the real asset/render
//! pipeline (a working `AssetServer`), which only `DefaultPlugins` sets up, so `run.rs`'s tests
//! never have to pay for it.
//!
//! Placement contract with the bake: each manifest's `origin` is the pixel corner, from the
//! image's top-left, that the entity's position falls on; [`anchor`] turns it into the sprite's
//! [`Anchor`], so a sprite drawn at its entity's screen position lines up with the ground exactly
//! as it did in the bake's preview.

use core::time::Duration;

use bevy::prelude::*;
use bevy::sprite::Anchor;
use serde::Deserialize;

use crate::economy::{Activity, Facing, Farm, ResourceKind, ResourceNode, Route, Villager};
use crate::iso::{GroundPosition, to_screen};
use crate::map::SplitMix64;
use crate::menu::{Lurker, TorchIcon};
use crate::nav::cell_of;
use crate::run::{Enemy, Fallen, Striking, TownCenter};

const GROUND_IMAGE: &str = "images/world/ground.png";
/// `ground.png`'s size: one tile, 32 m along each of the ground's diagonal axes.
const GROUND_TILE_PX: Vec2 = Vec2::new(1024.0, 512.0);
const GROUND_Z: f32 = -10.0;

const BUILDING_IMAGE: &str = "images/world/town_center.png";
const BUILDING_GROUND_IMAGE: &str = "images/world/town_center_ground.png";
const BUILDING_MANIFEST: &str = include_str!("../assets/images/world/town_center.ron");
/// The building's ground layer (its moon shadow and its fires' light pools) sits on the
/// ground, under every grunt, rather than at the building's own depth.
const BUILDING_GROUND_Z: f32 = GROUND_Z + 1.0;
/// Flames draw just in front of the building they burn on.
const FLAME_Z: f32 = 0.001;

const FLAME_IMAGE: &str = "images/world/torch_flame.png";
const FLAME_MANIFEST: &str = include_str!("../assets/images/world/torch_flame.atlas.ron");

const GRUNT_IMAGE: &str = "images/units/grunt.png";
const GRUNT_MANIFEST: &str = include_str!("../assets/images/units/grunt.atlas.ron");
/// The grunt sheet's rows, one per facing, in [`direction_sector`] order.
const DIRECTIONS: usize = 8;
/// How long a fallen grunt takes to fade out at the end of its `run::FALLEN_LIFETIME`.
const FALLEN_FADE: Duration = Duration::from_millis(1500);

const VILLAGER_IMAGE: &str = "images/units/villager.png";
const VILLAGER_MANIFEST: &str = include_str!("../assets/images/units/villager.atlas.ron");

const TREES_IMAGE: &str = "images/world/trees.png";
const TREES_MANIFEST: &str = include_str!("../assets/images/world/trees.atlas.ron");
/// The tree sheet's variants, each listed once per tenth of the forest it makes up: mostly
/// living oaks and pines, the odd dead snag.
const TREE_MIX: [&str; 10] = [
    "oak_a", "oak_a", "oak_a", "oak_b", "oak_b", "oak_b", "pine", "pine", "pine", "snag",
];

const ORES_IMAGE: &str = "images/world/ores.png";
const ORES_MANIFEST: &str = include_str!("../assets/images/world/ores.atlas.ron");

const FARM_IMAGE: &str = "images/world/farm.png";
const FARM_MANIFEST: &str = include_str!("../assets/images/world/farm.atlas.ron");

/// Draws the ground and dresses entities in their art, whichever screen spawned them. See the
/// module doc comment for why this is separate from [`crate::run::RunPlugin`].
#[derive(Debug, Default)]
pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, (load_art, spawn_ground).chain())
            .add_systems(
                PostUpdate,
                keep_ground_under_view.before(TransformSystems::Propagate),
            )
            .add_systems(
                Update,
                (
                    dress_building,
                    dress_grunts,
                    dress_lurkers,
                    dress_torch_icons,
                    dress_villagers,
                    dress_resource_nodes,
                    dress_farms,
                    pick_grunt_clips,
                    face_grunts,
                    pick_villager_clips,
                    show_farm_progress,
                    advance_clips,
                    fade_fallen,
                )
                    .chain(),
            );
    }
}

/// A sprite sheet's manifest (`*.atlas.ron`): one row per facing, one column per frame, the
/// clips side by side along each row.
#[derive(Debug, Clone, PartialEq, Deserialize)]
struct SheetManifest {
    frame_width: u32,
    frame_height: u32,
    origin: (u32, u32),
    directions: u32,
    clips: Vec<ClipManifest>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
struct ClipManifest {
    name: String,
    start: u32,
    frames: u32,
    fps: f32,
    looping: bool,
}

/// The Town center's manifest (`town_center.ron`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
struct BuildingManifest {
    sprite: ImageManifest,
    ground: ImageManifest,
    /// Where each flame burns (torches, then the campfire's), in pixels from the
    /// building's centre, x right and y down.
    flames: Vec<(i32, i32)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
struct ImageManifest {
    width: u32,
    height: u32,
    origin: (u32, u32),
}

#[derive(Debug, thiserror::Error)]
enum ArtError {
    #[error("{sheet} has no {clip:?} clip: re-run its bake")]
    MissingClip {
        sheet: &'static str,
        clip: &'static str,
    },
    #[error("{sheet}'s {clip:?} clip has no frames or no frame rate")]
    EmptyClip {
        sheet: &'static str,
        clip: &'static str,
    },
}

impl SheetManifest {
    /// Frames per row: every clip laid end to end.
    fn columns(&self) -> u32 {
        self.clips
            .iter()
            .map(|clip| clip.start + clip.frames)
            .max()
            .unwrap_or(0)
    }

    fn clip(&self, sheet: &'static str, name: &'static str) -> Result<Clip, ArtError> {
        let manifest = self
            .clips
            .iter()
            .find(|clip| clip.name == name)
            .ok_or(ArtError::MissingClip { sheet, clip: name })?;
        if manifest.frames == 0 || !manifest.fps.is_finite() || manifest.fps <= 0.0 {
            return Err(ArtError::EmptyClip { sheet, clip: name });
        }
        Ok(Clip {
            start: manifest.start as usize,
            frames: manifest.frames as usize,
            fps: manifest.fps,
            looping: manifest.looping,
        })
    }

    /// The frame a still, one-direction sheet shows for `name`: its clip's first.
    fn still(&self, sheet: &'static str, name: &'static str) -> Result<usize, ArtError> {
        Ok(self.clip(sheet, name)?.start)
    }
}

/// One clip of a sheet, ready to play.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Clip {
    start: usize,
    frames: usize,
    fps: f32,
    looping: bool,
}

impl Clip {
    /// In `f64`, so a frame at 10 fps lasts exactly 100 ms and a looping clip comes round on
    /// whole milliseconds.
    fn frame_time(self) -> Duration {
        Duration::from_secs_f64(1.0 / f64::from(self.fps))
    }

    /// How long the clip plays before it loops or holds. In `f64` so whole-millisecond lengths,
    /// like the attack's 6 frames at 12 fps, come out exact: tests check
    /// `run::ENEMY_STRIKE_TIME` against it.
    #[cfg(test)]
    #[expect(
        clippy::cast_precision_loss,
        reason = "a clip has a handful of frames, exact in f64"
    )]
    fn duration(self) -> Duration {
        Duration::from_secs_f64(self.frames as f64 / f64::from(self.fps))
    }
}

/// The [`Anchor`] that puts the pixel corner `origin` (from the image's top-left) on the entity's
/// position.
#[expect(
    clippy::cast_precision_loss,
    reason = "image sizes and origins are a few hundred pixels at most, exact in f32"
)]
fn anchor(width: u32, height: u32, origin: (u32, u32)) -> Anchor {
    Anchor(Vec2::new(
        origin.0 as f32 / width as f32 - 0.5,
        0.5 - origin.1 as f32 / height as f32,
    ))
}

/// A loaded sprite sheet.
#[derive(Debug)]
struct Sheet {
    image: Handle<Image>,
    layout: Handle<TextureAtlasLayout>,
    anchor: Anchor,
    columns: usize,
}

impl Sheet {
    fn load(
        manifest: &SheetManifest,
        image: &'static str,
        asset_server: &AssetServer,
        layouts: &mut Assets<TextureAtlasLayout>,
    ) -> Self {
        let columns = manifest.columns();
        let layout = TextureAtlasLayout::from_grid(
            UVec2::new(manifest.frame_width, manifest.frame_height),
            columns,
            manifest.directions,
            None,
            None,
        );
        Self {
            image: asset_server.load(image),
            layout: layouts.add(layout),
            anchor: anchor(manifest.frame_width, manifest.frame_height, manifest.origin),
            columns: usize::try_from(columns).unwrap_or(0),
        }
    }

    /// A sprite showing frame `index` of this sheet.
    fn sprite(&self, index: usize) -> Sprite {
        Sprite::from_atlas_image(
            self.image.clone(),
            TextureAtlas {
                layout: self.layout.clone(),
                index,
            },
        )
    }
}

/// Every handle and clip the game's art needs, loaded once at startup so dressing an entity never
/// waits on a manifest.
#[derive(Resource, Debug)]
struct Art {
    ground: Handle<Image>,
    building: Handle<Image>,
    building_anchor: Anchor,
    building_ground: Handle<Image>,
    building_ground_anchor: Anchor,
    /// Where each flame burns, relative to the building's centre, +y up.
    flames: Vec<Vec2>,
    flame: Sheet,
    burn: Clip,
    grunt: Sheet,
    idle: Clip,
    walk: Clip,
    attack: Clip,
    death: Clip,
    villager: Sheet,
    villager_clips: VillagerClips,
    trees: Sheet,
    /// The tree sheet's frame for each of [`TREE_MIX`].
    tree_mix: [usize; TREE_MIX.len()],
    ores: Sheet,
    ore_frames: OreFrames,
    farm: Sheet,
    farm_site: usize,
    farm_field: usize,
}

#[derive(Debug, Clone, Copy)]
struct VillagerClips {
    idle: Clip,
    walk: Clip,
    work: Clip,
    carry: Clip,
}

impl VillagerClips {
    fn load(manifest: &SheetManifest) -> Result<Self, ArtError> {
        Ok(Self {
            idle: manifest.clip("villager", "idle")?,
            walk: manifest.clip("villager", "walk")?,
            work: manifest.clip("villager", "work")?,
            carry: manifest.clip("villager", "carry")?,
        })
    }

    const fn for_activity(self, activity: Activity) -> Clip {
        match activity {
            Activity::Idle => self.idle,
            Activity::Walk => self.walk,
            Activity::Work => self.work,
            Activity::Carry => self.carry,
        }
    }
}

/// The ore sheet's frame for each kind an ore node holds.
#[derive(Debug, Clone, Copy)]
struct OreFrames {
    stone: usize,
    coal: usize,
    copper: usize,
    iron: usize,
    gold: usize,
}

impl OreFrames {
    fn load(manifest: &SheetManifest) -> Result<Self, ArtError> {
        Ok(Self {
            stone: manifest.still("ores", "stone")?,
            coal: manifest.still("ores", "coal")?,
            copper: manifest.still("ores", "copper")?,
            iron: manifest.still("ores", "iron")?,
            gold: manifest.still("ores", "gold")?,
        })
    }

    /// `None` for what no ore node holds: food grows on farms, wood on trees.
    const fn frame(self, kind: ResourceKind) -> Option<usize> {
        match kind {
            ResourceKind::Stone => Some(self.stone),
            ResourceKind::Coal => Some(self.coal),
            ResourceKind::Copper => Some(self.copper),
            ResourceKind::Iron => Some(self.iron),
            ResourceKind::Gold => Some(self.gold),
            ResourceKind::Food | ResourceKind::Wood => None,
        }
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn load_art(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut layouts: ResMut<Assets<TextureAtlasLayout>>,
) -> Result {
    let building: BuildingManifest = ron::from_str(BUILDING_MANIFEST)?;
    let flame: SheetManifest = ron::from_str(FLAME_MANIFEST)?;
    let grunt: SheetManifest = ron::from_str(GRUNT_MANIFEST)?;
    let villager: SheetManifest = ron::from_str(VILLAGER_MANIFEST)?;
    let trees: SheetManifest = ron::from_str(TREES_MANIFEST)?;
    let ores: SheetManifest = ron::from_str(ORES_MANIFEST)?;
    let farm: SheetManifest = ron::from_str(FARM_MANIFEST)?;
    let mut tree_mix = [0; TREE_MIX.len()];
    for (frame, name) in tree_mix.iter_mut().zip(TREE_MIX) {
        *frame = trees.still("trees", name)?;
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "flame offsets are a few dozen pixels, exact in f32"
    )]
    let flames = building
        .flames
        .iter()
        .map(|&(x, y)| Vec2::new(x as f32, -y as f32))
        .collect();
    commands.insert_resource(Art {
        ground: asset_server.load(GROUND_IMAGE),
        building: asset_server.load(BUILDING_IMAGE),
        building_anchor: anchor(
            building.sprite.width,
            building.sprite.height,
            building.sprite.origin,
        ),
        building_ground: asset_server.load(BUILDING_GROUND_IMAGE),
        building_ground_anchor: anchor(
            building.ground.width,
            building.ground.height,
            building.ground.origin,
        ),
        flames,
        burn: flame.clip("torch_flame", "burn")?,
        flame: Sheet::load(&flame, FLAME_IMAGE, &asset_server, &mut layouts),
        idle: grunt.clip("grunt", "idle")?,
        walk: grunt.clip("grunt", "walk")?,
        attack: grunt.clip("grunt", "attack")?,
        death: grunt.clip("grunt", "death")?,
        grunt: Sheet::load(&grunt, GRUNT_IMAGE, &asset_server, &mut layouts),
        villager_clips: VillagerClips::load(&villager)?,
        villager: Sheet::load(&villager, VILLAGER_IMAGE, &asset_server, &mut layouts),
        tree_mix,
        trees: Sheet::load(&trees, TREES_IMAGE, &asset_server, &mut layouts),
        ore_frames: OreFrames::load(&ores)?,
        ores: Sheet::load(&ores, ORES_IMAGE, &asset_server, &mut layouts),
        farm_site: farm.still("farm", "site")?,
        farm_field: farm.still("farm", "field")?,
        farm: Sheet::load(&farm, FARM_IMAGE, &asset_server, &mut layouts),
    });
    Ok(())
}

/// Marks the ground sprite, which [`keep_ground_under_view`] keeps under the camera.
#[derive(Component, Debug)]
struct Ground;

/// Where the ground goes and how big it is, for a view centred on `view_centre` reaching
/// `view_half` each way: whole tiles round the tile corner nearest the view's centre, with a
/// tile to spare past each edge. The corner keeps the tiles on the same lattice wherever the
/// view goes, the one whose corner sits under the building's centre, where the bake lines the
/// building's own ground layer up with the tile.
fn ground_layout(view_centre: Vec2, view_half: Vec2) -> (Vec2, Vec2) {
    let centre = (view_centre / GROUND_TILE_PX).round() * GROUND_TILE_PX;
    // The corner is at most half a tile from the view's centre; the spare tile covers that.
    let half_tiles = (view_half / GROUND_TILE_PX).ceil() + 1.0;
    (centre, 2.0 * half_tiles * GROUND_TILE_PX)
}

/// One `Sprite` repeating the ground tile ([`SpriteImageMode::Tiled`]) rather than one entity
/// per tile. Spawned once and kept: the menu's scene and every run stand on it.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn spawn_ground(mut commands: Commands, art: Res<Art>) {
    commands.spawn((
        Ground,
        Sprite {
            image: art.ground.clone(),
            image_mode: SpriteImageMode::Tiled {
                tile_x: true,
                tile_y: true,
                stretch_value: 1.0,
            },
            custom_size: Some(GROUND_TILE_PX * 2.0),
            ..default()
        },
        Transform::from_xyz(0.0, 0.0, GROUND_Z),
    ));
}

/// Lays the ground out under what the camera sees ([`ground_layout`]) rather than over the
/// whole map: Bevy cuts a tiled sprite into one quad per tile and draws them all, so a
/// screenful is a few dozen quads where the map would be hundreds. Writes only on a change, so
/// the tiles are cut again only when the view crosses a tile or the window resizes.
///
/// Runs before transforms propagate, so the ground moves the same frame the camera does. The
/// view's size can be a frame old after a resize; the spare tile hides that.
#[expect(
    clippy::type_complexity,
    reason = "Bevy query filters are idiomatically inline tuples"
)]
fn keep_ground_under_view(
    cameras: Query<(&Transform, &Projection), With<Camera2d>>,
    mut grounds: Query<(&mut Transform, &mut Sprite), (With<Ground>, Without<Camera2d>)>,
) {
    let Ok((camera, Projection::Orthographic(projection))) = cameras.single() else {
        return;
    };
    let (centre, size) = ground_layout(camera.translation.truncate(), projection.area.half_size());
    for (mut transform, mut sprite) in &mut grounds {
        if transform.translation.truncate() != centre {
            transform.translation = centre.extend(GROUND_Z);
        }
        if sprite.custom_size != Some(size) {
            sprite.custom_size = Some(size);
        }
    }
}

/// Plays one [`Clip`] of a sprite sheet, in the row for the way its entity faces.
#[derive(Component, Debug)]
struct ClipPlayer {
    columns: usize,
    row: usize,
    clip: Clip,
    frame: usize,
    timer: Timer,
}

impl ClipPlayer {
    fn new(clip: Clip, columns: usize, row: usize) -> Self {
        Self {
            columns,
            row,
            clip,
            frame: 0,
            timer: Timer::new(clip.frame_time(), TimerMode::Repeating),
        }
    }

    /// Switches to `clip` from its first frame, unless it is already playing.
    fn play(&mut self, clip: Clip) {
        if self.clip == clip {
            return;
        }
        *self = Self::new(clip, self.columns, self.row);
    }

    /// Moves on by `delta`: a looping clip wraps round, any other holds its last frame.
    fn advance(&mut self, delta: Duration) {
        self.timer.tick(delta);
        for _ in 0..self.timer.times_finished_this_tick() {
            if self.frame + 1 < self.clip.frames {
                self.frame += 1;
            } else if self.clip.looping {
                self.frame = 0;
            }
        }
    }

    fn atlas_index(&self) -> usize {
        self.row * self.columns + self.clip.start + self.frame
    }
}

/// Marks a sprite drawn from the grunt sheet, so its clip follows what the grunt is doing.
#[derive(Component, Debug)]
struct GruntArt;

/// The building's sprite, plus its ground layer and its burning flames as children. The
/// flames start on different frames so they don't flicker in step.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn dress_building(
    mut commands: Commands,
    art: Res<Art>,
    buildings: Query<Entity, Added<TownCenter>>,
) {
    for building in &buildings {
        commands
            .entity(building)
            .insert((
                Sprite::from_image(art.building.clone()),
                art.building_anchor,
            ))
            .with_children(|parent| {
                parent.spawn((
                    Sprite::from_image(art.building_ground.clone()),
                    art.building_ground_anchor,
                    Transform::from_xyz(0.0, 0.0, BUILDING_GROUND_Z),
                ));
                for (i, place) in art.flames.iter().enumerate() {
                    let mut flame = ClipPlayer::new(art.burn, art.flame.columns, 0);
                    // Half a cycle apart, shifted a frame every other flame, so neither the two
                    // torches nor the campfire's flames flicker in step.
                    flame.frame = (i * (art.burn.frames / 2) + i / 2) % art.burn.frames;
                    parent.spawn((
                        art.flame.sprite(flame.atlas_index()),
                        art.flame.anchor,
                        Transform::from_translation(place.extend(FLAME_Z)),
                        flame,
                    ));
                }
            });
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn dress_grunts(
    mut commands: Commands,
    art: Res<Art>,
    grunts: Query<(Entity, &GroundPosition), Added<Enemy>>,
) {
    for (grunt, position) in &grunts {
        let player = ClipPlayer::new(art.walk, art.grunt.columns, facing_row(position.0));
        commands.entity(grunt).insert((
            art.grunt.sprite(player.atlas_index()),
            art.grunt.anchor,
            player,
            GruntArt,
        ));
    }
}

/// Each of the menu's grunts idles where it stands, facing the building. They start on different
/// frames of the clip so they don't sway in step.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn dress_lurkers(
    mut commands: Commands,
    art: Res<Art>,
    lurkers: Query<(Entity, &GroundPosition), Added<Lurker>>,
) {
    for (i, (lurker, position)) in lurkers.iter().enumerate() {
        let mut player = ClipPlayer::new(art.idle, art.grunt.columns, facing_row(position.0));
        player.frame = i % art.idle.frames;
        commands.entity(lurker).insert((
            art.grunt.sprite(player.atlas_index()),
            art.grunt.anchor,
            player,
        ));
    }
}

/// A torch flame drawn in the UI, burning like the ones on the building. The UI node sizes it.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn dress_torch_icons(
    mut commands: Commands,
    art: Res<Art>,
    icons: Query<Entity, Added<TorchIcon>>,
) {
    for icon in &icons {
        let flame = ClipPlayer::new(art.burn, art.flame.columns, 0);
        commands.entity(icon).insert((
            ImageNode::from_atlas_image(
                art.flame.image.clone(),
                TextureAtlas {
                    layout: art.flame.layout.clone(),
                    index: flame.atlas_index(),
                },
            ),
            flame,
        ));
    }
}

/// Each villager starts idling, facing the way it was spawned facing. They start on different
/// frames so a crowd doesn't sway in step.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn dress_villagers(
    mut commands: Commands,
    art: Res<Art>,
    villagers: Query<(Entity, &Facing), Added<Villager>>,
) {
    let idle = art.villager_clips.idle;
    for (i, (villager, facing)) in villagers.iter().enumerate() {
        let mut player = ClipPlayer::new(idle, art.villager.columns, facing_row_of(facing.0));
        player.frame = i % idle.frames;
        commands.entity(villager).insert((
            art.villager.sprite(player.atlas_index()),
            art.villager.anchor,
            player,
        ));
    }
}

/// A tree, picked from [`TREE_MIX`] by where it stands so a forest looks the same every time it
/// is drawn, or the ore heap for what the node holds.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn dress_resource_nodes(
    mut commands: Commands,
    art: Res<Art>,
    nodes: Query<(Entity, &ResourceNode, &GroundPosition), Added<ResourceNode>>,
) {
    for (node, resource, position) in &nodes {
        let (sheet, frame) = if resource.kind == ResourceKind::Wood {
            let frame = art.tree_mix.get(tree_pick(position.0)).copied();
            (&art.trees, frame)
        } else {
            (&art.ores, art.ore_frames.frame(resource.kind))
        };
        let Some(frame) = frame else {
            warn!("no art for a {} node", resource.kind.name());
            continue;
        };
        commands
            .entity(node)
            .insert((sheet.sprite(frame), sheet.anchor));
    }
}

/// Which of [`TREE_MIX`] grows at `ground`: the same for the same cell, scattered across a forest.
fn tree_pick(ground: Vec2) -> usize {
    let cell = cell_of(ground);
    let key = u64::from(cell.x.cast_unsigned()) << 32 | u64::from(cell.y.cast_unsigned());
    let roll = SplitMix64::new(key).next_u64() % TREE_MIX.len() as u64;
    usize::try_from(roll).unwrap_or(0)
}

/// A farm shows its staked-out site until it is built, then its field.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn dress_farms(mut commands: Commands, art: Res<Art>, farms: Query<(Entity, &Farm), Added<Farm>>) {
    for (entity, farm) in &farms {
        commands
            .entity(entity)
            .insert((art.farm.sprite(farm_frame(&art, *farm)), art.farm.anchor));
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn show_farm_progress(art: Res<Art>, mut farms: Query<(&Farm, &mut Sprite), Changed<Farm>>) {
    for (farm, sprite) in &mut farms {
        show_frame(
            sprite.map_unchanged(|sprite| &mut sprite.texture_atlas),
            farm_frame(&art, *farm),
        );
    }
}

fn farm_frame(art: &Art, farm: Farm) -> usize {
    if farm.is_built() {
        art.farm_field
    } else {
        art.farm_site
    }
}

/// Idles, walks, swings its pick or lugs its sack, facing the way it last moved or worked.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn pick_villager_clips(
    art: Res<Art>,
    mut villagers: Query<(&Villager, &Route, &Facing, &mut ClipPlayer)>,
) {
    for (villager, route, facing, mut player) in &mut villagers {
        player.play(art.villager_clips.for_activity(villager.activity(route)));
        player.row = facing_row_of(facing.0);
    }
}

/// The sheet row for a unit facing the ground direction `facing`.
fn facing_row_of(facing: Vec2) -> usize {
    direction_sector(to_screen(facing))
}

/// Walks while it walks, swings while it swings, idles at the wall between two blows, and dies
/// once it has fallen.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
#[expect(
    clippy::type_complexity,
    reason = "a Bevy query tuple reads clearly as-is; a type alias would just hide the With \
               filter at the call site"
)]
fn pick_grunt_clips(
    art: Res<Art>,
    mut grunts: Query<(&mut ClipPlayer, Option<&Striking>, Has<Fallen>), With<GruntArt>>,
) {
    for (mut player, striking, fallen) in &mut grunts {
        // A grunt at the wall swings, then stands idle until its next swing: switching back to
        // the attack clip starts it from its first frame.
        let clip = match striking {
            _ if fallen => art.death,
            Some(striking) if striking.is_swinging() => art.attack,
            Some(_) => art.idle,
            None => art.walk,
        };
        player.play(clip);
    }
}

/// Turns each grunt still on its feet toward the building. A fallen one keeps the way it fell.
fn face_grunts(mut grunts: Query<(&GroundPosition, &mut ClipPlayer), With<Enemy>>) {
    for (position, mut player) in &mut grunts {
        if position.0.length() > f32::EPSILON {
            player.row = facing_row(position.0);
        }
    }
}

/// The sheet row facing a grunt standing at `ground` toward the building's centre.
fn facing_row(ground: Vec2) -> usize {
    facing_row_of(-ground)
}

/// Buckets a screen direction into one of 8 compass sectors, 45 degrees wide and centred on the
/// compass point, in the order the bake lays out a sheet's rows (`scene.DIRECTIONS` in
/// `tools/art-rig/eot/scene.py`): E, NE, N, NW, W, SW, S, SE, angle 0 = +X/east, 90 = +Y/north.
#[expect(
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation,
    reason = "normalized is in [0, 360), so the division result is in [0, 8) before the modulo"
)]
fn direction_sector(direction: Vec2) -> usize {
    let degrees = direction.y.atan2(direction.x).to_degrees();
    let normalized = (degrees + 360.0) % 360.0;
    (((normalized + 22.5) / 45.0) as usize) % DIRECTIONS
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn advance_clips(
    time: Res<Time>,
    mut players: Query<(&mut ClipPlayer, Option<&mut Sprite>, Option<&mut ImageNode>)>,
) {
    for (mut player, sprite, image) in &mut players {
        player.advance(time.delta());
        let atlas = sprite
            .map(|sprite| sprite.map_unchanged(|sprite| &mut sprite.texture_atlas))
            .or_else(|| image.map(|image| image.map_unchanged(|image| &mut image.texture_atlas)));
        if let Some(atlas) = atlas {
            show_frame(atlas, player.atlas_index());
        }
    }
}

/// Points a sprite's or UI image's atlas at frame `index`. Reads first, so one whose frame hasn't
/// changed isn't flagged as changed.
fn show_frame(mut atlas: Mut<Option<TextureAtlas>>, index: usize) {
    let stale = matches!(&*atlas, Some(atlas) if atlas.index != index);
    if stale && let Some(atlas) = atlas.as_mut() {
        atlas.index = index;
    }
}

fn fade_fallen(mut fallen: Query<(&Fallen, &mut Sprite)>) {
    for (fallen, mut sprite) in &mut fallen {
        let alpha = (fallen.remaining().as_secs_f32() / FALLEN_FADE.as_secs_f32()).min(1.0);
        sprite.color.set_alpha(alpha);
    }
}

#[cfg(test)]
mod tests {
    use core::time::Duration;

    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::*;

    use super::{
        BUILDING_MANIFEST, BuildingManifest, ClipPlayer, DIRECTIONS, FALLEN_FADE, FARM_MANIFEST,
        FLAME_MANIFEST, GROUND_TILE_PX, GROUND_Z, GRUNT_MANIFEST, Ground, ORES_MANIFEST, OreFrames,
        SheetManifest, TREE_MIX, TREES_MANIFEST, VILLAGER_MANIFEST, VillagerClips, anchor,
        direction_sector, ground_layout, keep_ground_under_view, tree_pick,
    };
    use crate::economy::{ResourceKind, VILLAGER_SWING_SECS, VILLAGER_WALK_SPEED_M};
    use crate::menu::TORCH_ICON_SIZE;
    use crate::nav::cell_centre;
    use crate::run::{ENEMY_STRIKE_TIME, FALLEN_LIFETIME};

    fn sheet(manifest: &str) -> SheetManifest {
        ron::from_str(manifest).expect("the baked sheet manifest parses")
    }

    /// Width and height from a PNG's header, which always opens with its `IHDR` chunk.
    fn png_size(png: &[u8]) -> UVec2 {
        let field = |at: usize| {
            let bytes: [u8; 4] = png
                .get(at..at + 4)
                .and_then(|b| b.try_into().ok())
                .expect("a PNG header is 24 bytes long");
            u32::from_be_bytes(bytes)
        };
        UVec2::new(field(16), field(20))
    }

    #[test]
    fn the_baked_manifests_hold_every_clip_the_game_plays() {
        let grunt = sheet(GRUNT_MANIFEST);
        assert_eq!(usize::try_from(grunt.directions), Ok(DIRECTIONS));
        for clip in ["idle", "walk", "attack", "death"] {
            assert!(grunt.clip("grunt", clip).is_ok(), "grunt {clip}");
        }
        assert!(sheet(FLAME_MANIFEST).clip("torch_flame", "burn").is_ok());

        let building: BuildingManifest =
            ron::from_str(BUILDING_MANIFEST).expect("the baked building manifest parses");
        assert_eq!(building.flames.len(), 5);

        let villager = sheet(VILLAGER_MANIFEST);
        assert_eq!(usize::try_from(villager.directions), Ok(DIRECTIONS));
        assert!(VillagerClips::load(&villager).is_ok());
        let trees = sheet(TREES_MANIFEST);
        for name in TREE_MIX {
            assert!(trees.still("trees", name).is_ok(), "tree {name}");
        }
        let ores = OreFrames::load(&sheet(ORES_MANIFEST)).expect("every ore has a heap");
        for kind in ResourceKind::ALL {
            let gathered_elsewhere = matches!(kind, ResourceKind::Food | ResourceKind::Wood);
            assert_eq!(ores.frame(kind).is_none(), gathered_elsewhere, "{kind:?}");
        }
        let farm = sheet(FARM_MANIFEST);
        assert!(farm.still("farm", "site").is_ok());
        assert!(farm.still("farm", "field").is_ok());
        for still in [&trees, &farm, &sheet(ORES_MANIFEST)] {
            assert_eq!(still.directions, 1, "props are baked facing one way");
        }
    }

    /// The villager's walk is baked at 1.5 m/s over one 0.8 s stride cycle
    /// (`tools/art-rig/eot/assets/villager.py`); walking any faster or slower slides its feet.
    #[test]
    fn a_villager_walks_at_the_pace_its_stride_was_baked_for() {
        let walk = sheet(VILLAGER_MANIFEST)
            .clip("villager", "walk")
            .expect("the villager has a walk clip");
        assert_eq!(walk.duration(), Duration::from_millis(800));
        assert!((VILLAGER_WALK_SPEED_M - 1.5).abs() < 1e-6);
    }

    /// A fighting villager plays its work clip and lands one blow per loop of it.
    #[test]
    fn a_villager_lands_one_blow_per_swing_of_its_work_clip() {
        let work = sheet(VILLAGER_MANIFEST)
            .clip("villager", "work")
            .expect("the villager has a work clip");
        assert!((work.duration().as_secs_f32() - VILLAGER_SWING_SECS).abs() < 1e-6);
    }

    #[test]
    fn a_tree_looks_the_same_wherever_its_cell_is_measured_from() {
        let cell = IVec2::new(40, 211);
        let centre = cell_centre(cell);
        let pick = tree_pick(centre);
        assert!(pick < TREE_MIX.len());
        assert_eq!(tree_pick(centre + Vec2::new(0.2, -0.2)), pick);
    }

    #[test]
    fn a_forest_mixes_every_kind_of_tree() {
        let mut seen = [false; TREE_MIX.len()];
        for x in 0..20 {
            for y in 0..20 {
                if let Some(slot) = seen.get_mut(tree_pick(cell_centre(IVec2::new(x, y)))) {
                    *slot = true;
                }
            }
        }
        assert!(seen.iter().all(|&seen| seen), "{seen:?}");
    }

    #[test]
    fn the_menus_torch_draws_every_flame_pixel_as_the_same_whole_square() {
        let flame = sheet(FLAME_MANIFEST);
        let cell = UVec2::new(flame.frame_width, flame.frame_height).as_vec2();
        let scale = TORCH_ICON_SIZE / cell;

        assert_eq!(scale.x, scale.y, "{TORCH_ICON_SIZE} for a {cell} frame");
        assert_eq!(scale.x.fract(), 0.0, "{TORCH_ICON_SIZE} for a {cell} frame");
    }

    #[test]
    fn every_baked_image_matches_its_manifest() {
        let grunt = sheet(GRUNT_MANIFEST);
        assert_eq!(
            png_size(include_bytes!("../assets/images/units/grunt.png")),
            UVec2::new(
                grunt.frame_width * grunt.columns(),
                grunt.frame_height * grunt.directions
            )
        );
        let flame = sheet(FLAME_MANIFEST);
        assert_eq!(
            png_size(include_bytes!("../assets/images/world/torch_flame.png")),
            UVec2::new(
                flame.frame_width * flame.columns(),
                flame.frame_height * flame.directions
            )
        );
        let building: BuildingManifest =
            ron::from_str(BUILDING_MANIFEST).expect("the baked building manifest parses");
        assert_eq!(
            png_size(include_bytes!("../assets/images/world/town_center.png")),
            UVec2::new(building.sprite.width, building.sprite.height)
        );
        assert_eq!(
            png_size(include_bytes!(
                "../assets/images/world/town_center_ground.png"
            )),
            UVec2::new(building.ground.width, building.ground.height)
        );
        assert_eq!(
            png_size(include_bytes!("../assets/images/world/ground.png")).as_vec2(),
            GROUND_TILE_PX
        );
        for (png, manifest) in [
            (
                &include_bytes!("../assets/images/units/villager.png")[..],
                VILLAGER_MANIFEST,
            ),
            (
                &include_bytes!("../assets/images/world/trees.png")[..],
                TREES_MANIFEST,
            ),
            (
                &include_bytes!("../assets/images/world/ores.png")[..],
                ORES_MANIFEST,
            ),
            (
                &include_bytes!("../assets/images/world/farm.png")[..],
                FARM_MANIFEST,
            ),
        ] {
            let manifest = sheet(manifest);
            assert_eq!(
                png_size(png),
                UVec2::new(
                    manifest.frame_width * manifest.columns(),
                    manifest.frame_height * manifest.directions
                )
            );
        }
    }

    #[test]
    fn a_strike_lands_as_the_attack_clip_ends() {
        let attack = sheet(GRUNT_MANIFEST)
            .clip("grunt", "attack")
            .expect("the grunt has an attack clip");
        assert_eq!(attack.duration(), ENEMY_STRIKE_TIME);
    }

    #[test]
    fn a_fallen_grunt_finishes_dying_before_it_fades() {
        let death = sheet(GRUNT_MANIFEST)
            .clip("grunt", "death")
            .expect("the grunt has a death clip");
        assert!(death.duration() + FALLEN_FADE <= FALLEN_LIFETIME);
    }

    #[test]
    fn the_anchor_puts_the_manifest_origin_on_the_entity() {
        assert_eq!(anchor(84, 72, (42, 54)).0, Vec2::new(0.0, -0.25));
        assert_eq!(anchor(100, 50, (0, 0)).0, Vec2::new(-0.5, 0.5));
    }

    #[test]
    fn the_ground_covers_the_view_on_the_buildings_tile_lattice() {
        let views = [
            (Vec2::ZERO, Vec2::new(640.0, 360.0)),
            (Vec2::new(511.0, -255.0), Vec2::new(640.0, 360.0)),
            (Vec2::new(-512.0, 256.0), Vec2::new(1920.0, 1080.0)),
            (Vec2::new(7_300.4, -3_650.9), Vec2::new(1_000.0, 2_000.0)),
            (Vec2::new(-90.0, 30.0), Vec2::new(2_560.0, 1_440.0)),
        ];
        for (view_centre, view_half) in views {
            let (centre, size) = ground_layout(view_centre, view_half);
            let reach = (view_centre - centre).abs() + view_half;
            assert!(
                (size / 2.0).cmpge(reach + GROUND_TILE_PX / 2.0).all(),
                "{size:?} round {centre:?} leaves the view {view_centre:?} ± {view_half:?} bare"
            );
            // An even number of whole tiles round a tile corner puts the corners on the
            // lattice through the world origin.
            let tiles = size / GROUND_TILE_PX;
            assert_eq!(tiles % 2.0, Vec2::ZERO, "{tiles:?} tiles");
            let corner = centre / GROUND_TILE_PX;
            assert_eq!(corner, corner.round(), "centred on {centre:?}");
        }
    }

    #[test]
    fn the_ground_follows_the_camera() {
        let mut world = World::new();
        let view = Vec2::new(2_000.0, -700.0);
        let mut projection = OrthographicProjection::default_2d();
        projection.area = Rect::from_center_half_size(Vec2::ZERO, Vec2::new(960.0, 540.0));
        world.spawn((
            Camera2d,
            Transform::from_translation(view.extend(5.0)),
            Projection::Orthographic(projection),
        ));
        let ground = world
            .spawn((
                Ground,
                Sprite::default(),
                Transform::from_xyz(0.0, 0.0, GROUND_Z),
            ))
            .id();

        world
            .run_system_once(keep_ground_under_view)
            .expect("keep_ground_under_view's params are always valid");

        let (centre, size) = ground_layout(view, Vec2::new(960.0, 540.0));
        let transform = world
            .get::<Transform>(ground)
            .expect("the ground has a Transform");
        assert_eq!(transform.translation, centre.extend(GROUND_Z));
        let sprite = world
            .get::<Sprite>(ground)
            .expect("the ground has a Sprite");
        assert_eq!(sprite.custom_size, Some(size));
    }

    #[test]
    fn the_ground_stays_put_while_the_view_stays_within_a_tile() {
        let view_half = Vec2::new(960.0, 540.0);
        let here = ground_layout(Vec2::new(100.0, 50.0), view_half);
        assert_eq!(ground_layout(Vec2::new(-200.0, -100.0), view_half), here);
        assert_ne!(ground_layout(Vec2::new(600.0, 50.0), view_half), here);
    }

    #[test]
    fn direction_sector_matches_the_bakes_row_order() {
        let cases = [
            (Vec2::new(1.0, 0.0), 0),
            (Vec2::new(1.0, 1.0), 1),
            (Vec2::new(0.0, 1.0), 2),
            (Vec2::new(-1.0, 1.0), 3),
            (Vec2::new(-1.0, 0.0), 4),
            (Vec2::new(-1.0, -1.0), 5),
            (Vec2::new(0.0, -1.0), 6),
            (Vec2::new(1.0, -1.0), 7),
        ];
        for (dir, expected) in cases {
            assert_eq!(direction_sector(dir), expected, "for direction {dir:?}");
        }
    }

    #[test]
    fn a_looping_clip_wraps_round_and_a_one_shot_holds_its_last_frame() {
        let grunt = sheet(GRUNT_MANIFEST);
        let walk = grunt.clip("grunt", "walk").expect("the grunt walks");
        let death = grunt.clip("grunt", "death").expect("the grunt dies");
        let columns = usize::try_from(grunt.columns()).expect("a few dozen columns");

        let mut player = ClipPlayer::new(walk, columns, 2);
        assert_eq!(player.atlas_index(), 2 * columns + walk.start);
        player.advance(walk.duration());
        assert_eq!(player.frame, 0);
        player.advance(walk.frame_time() * 3);
        assert_eq!(player.atlas_index(), 2 * columns + walk.start + 3);

        player.play(death);
        assert_eq!(player.frame, 0);
        player.advance(death.duration() + Duration::from_secs(1));
        assert_eq!(player.frame, death.frames - 1);
    }
}
