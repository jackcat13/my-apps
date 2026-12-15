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

use bevy::prelude::*;

use crate::run::{
    AppState, BUILDING_POSITION, BUILDING_SIZE, ENEMY_SIZE, ENEMY_SPAWN_RADIUS, Enemy,
    EnemySizeScale, MainBuilding,
};

const BUILDING_IMAGE: &str = "images/generated/main_building.png";
/// 8 separately-rendered compass-direction poses (not a walk cycle yet — see `AGENTS.md`'s
/// "Monster animation" section) picked each frame by the enemy's current movement direction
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
        app.add_systems(Startup, load_enemy_direction_textures)
            .add_systems(OnEnter(AppState::InRun), spawn_ground)
            .add_systems(
                Update,
                (
                    apply_building_sprite,
                    apply_enemy_sprite,
                    update_enemy_facing_sprite,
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
        sprite.custom_size = Some(BUILDING_SIZE);
    }
}

/// Pre-loaded handles for the 8 [`ENEMY_DIRECTION_SPRITES`], loaded once at app startup (well
/// before any enemy ever spawns) so that assigning one to `Sprite.image` — on spawn or on a
/// facing change — never hands the renderer a handle that's still loading. An unloaded texture
/// falls back to Bevy's default white placeholder, which is exactly the "monster flashes a
/// white square" bug this exists to prevent: calling `asset_server.load` fresh, per entity, per
/// frame, kept re-triggering that race.
#[derive(Resource)]
struct EnemyDirectionTextures([Handle<Image>; ENEMY_DIRECTION_SPRITES.len()]);

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn load_enemy_direction_textures(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands.insert_resource(EnemyDirectionTextures(
        ENEMY_DIRECTION_SPRITES.map(|path| asset_server.load(path)),
    ));
}

/// Tracks which of the 8 [`ENEMY_DIRECTION_SPRITES`] an enemy is currently showing, so
/// [`update_enemy_facing_sprite`] only swaps `Sprite.image` when the enemy's facing actually
/// changes sector, not every frame.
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
    textures: Res<EnemyDirectionTextures>,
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
        sprite.image = textures.0[sector].clone();
        sprite.color = Color::WHITE;
        sprite.custom_size = Some(ENEMY_SIZE * scale.0);
        commands.entity(entity).insert(EnemyFacing(sector));
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn update_enemy_facing_sprite(
    textures: Res<EnemyDirectionTextures>,
    mut enemies: Query<(&Transform, &mut Sprite, &mut EnemyFacing), With<Enemy>>,
) {
    for (transform, mut sprite, mut facing) in &mut enemies {
        let direction = (BUILDING_POSITION - transform.translation).truncate();
        if direction.length() <= f32::EPSILON {
            continue;
        }
        let sector = direction_sector(direction);
        if sector != facing.0 {
            facing.0 = sector;
            sprite.image = textures.0[sector].clone();
        }
    }
}
