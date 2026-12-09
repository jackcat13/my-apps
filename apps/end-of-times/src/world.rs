//! The isometric world the run plays out in: a flat grid of ground tiles, plus swapping the
//! building and enemies' headless placeholder sprites (`run.rs`) for the real generated art.
//!
//! Kept out of `run::RunPlugin` and never added under `MinimalPlugins` — same reasoning as
//! `lib.rs`'s own split between `configure` and `run`: this needs the real asset/render
//! pipeline (`Assets<Mesh>`, `Assets<ColorMaterial>`, a working `AssetServer`), which only
//! `DefaultPlugins` sets up, so `run.rs`'s tests never have to pay for it.
//!
//! The ground itself is drawn as flat-colored diamond meshes, not textured tiles: final-fidelity
//! ground art is explicitly deferred past this slice (`docs/new-game-design.md`, "Final-fidelity
//! art... is deferred to a later phase").

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, Mesh2d, PrimitiveTopology};
use bevy::prelude::*;
use bevy::sprite_render::{ColorMaterial, MeshMaterial2d};

use crate::run::{AppState, BUILDING_SIZE, ENEMY_SIZE, Enemy, MainBuilding};

const BUILDING_IMAGE: &str = "images/generated/main_building.png";
const ENEMY_IMAGE: &str = "images/generated/monster_grunt.png";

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
        app.add_systems(OnEnter(AppState::InRun), spawn_ground_grid)
            .add_systems(
                Update,
                (apply_building_sprite, apply_enemy_sprite).run_if(in_state(AppState::InRun)),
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

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn apply_enemy_sprite(
    asset_server: Res<AssetServer>,
    mut enemies: Query<&mut Sprite, (With<Enemy>, Added<Enemy>)>,
) {
    for mut sprite in &mut enemies {
        sprite.image = asset_server.load(ENEMY_IMAGE);
        sprite.color = Color::WHITE;
        sprite.custom_size = Some(ENEMY_SIZE);
    }
}
