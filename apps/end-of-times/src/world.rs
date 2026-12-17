//! The isometric world the run plays out in: a single tiled ground texture under the building
//! and enemies, plus swapping their headless placeholder sprites (`run.rs`) for the real
//! generated art.
//!
//! Kept out of `run::RunPlugin` and never added under `MinimalPlugins` — same reasoning as
//! `lib.rs`'s own split between `configure` and `run`: this needs the real asset/render
//! pipeline (a working `AssetServer`), which only `DefaultPlugins` sets up, so `run.rs`'s tests
//! never have to pay for it.
//!
//! The ground is one `Sprite` with [`bevy::sprite::SpriteImageMode::Tiled`], repeating a single
//! seamless isometric-diamond tile texture (see `assets/images/generated/PROMPTS.md`'s
//! `ground_tile` entry) across [`GROUND_SIZE`] — not one entity per tile: a run-sized grid
//! (`run::ENEMY_SPAWN_RADIUS` is now large enough that a bigger map takes enemies ~2 minutes to
//! cross) would mean tens of thousands of mesh entities for what the old per-tile-diamond-mesh
//! approach drew. The shader-side tiling in `SpriteImageMode::Tiled` is O(1) in map size instead.

use std::fs;
use std::path::Path;
use std::time::Duration;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::run::{
    AppState, BUILDING_POSITION, ENEMY_SIZE, ENEMY_SPAWN_RADIUS, Enemy, EnemySizeScale,
    MainBuilding,
};

const BUILDING_IMAGE: &str = "images/generated/main_building.png";
/// Native pixel dimensions of `main_building.png` (`192×192`), used as the sprite's visual size
/// so `ImagePlugin::default_nearest()` renders every pixel cleanly at 1:1 instead of dropping
/// pixels when downscaling into `run::BUILDING_SIZE`'s smaller placeholder box.
const BUILDING_SPRITE_SIZE: Vec2 = Vec2::splat(192.0);
/// Animated 8-direction walk atlas produced by `tools/art-rig/` (8 rows in `direction_sector`
/// order × N columns). When its companion `.atlas.ron` manifest is present on disk, enemies use
/// this animated `TextureAtlas` automatically; otherwise they fall back to the legacy static
/// [`ENEMY_DIRECTION_SPRITES`] below.
const ENEMY_WALK_ATLAS_IMAGE: &str = "images/units/monster_grunt_walk.png";
const ENEMY_WALK_ATLAS_MANIFEST_REL: &str = "assets/images/units/monster_grunt_walk.atlas.ron";
/// 8 separately-rendered compass-direction poses (legacy static fallback when no animated atlas
/// sheet has been generated yet) picked each frame by the enemy's current movement direction
/// toward the building, in the order [`direction_sector`] indexes: E, NE, N, NW, W, SW, S, SE.
const ENEMY_DIRECTION_SPRITES: [&str; 8] = [
    "images/generated/monster_directions/monster_grunt_e.png",
    "images/generated/monster_directions/monster_grunt_ne.png",
    "images/generated/monster_directions/monster_grunt_n.png",
    "images/generated/monster_directions/monster_grunt_nw.png",
    "images/generated/monster_directions/monster_grunt_w.png",
    "images/generated/monster_directions/monster_grunt_sw.png",
    "images/generated/monster_directions/monster_grunt_s.png",
    "images/generated/monster_directions/monster_grunt_se.png",
];

/// Seamless isometric-diamond ground tile, repeated by [`spawn_ground`] across [`GROUND_SIZE`].
/// See `assets/images/generated/PROMPTS.md`'s `ground_tile` entry for how it was generated.
const GROUND_TILE_IMAGE: &str = "images/generated/ground_tile.png";
/// `ground_tile.png`'s width in pixels, needed to convert [`GROUND_TILE_WIDTH`] (a world-space
/// size) into the `stretch_value` `SpriteImageMode::Tiled` expects, which scales image pixels
/// rather than world units directly. Update this if the asset is ever regenerated at a
/// different resolution (its height is cropped to exactly half its width, a 2:1 dimetric
/// diamond, so only the width is needed here).
const GROUND_TILE_IMAGE_PX_WIDTH: f32 = 1984.0;
/// World-space width of one repeated ground tile — the isometric 2:1 dimetric diamond size used
/// throughout the game's concept art, matching [`BUILDING_SIZE`]/[`ENEMY_SIZE`]'s scale.
const GROUND_TILE_WIDTH: f32 = 56.0;
const GROUND_TILE_STRETCH: f32 = GROUND_TILE_WIDTH / GROUND_TILE_IMAGE_PX_WIDTH;
const TILE_Z: f32 = -10.0;
/// How much further out than `run::ENEMY_SPAWN_RADIUS` the ground extends in every direction,
/// so the ground never visibly runs out under an enemy spawned right at the edge of its ring.
const GROUND_MARGIN: f32 = 1.1;
/// A square big enough to comfortably contain every enemy's spawn ring
/// (`run::ENEMY_SPAWN_RADIUS`), centered on the building at the origin.
const GROUND_SIZE: Vec2 = Vec2::splat(2.0 * ENEMY_SPAWN_RADIUS * GROUND_MARGIN);

