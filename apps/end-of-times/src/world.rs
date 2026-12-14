//! The isometric world the run plays out in: a flat grid of ground tiles, plus swapping the
//! building and enemies' headless placeholder sprites (`run.rs`) for the real generated art.
//!
//! Kept out of `run::RunPlugin` and never added under `MinimalPlugins` — same reasoning as
//! `lib.rs`'s own split between `configure` and `run`: this needs the real asset/render
//! pipeline (`Assets<Mesh>`, `Assets<ColorMaterial>`, a working `AssetServer`), which only
//! `DefaultPlugins` sets up, so `run.rs`'s tests never have to pay for it.
//!
//! The ground itself is drawn as flat-colored diamond meshes, not textured tiles: final-fidelity
//! ground art is explicitly deferred past this slice (`apps/end-of-times/docs/design.md`, "Final-fidelity
//! art... is deferred to a later phase").

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, Mesh2d, PrimitiveTopology};
use bevy::prelude::*;
use bevy::sprite_render::{ColorMaterial, MeshMaterial2d};

use crate::run::{
    AppState, BUILDING_POSITION, BUILDING_SIZE, ENEMY_SIZE, Enemy, EnemySizeScale, MainBuilding,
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

const TILE_WIDTH: f32 = 56.0;
const TILE_HEIGHT: f32 = 28.0;
/// Tiles extend this many steps out from the building in every grid direction — comfortably
/// past `run::ENEMY_SPAWN_RADIUS`, so the ground never runs out under an enemy.
const GRID_RADIUS: i32 = 12;
const TILE_Z: f32 = -10.0;
/// A small palette of close, muted shades (not one flat color) so the ground reads as a grid of
/// individual tiles rather than a single giant diamond.
const TILE_PALETTE: [Color; 4] = [
    Color::srgb(0.16, 0.13, 0.24),
    Color::srgb(0.19, 0.16, 0.27),
    Color::srgb(0.14, 0.11, 0.21),
    Color::srgb(0.17, 0.14, 0.25),
];

/// Draws the isometric ground grid and the generated building/enemy art over the run's
/// placeholder sprites. See the module doc comment for why this is separate from
/// [`crate::run::RunPlugin`].
#[derive(Debug, Default)]
pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, load_enemy_direction_textures)
            .add_systems(OnEnter(AppState::InRun), spawn_ground_grid)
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

/// Scatters tile shades across the grid without a real RNG dependency — the same trick
/// `menu.rs` and `run.rs` use for their own ambient/spawn placement.
fn palette_index(col: i32, row: i32) -> usize {
    let mix = col.wrapping_mul(374_761_393) ^ row.wrapping_mul(668_265_263);
    (mix.unsigned_abs() as usize) % TILE_PALETTE.len()
}

#[expect(
    clippy::cast_precision_loss,
    reason = "the grid radius stays small (tens of tiles); exact f32 conversion is not \
               required for a tile position"
)]
fn tile_center(col: i32, row: i32) -> Vec2 {
    Vec2::new(
        (col - row) as f32 * (TILE_WIDTH / 2.0),
        -((col + row) as f32) * (TILE_HEIGHT / 2.0),
    )
}

/// A single isometric diamond, in local space, tall enough on its own to need no texture.
fn diamond_mesh() -> Mesh {
    let (half_width, half_height) = (TILE_WIDTH / 2.0, TILE_HEIGHT / 2.0);
    let positions: Vec<[f32; 3]> = vec![
        [0.0, half_height, 0.0],
        [half_width, 0.0, 0.0],
        [0.0, -half_height, 0.0],
        [-half_width, 0.0, 0.0],
    ];
    let normals = vec![[0.0, 0.0, 1.0]; 4];
    let uvs: Vec<[f32; 2]> = vec![[0.5, 0.0], [1.0, 0.5], [0.5, 1.0], [0.0, 0.5]];
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]))
}

fn spawn_ground_grid(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    let mesh = meshes.add(diamond_mesh());
    let tile_materials: Vec<_> = TILE_PALETTE
        .into_iter()
        .map(|color| materials.add(ColorMaterial::from_color(color)))
        .collect();

    for col in -GRID_RADIUS..=GRID_RADIUS {
        for row in -GRID_RADIUS..=GRID_RADIUS {
            commands.spawn((
                Mesh2d(mesh.clone()),
                MeshMaterial2d(tile_materials[palette_index(col, row)].clone()),
                Transform::from_translation(tile_center(col, row).extend(TILE_Z)),
                DespawnOnExit(AppState::InRun),
            ));
        }
    }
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
