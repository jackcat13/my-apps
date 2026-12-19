//! Lays out a run's map: woods, lone trees and ore veins, scattered differently every run from a
//! seed. Woods follow Perlin noise, so they come in natural-looking blobs and belts with clearings
//! between them; ore veins are small ragged patches dotted about, the rarer ores further out.
//!
//! Around the Main building there is always a clearing to build in, with a woodline and a stone
//! patch close by, so every run can start gathering at once whatever the seed.
//!
//! Pure: [`generate`] returns where things go, and `economy.rs` spawns them. The noise and the
//! random numbers are written out here (a few dozen lines) rather than pulled in from a crate.

use core::f32::consts::{PI, TAU};

use bevy::prelude::*;

use crate::economy::ResourceKind;
use crate::nav::{MAP_CELLS, MAP_HALF_M};

/// Nothing grows or is found this close to the Main building's centre, in metres.
pub(crate) const CLEARING_M: f32 = 11.0;
/// The starting woodline's middle, in metres from the building, and how far it spreads.
const WOODLINE_DISTANCE_M: f32 = 17.0;
const WOODLINE_RADIUS_M: f32 = 5.0;
/// The starting stone patch's middle, in metres from the building, and how far it spreads.
const STARTING_STONE_DISTANCE_M: f32 = 13.5;
const STARTING_STONE_RADIUS_M: f32 = 1.8;
/// Veins and woods keep off the map's outermost cells.
const EDGE_M: f32 = 6.0;
/// How far apart two veins' middles are at least, in metres.
const VEIN_SPACING_M: f32 = 16.0;
/// No tree grows within this many cells of an ore node, so every vein can be walked up to.
const ORE_BREATHING_CELLS: i32 = 2;
/// The size of a wood, roughly: the noise's feature size in metres.
const FOREST_SCALE_M: f32 = 36.0;
const FOREST_OCTAVES: u32 = 4;
/// Noise above this is woodland, getting denser up to [`FOREST_CORE`].
const FOREST_EDGE: f32 = 0.12;
const FOREST_CORE: f32 = 0.32;
/// How many cells hold a tree at a wood's edge and deep inside it.
const EDGE_DENSITY: f32 = 0.35;
const CORE_DENSITY: f32 = 0.9;
/// The odds of a lone tree on open ground.
const STRAY_TREE_CHANCE: f32 = 0.01;
/// How ragged a patch's outline is: 0 is a disc.
const RAGGEDNESS: f32 = 0.45;

/// One kind of ore and how it is spread over the map.
struct Vein {
    kind: ResourceKind,
    count: usize,
    radius_m: f32,
    /// No vein of this kind starts closer to the building, in metres.
    nearest_m: f32,
}

/// Stone and coal are common, copper and iron less so, gold rare and far out.
const VEINS: [Vein; 5] = [
    Vein {
        kind: ResourceKind::Gold,
        count: 6,
        radius_m: 1.7,
        nearest_m: 55.0,
    },
    Vein {
        kind: ResourceKind::Iron,
        count: 10,
        radius_m: 2.0,
        nearest_m: 35.0,
    },
    Vein {
        kind: ResourceKind::Copper,
        count: 10,
        radius_m: 2.0,
        nearest_m: 35.0,
    },
    Vein {
        kind: ResourceKind::Coal,
        count: 14,
        radius_m: 2.2,
        nearest_m: 25.0,
    },
    Vein {
        kind: ResourceKind::Stone,
        count: 16,
        radius_m: 2.3,
        nearest_m: 25.0,
    },
];

/// Something to gather, standing on one cell: a tree ([`ResourceKind::Wood`]) or an ore node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Deposit {
    pub(crate) cell: IVec2,
    pub(crate) kind: ResourceKind,
}

/// `SplitMix64`: a tiny, well-mixed random number generator, plenty for scattering a map.
#[derive(Debug, Clone)]
pub(crate) struct SplitMix64(u64);

impl SplitMix64 {
    pub(crate) const fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub(crate) const fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in `[0, 1)`, in steps of 1/65536.
    pub(crate) fn unit(&mut self) -> f32 {
        f32::from(u16::try_from(self.next_u64() >> 48).unwrap_or(0)) / 65_536.0
    }