/// Draws the isometric ground and the generated building/enemy art over the run's placeholder
/// sprites. See the module doc comment for why this is separate from [`crate::run::RunPlugin`].
#[derive(Debug, Default)]
pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, load_enemy_visuals)
            .add_systems(OnEnter(AppState::InRun), spawn_ground)
            .add_systems(
                Update,
                (
                    apply_building_sprite,
                    apply_enemy_sprite,
                    update_enemy_facing_sprite,
                    advance_sprite_animations,
                )
                    .run_if(in_state(AppState::InRun)),
            );
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn spawn_ground(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands.spawn((
        Sprite {
            image: asset_server.load(GROUND_TILE_IMAGE),
            image_mode: SpriteImageMode::Tiled {
                tile_x: true,
                tile_y: true,
                stretch_value: GROUND_TILE_STRETCH,
            },
            custom_size: Some(GROUND_SIZE),
            ..default()
        },
        Transform::from_translation(Vec3::new(0.0, 0.0, TILE_Z)),
        DespawnOnExit(AppState::InRun),
    ));
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn apply_building_sprite(
    asset_server: Res<AssetServer>,
    mut buildings: Query<&mut Sprite, (With<MainBuilding>, Added<MainBuilding>)>,
) {
    for mut sprite in &mut buildings {
        sprite.image = asset_server.load(BUILDING_IMAGE);
        sprite.color = Color::WHITE;
        sprite.custom_size = Some(BUILDING_SPRITE_SIZE);
    }
}

/// Grid layout metadata emitted alongside a packed sprite sheet by `tools/art-rig/pack_atlas.py`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct SpriteSheetMeta {
    frame_width: u32,
    frame_height: u32,
    columns: u32,
    rows: u32,
    fps: f32,
}

impl SpriteSheetMeta {
    fn is_valid_8dir(&self) -> bool {
        self.frame_width > 0
            && self.frame_height > 0
            && self.columns > 0
            && usize::try_from(self.rows) == Ok(ENEMY_DIRECTION_SPRITES.len())
            && self.fps.is_finite()
            && self.fps > 0.0
    }
}

/// Per-entity animation state for an 8-direction `TextureAtlas` sheet (rows = compass sectors in
/// [`direction_sector`] order, columns = sequential animation frames).
#[derive(Component, Debug)]
struct SpriteSheetAnimation {
    columns: usize,
    row: usize,
    frame: usize,
    timer: Timer,
}

impl SpriteSheetAnimation {
    fn new(columns: usize, row: usize, fps: f32) -> Self {
        let frame_duration = Duration::from_secs_f32(1.0 / fps);
        Self {
            columns: columns.max(1),
            row,
            frame: 0,
            timer: Timer::new(frame_duration, TimerMode::Repeating),
        }
    }

    fn atlas_index(&self) -> usize {
        self.row * self.columns + self.frame
    }

    fn set_row(&mut self, row: usize) {
        self.row = row;
    }
}

/// Pre-loaded enemy art handles, loaded once at app startup so assigning them on spawn or facing
/// change never races against `AssetServer` loading (which otherwise flashes a white placeholder).
#[derive(Resource)]
enum EnemyVisuals {
    AnimatedAtlas {
        image: Handle<Image>,
        layout: Handle<TextureAtlasLayout>,
        frame_size: Vec2,
        columns: usize,
        fps: f32,
    },
    StaticDirections([Handle<Image>; ENEMY_DIRECTION_SPRITES.len()]),
}