    /// Uniform in `0..n`.
    fn below(&mut self, n: usize) -> usize {
        let n = u64::try_from(n.max(1)).unwrap_or(1);
        usize::try_from(self.next_u64() % n).unwrap_or(0)
    }
}

/// Ken Perlin's improved gradient noise, in 2D: smooth hills and hollows about one unit apart,
/// between about -1 and 1.
#[derive(Debug, Clone)]
struct Perlin {
    permutation: [u8; 512],
}

impl Perlin {
    fn new(rng: &mut SplitMix64) -> Self {
        let mut shuffled: [u8; 256] = core::array::from_fn(|i| u8::try_from(i).unwrap_or(u8::MAX));
        for i in (1..shuffled.len()).rev() {
            shuffled.swap(i, rng.below(i + 1));
        }
        Self {
            permutation: core::array::from_fn(|i| shuffled[i % 256]),
        }
    }

    fn hash(&self, x: usize, y: usize) -> u8 {
        self.permutation[usize::from(self.permutation[x]) + y]
    }

    fn at(&self, point: Vec2) -> f32 {
        let floor = point.floor();
        let inside = point - floor;
        let corner = floor.as_ivec2();
        let x = usize::try_from(corner.x & 255).unwrap_or(0);
        let y = usize::try_from(corner.y & 255).unwrap_or(0);
        let fade = inside * inside * inside * (inside * (inside * 6.0 - 15.0) + 10.0);
        let dot = |dx: usize, dy: usize, offset: Vec2| {
            gradient(self.hash(x + dx, y + dy), inside - offset)
        };
        let bottom = dot(0, 0, Vec2::ZERO).lerp(dot(1, 0, Vec2::X), fade.x);
        let top = dot(0, 1, Vec2::Y).lerp(dot(1, 1, Vec2::ONE), fade.x);
        bottom.lerp(top, fade.y)
    }

    /// Several octaves of [`Perlin::at`] stacked, each half the size and half as strong: big
    /// shapes with ragged edges. Stays between about -1 and 1.
    fn fbm(&self, point: Vec2, octaves: u32) -> f32 {
        let (mut sum, mut weight, mut amplitude, mut frequency) = (0.0, 0.0, 1.0, 1.0);
        for octave in 0..octaves {
            // Each octave is shifted so their lattices don't line up.
            let shift = Vec2::splat(f32::from(u16::try_from(octave).unwrap_or(0)) * 17.3);
            sum += amplitude * self.at(point * frequency + shift);
            weight += amplitude;
            amplitude *= 0.5;
            frequency *= 2.0;
        }
        sum / weight
    }
}

/// One of 8 gradient directions, dotted with `offset`.
fn gradient(hash: u8, offset: Vec2) -> f32 {
    let Vec2 { x, y } = offset;
    match hash & 7 {
        0 => x + y,
        1 => -x + y,
        2 => x - y,
        3 => -x - y,
        4 => x,
        5 => -x,
        6 => y,
        _ => -y,
    }
}

/// The map being laid out, cell by cell.
struct Layout {
    cells: Vec<Option<ResourceKind>>,
}

impl Layout {
    fn new() -> Self {
        Self {
            cells: vec![None; usize::try_from(MAP_CELLS * MAP_CELLS).unwrap_or(0)],
        }
    }

    fn slot(&mut self, cell: IVec2) -> Option<&mut Option<ResourceKind>> {
        let inside = cell.cmpge(IVec2::ZERO).all() && cell.cmplt(IVec2::splat(MAP_CELLS)).all();
        let index = usize::try_from(cell.y * MAP_CELLS + cell.x).ok()?;
        if inside {
            self.cells.get_mut(index)
        } else {
            None
        }
    }

    fn get(&self, cell: IVec2) -> Option<ResourceKind> {
        let inside = cell.cmpge(IVec2::ZERO).all() && cell.cmplt(IVec2::splat(MAP_CELLS)).all();
        let index = usize::try_from(cell.y * MAP_CELLS + cell.x).ok()?;
        if inside {
            self.cells.get(index).copied().flatten()
        } else {
            None
        }
    }

    /// Fills a ragged patch round `middle` (model X/Y, metres) with `kind`, keeping `density` of
    /// its cells. Cells already taken stay as they are.
    fn patch(
        &mut self,
        middle: Vec2,
        radius_m: f32,
        kind: ResourceKind,
        density: f32,
        outline: &Perlin,
        rng: &mut SplitMix64,
    ) {
        let centre = cell_at(middle);
        let span = Vec2::splat(radius_m * (1.0 + RAGGEDNESS))
            .ceil()
            .as_ivec2()
            .x;
        for y in -span..=span {
            for x in -span..=span {
                let cell = centre + IVec2::new(x, y);
                let point = model_point(cell);
                let bump = outline.at(point * 0.55) * RAGGEDNESS;
                let keep = point.distance(middle) / radius_m + bump < 1.0 && rng.unit() < density;
                if keep && let Some(slot @ None) = self.slot(cell) {
                    *slot = Some(kind);
                }
            }
        }
    }

    fn near_ore(&self, cell: IVec2) -> bool {
        let reach = ORE_BREATHING_CELLS;
        (-reach..=reach).any(|y| {
            (-reach..=reach).any(|x| {
                self.get(cell + IVec2::new(x, y))
                    .is_some_and(|kind| kind != ResourceKind::Wood)
            })
        })
    }
}

/// The middle of `cell`, in metres along the models' X/Y axes from the building's centre.
fn model_point(cell: IVec2) -> Vec2 {
    cell.as_vec2() + Vec2::splat(0.5 - MAP_HALF_M)
}

/// The cell a model X/Y point lies in.
fn cell_at(point: Vec2) -> IVec2 {
    (point + Vec2::splat(MAP_HALF_M)).floor().as_ivec2()
}