fn load_enemy_walk_manifest() -> Option<SpriteSheetMeta> {
    let cwd_path = Path::new(ENEMY_WALK_ATLAS_MANIFEST_REL);
    let manifest_dir_path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join(ENEMY_WALK_ATLAS_MANIFEST_REL);
    let path = if cwd_path.is_file() {
        cwd_path
    } else if manifest_dir_path.is_file() {
        &manifest_dir_path
    } else {
        return None;
    };

    let raw = match fs::read_to_string(path) {
        Ok(contents) => contents,
        Err(err) => {
            tracing::warn!(?err, path = %path.display(), "failed to read enemy atlas manifest");
            return None;
        }
    };

    match ron::from_str::<SpriteSheetMeta>(&raw) {
        Ok(meta) if meta.is_valid_8dir() => Some(meta),
        Ok(meta) => {
            tracing::warn!(
                ?meta,
                path = %path.display(),
                "ignoring invalid 8-direction enemy atlas manifest"
            );
            None
        }
        Err(err) => {
            tracing::warn!(?err, path = %path.display(), "failed to parse enemy atlas manifest");
            None
        }
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn load_enemy_visuals(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut atlas_layouts: ResMut<Assets<TextureAtlasLayout>>,
) {
    if let Some(meta) = load_enemy_walk_manifest()
        && let Ok(columns) = usize::try_from(meta.columns)
    {
        let layout = TextureAtlasLayout::from_grid(
            UVec2::new(meta.frame_width, meta.frame_height),
            meta.columns,
            meta.rows,
            None,
            None,
        );
        let layout_handle = atlas_layouts.add(layout);
        let image_handle = asset_server.load(ENEMY_WALK_ATLAS_IMAGE);
        tracing::info!(
            columns = meta.columns,
            rows = meta.rows,
            fps = meta.fps,
            "loaded animated 8-direction enemy atlas"
        );
        #[expect(
            clippy::cast_precision_loss,
            reason = "sprite frame pixel dimensions are small (< 1024) and exact in f32"
        )]
        let frame_size = Vec2::new(meta.frame_width as f32, meta.frame_height as f32);
        commands.insert_resource(EnemyVisuals::AnimatedAtlas {
            image: image_handle,
            layout: layout_handle,
            frame_size,
            columns,
            fps: meta.fps,
        });
        return;
    }

    commands.insert_resource(EnemyVisuals::StaticDirections(
        ENEMY_DIRECTION_SPRITES.map(|path| asset_server.load(path)),
    ));
}

/// Tracks which of the 8 compass sectors an enemy is currently facing, so
/// [`update_enemy_facing_sprite`] only updates the sprite or atlas row when the sector changes.
#[derive(Component)]
struct EnemyFacing(usize);

/// Buckets a movement direction into one of 8 compass sectors, 45 degrees wide and centered on
/// the compass point, indexing [`ENEMY_DIRECTION_SPRITES`] (E, NE, N, NW, W, SW, S, SE in that
/// order, matching standard screen-space angle 0 = +X/east, 90 = +Y/north).
#[expect(
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation,
    reason = "normalized is in [0, 360), so the division result is in [0, 8) before the modulo"
)]
fn direction_sector(direction: Vec2) -> usize {
    let degrees = direction.y.atan2(direction.x).to_degrees();
    let normalized = (degrees + 360.0) % 360.0;
    (((normalized + 22.5) / 45.0) as usize) % ENEMY_DIRECTION_SPRITES.len()
}

/// The sector to show for an enemy that hasn't moved yet (zero-length direction, so
/// [`direction_sector`]'s angle would be meaningless) — any fixed sector is fine since there's
/// no real facing to express.
const DEFAULT_ENEMY_SECTOR: usize = 0;