/// Where every tree and ore node of the run seeded `seed` stands.
pub(crate) fn generate(seed: u64) -> Vec<Deposit> {
    let mut rng = SplitMix64::new(seed);
    let woods = Perlin::new(&mut rng);
    let outline = Perlin::new(&mut rng);
    let mut layout = Layout::new();

    let wood_angle = rng.unit() * TAU;
    let stone_angle = wood_angle + PI * (0.6 + 0.8 * rng.unit());
    let woodline = Vec2::from_angle(wood_angle) * WOODLINE_DISTANCE_M;
    let stone = Vec2::from_angle(stone_angle) * STARTING_STONE_DISTANCE_M;
    layout.patch(
        stone,
        STARTING_STONE_RADIUS_M,
        ResourceKind::Stone,
        1.0,
        &outline,
        &mut rng,
    );
    layout.patch(
        woodline,
        WOODLINE_RADIUS_M,
        ResourceKind::Wood,
        CORE_DENSITY,
        &outline,
        &mut rng,
    );

    let mut middles = vec![woodline, stone];
    for vein in &VEINS {
        let mut placed = 0;
        for _ in 0..vein.count * 40 {
            if placed == vein.count {
                break;
            }
            let span = MAP_HALF_M - EDGE_M;
            let middle = Vec2::new(rng.unit() * 2.0 - 1.0, rng.unit() * 2.0 - 1.0) * span;
            let crowded = middles.iter().any(|m| m.distance(middle) < VEIN_SPACING_M);
            if middle.length() < vein.nearest_m || crowded {
                continue;
            }
            layout.patch(middle, vein.radius_m, vein.kind, 1.0, &outline, &mut rng);
            middles.push(middle);
            placed += 1;
        }
    }

    for y in 0..MAP_CELLS {
        for x in 0..MAP_CELLS {
            let cell = IVec2::new(x, y);
            let point = model_point(cell);
            let open = point.length() >= CLEARING_M
                && point.abs().max_element() < MAP_HALF_M - EDGE_M
                && layout.get(cell).is_none()
                && !layout.near_ore(cell);
            if !open {
                continue;
            }
            let wildness = woods.fbm(point / FOREST_SCALE_M, FOREST_OCTAVES);
            let density = if wildness > FOREST_EDGE {
                let depth = ((wildness - FOREST_EDGE) / (FOREST_CORE - FOREST_EDGE)).min(1.0);
                EDGE_DENSITY + (CORE_DENSITY - EDGE_DENSITY) * depth
            } else {
                STRAY_TREE_CHANCE
            };
            if rng.unit() < density
                && let Some(slot) = layout.slot(cell)
            {
                *slot = Some(ResourceKind::Wood);
            }
        }
    }

    let mut deposits = Vec::new();
    for y in 0..MAP_CELLS {
        for x in 0..MAP_CELLS {
            let cell = IVec2::new(x, y);
            if let Some(kind) = layout.get(cell) {
                deposits.push(Deposit { cell, kind });
            }
        }
    }
    deposits
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use bevy::prelude::*;

    use super::{CLEARING_M, Deposit, SplitMix64, generate, model_point};
    use crate::economy::ResourceKind;
    use crate::nav::MAP_CELLS;

    const SEEDS: [u64; 4] = [1, 42, 0xDEAD_BEEF, 7_777_777];

    fn count(deposits: &[Deposit], kind: ResourceKind) -> usize {
        deposits.iter().filter(|d| d.kind == kind).count()
    }

    fn within(deposits: &[Deposit], kind: ResourceKind, metres: f32) -> usize {
        deposits
            .iter()
            .filter(|d| d.kind == kind && model_point(d.cell).length() < metres)
            .count()
    }

    #[test]
    fn the_same_seed_lays_out_the_same_map() {
        assert_eq!(generate(9), generate(9));
        assert_ne!(generate(9), generate(10));
    }

    #[test]
    fn random_numbers_cover_the_unit_range() {
        let mut rng = SplitMix64::new(3);
        let draws: Vec<f32> = (0..1000).map(|_| rng.unit()).collect();
        assert!(draws.iter().all(|&d| (0.0..1.0).contains(&d)));
        let mean = draws.iter().sum::<f32>() / 1000.0;
        assert!((mean - 0.5).abs() < 0.05, "mean {mean}");
    }

    #[test]
    fn the_building_stands_in_a_clearing() {
        for seed in SEEDS {
            let deposits = generate(seed);
            assert!(
                deposits
                    .iter()
                    .all(|d| model_point(d.cell).length() >= CLEARING_M - 1.5),
                "seed {seed}"
            );
        }
    }

    #[test]
    fn every_run_starts_with_wood_and_stone_close_by() {
        for seed in SEEDS {
            let deposits = generate(seed);
            let trees = within(&deposits, ResourceKind::Wood, 24.0);
            let stone = within(&deposits, ResourceKind::Stone, 18.0);
            assert!(trees >= 25, "seed {seed}: {trees} trees nearby");
            assert!(stone >= 5, "seed {seed}: {stone} stone nearby");
        }
    }

    #[test]
    fn every_ore_is_on_the_map_and_gold_is_the_rarest() {
        for seed in SEEDS {
            let deposits = generate(seed);
            let gold = count(&deposits, ResourceKind::Gold);
            for kind in [
                ResourceKind::Stone,
                ResourceKind::Coal,
                ResourceKind::Copper,
                ResourceKind::Iron,
            ] {
                assert!(count(&deposits, kind) > gold, "seed {seed}: {kind:?}");
            }
            assert!(gold > 0, "seed {seed}");
            assert_eq!(
                within(&deposits, ResourceKind::Gold, 50.0),
                0,
                "seed {seed}"
            );
        }
    }

    #[test]
    fn woods_cover_part_of_the_map_not_all_of_it() {
        for seed in SEEDS {
            let deposits = generate(seed);
            let cells = usize::try_from(MAP_CELLS * MAP_CELLS).unwrap_or(1);
            let share = count(&deposits, ResourceKind::Wood) * 100 / cells;
            assert!(
                (6..=20).contains(&share),
                "seed {seed}: trees on {share}% of cells"
            );
        }
    }

    #[test]
    fn every_ore_node_can_be_walked_up_to() {
        for seed in SEEDS {
            let deposits = generate(seed);
            let taken: HashSet<IVec2> = deposits.iter().map(|d| d.cell).collect();
            for ore in deposits.iter().filter(|d| d.kind != ResourceKind::Wood) {
                // Somewhere within two cells, out of the vein and its ring of open ground.
                let open = (-3..=3)
                    .any(|y| (-3..=3).any(|x| !taken.contains(&(ore.cell + IVec2::new(x, y)))));
                assert!(open, "seed {seed}: {ore:?} is buried");
                assert!(
                    deposits
                        .iter()
                        .filter(|d| d.kind == ResourceKind::Wood)
                        .all(|tree| (tree.cell - ore.cell).abs().max_element() > 2),
                    "seed {seed}: a tree grows against {ore:?}"
                );
            }
        }
    }
}