#[expect(
    clippy::type_complexity,
    reason = "a Bevy query tuple reads clearly as-is; a type alias would just hide the With/\
               Added filter at the call site"
)]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn apply_enemy_sprite(
    mut commands: Commands,
    visuals: Res<EnemyVisuals>,
    mut enemies: Query<
        (Entity, &Transform, &EnemySizeScale, &mut Sprite),
        (With<Enemy>, Added<Enemy>),
    >,
) {
    for (entity, transform, scale, mut sprite) in &mut enemies {
        let direction = (BUILDING_POSITION - transform.translation).truncate();
        let sector = if direction.length() <= f32::EPSILON {
            DEFAULT_ENEMY_SECTOR
        } else {
            direction_sector(direction)
        };
        sprite.color = Color::WHITE;
        match visuals.as_ref() {
            EnemyVisuals::AnimatedAtlas {
                image,
                layout,
                frame_size,
                columns,
                fps,
            } => {
                let anim = SpriteSheetAnimation::new(*columns, sector, *fps);
                sprite.image = image.clone();
                sprite.custom_size = Some(*frame_size * scale.0);
                sprite.texture_atlas = Some(TextureAtlas {
                    layout: layout.clone(),
                    index: anim.atlas_index(),
                });
                commands.entity(entity).insert((EnemyFacing(sector), anim));
            }
            EnemyVisuals::StaticDirections(textures) => {
                sprite.image = textures[sector].clone();
                sprite.custom_size = Some(ENEMY_SIZE * scale.0);
                commands.entity(entity).insert(EnemyFacing(sector));
            }
        }
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn update_enemy_facing_sprite(
    visuals: Res<EnemyVisuals>,
    mut enemies: Query<
        (
            &Transform,
            &mut Sprite,
            &mut EnemyFacing,
            Option<&mut SpriteSheetAnimation>,
        ),
        With<Enemy>,
    >,
) {
    for (transform, mut sprite, mut facing, anim) in &mut enemies {
        let direction = (BUILDING_POSITION - transform.translation).truncate();
        if direction.length() <= f32::EPSILON {
            continue;
        }
        let sector = direction_sector(direction);
        if sector == facing.0 {
            continue;
        }
        facing.0 = sector;
        match (visuals.as_ref(), anim) {
            (EnemyVisuals::AnimatedAtlas { .. }, Some(mut anim)) => {
                anim.set_row(sector);
                if let Some(atlas) = sprite.texture_atlas.as_mut() {
                    atlas.index = anim.atlas_index();
                }
            }
            (EnemyVisuals::StaticDirections(textures), _) => {
                sprite.image = textures[sector].clone();
            }
            (EnemyVisuals::AnimatedAtlas { .. }, None) => {}
        }
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn advance_sprite_animations(
    time: Res<Time>,
    mut sprites: Query<(&mut Sprite, &mut SpriteSheetAnimation)>,
) {
    for (mut sprite, mut anim) in &mut sprites {
        anim.timer.tick(time.delta());
        if anim.timer.just_finished() {
            anim.frame = (anim.frame + 1) % anim.columns;
            if let Some(atlas) = sprite.texture_atlas.as_mut() {
                atlas.index = anim.atlas_index();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy::prelude::*;

    use super::{
        SpriteSheetAnimation, SpriteSheetMeta, advance_sprite_animations, direction_sector,
    };

    #[test]
    fn sprite_sheet_meta_parses_pack_atlas_ron_and_rejects_invalid_grids() {
        let sample = "(\n    frame_width: 64,\n    frame_height: 64,\n    columns: 6,\n    rows: 8,\n    fps: 10.0,\n)\n";
        let parsed: Result<SpriteSheetMeta, _> = ron::from_str(sample);
        assert_eq!(
            parsed,
            Ok(SpriteSheetMeta {
                frame_width: 64,
                frame_height: 64,
                columns: 6,
                rows: 8,
                fps: 10.0,
            })
        );
        if let Ok(meta) = parsed {
            assert!(meta.is_valid_8dir());
            assert!(!SpriteSheetMeta { rows: 4, ..meta }.is_valid_8dir());
            assert!(!SpriteSheetMeta { columns: 0, ..meta }.is_valid_8dir());
            assert!(!SpriteSheetMeta { fps: 0.0, ..meta }.is_valid_8dir());
        }
    }

    #[test]
    fn direction_sector_matches_art_rig_compass_order() {
        // E=0, NE=1, N=2, NW=3, W=4, SW=5, S=6, SE=7 (contract shared with tools/art-rig/render_sheet.py)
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
    fn advance_sprite_animations_cycles_frames_within_row_and_wraps() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            Duration::from_millis(100),
        ));
        app.add_systems(Update, advance_sprite_animations);

        let entity = app
            .world_mut()
            .spawn((
                Sprite {
                    texture_atlas: Some(TextureAtlas {
                        layout: Handle::default(),
                        index: 6, // row 2 * 3 columns + frame 0
                    }),
                    ..default()
                },
                SpriteSheetAnimation::new(3, 2, 10.0),
            ))
            .id();

        // First update initializes TimePlugin; subsequent updates advance by 100ms each.
        app.update();

        let mut observed = Vec::new();
        for _ in 0..4 {
            app.update();
            let index = app
                .world()
                .get::<Sprite>(entity)
                .and_then(|s| s.texture_atlas.as_ref())
                .map(|a| a.index);
            observed.push(index);
        }
        assert_eq!(observed, vec![Some(6), Some(7), Some(8), Some(6)]);
    }
}
