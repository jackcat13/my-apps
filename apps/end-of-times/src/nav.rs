//! Walking around what stands on the map. The map is a grid of one-metre cells laid out along the
//! models' X/Y axes (the Town center's walls), so a cell is a diamond on screen and a building's
//! square base covers whole cells. Trees, ore nodes and the Town center block the cells they
//! stand on; units walk round them. Farms are flat, so they block nothing: units walk over them.
//!
//! What the player puts up can also be a **barrier** to monsters ([`NavGrid::raise`]): ground they
//! can only cross by breaking what stands there. A barrier counts as a detour of a given length,
//! so monsters walk round one when there is a shorter way and break through when there is not.
//! Palisades are barriers the player's own units walk through; camps and barracks stop both.
//!
//! Two ways to get somewhere:
//! - **Monsters** all want the same place, the Town center, so one [`FlowField`] holds every
//!   cell's walking distance to it. A monster steps toward its lowest neighbour, looking a few cells
//!   ahead so it walks straight lines rather than a staircase.
//! - **Villagers** each want somewhere different, so each order runs an A* search
//!   ([`find_path`]) and then pulls the path tight into a few straight legs.
//!
//! Moving between cells costs 10 straight and 14 diagonally (√2 ≈ 1.4), and a diagonal step may
//! not cut the corner of a blocked cell.

use core::cmp::Reverse;
use core::f32::consts::FRAC_1_SQRT_2;
use std::collections::{BinaryHeap, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};

use bevy::prelude::*;

use crate::run::BUILDING_FOOTPRINT_HALF_M;

/// The map is a square of this many cells each way, centred on the Town center.
pub(crate) const MAP_CELLS: i32 = 384;
/// Half the map's width, in metres (one cell is one metre).
pub(crate) const MAP_HALF_M: f32 = 192.0;

pub(crate) const STRAIGHT: u32 = 10;
const DIAGONAL: u32 = 14;
/// Unreachable, in a [`FlowField`].
const FAR: u32 = u32::MAX;
/// How many cells ahead a grunt looks along the flow for a straight line to walk.
const LOOKAHEAD: usize = 6;
/// Spacing of the samples [`NavGrid::clear_line`] checks, in metres: under half a cell, so a line
/// can't hop over a blocked cell's corner unseen.
const LINE_STEP_M: f32 = 0.25;
/// Longest leg a pulled-tight path keeps, in metres, so pulling stays cheap on long paths.
const MAX_LEG_M: f32 = 24.0;
/// Most cells an A* search looks at before settling for the closest it got.
const SEARCH_LIMIT: usize = 30_000;
/// Most freed cells [`NavGrid`] remembers for the [`FlowField`] to catch up on. Past that, the
/// field is rebuilt from scratch instead.
const OPENED_LIMIT: usize = 4_096;

/// The 8 neighbours of a cell and what stepping to each costs.
const NEIGHBOURS: [(IVec2, u32); 8] = [
    (IVec2::new(1, 0), STRAIGHT),
    (IVec2::new(-1, 0), STRAIGHT),
    (IVec2::new(0, 1), STRAIGHT),
    (IVec2::new(0, -1), STRAIGHT),
    (IVec2::new(1, 1), DIAGONAL),
    (IVec2::new(1, -1), DIAGONAL),
    (IVec2::new(-1, 1), DIAGONAL),
    (IVec2::new(-1, -1), DIAGONAL),
];

/// A ground point (`u`, `v`) in the models' X/Y axes. The rotation is its own inverse, so this
/// also turns model X/Y back into ground `u`/`v`.
pub(crate) fn rotate(point: Vec2) -> Vec2 {
    Vec2::new(point.x + point.y, point.x - point.y) * FRAC_1_SQRT_2
}

/// The cell a ground point (`u`, `v`, in metres) lies in. Off the map is a cell too, just not one
/// [`NavGrid`] holds.
pub(crate) fn cell_of(ground: Vec2) -> IVec2 {
    (rotate(ground) + Vec2::splat(MAP_HALF_M))
        .floor()
        .as_ivec2()
}

/// The ground point (`u`, `v`, in metres) at the centre of `cell`.
pub(crate) fn cell_centre(cell: IVec2) -> Vec2 {
    rotate(cell.as_vec2() + Vec2::splat(0.5 - MAP_HALF_M))
}

/// The cells something stands on: a rectangle of whole cells, both corners included.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Footprint {
    pub(crate) min: IVec2,
    pub(crate) max: IVec2,
}

impl Footprint {
    pub(crate) const fn cell(cell: IVec2) -> Self {
        Self {
            min: cell,
            max: cell,
        }
    }

    /// `size` × `size` cells from `min`.
    pub(crate) fn square(min: IVec2, size: i32) -> Self {
        Self {
            min,
            max: min + IVec2::splat(size - 1),
        }
    }

    /// The cells covering a square base `half` metres from the map's centre each way.
    pub(crate) fn centred(half: f32) -> Self {
        Self {
            min: Vec2::splat(MAP_HALF_M - half).floor().as_ivec2(),
            max: Vec2::splat(MAP_HALF_M + half).floor().as_ivec2(),
        }
    }

    pub(crate) fn contains(self, cell: IVec2) -> bool {
        cell.cmpge(self.min).all() && cell.cmple(self.max).all()
    }

    /// Whether `cell` is right beside this footprint (diagonally included) without being on it:
    /// where a unit stands to work at it.
    pub(crate) fn touches(self, cell: IVec2) -> bool {
        let grown = Self {
            min: self.min - IVec2::ONE,
            max: self.max + IVec2::ONE,
        };
        grown.contains(cell) && !self.contains(cell)
    }

    pub(crate) fn overlaps(self, other: Self) -> bool {
        self.min.cmple(other.max).all() && other.min.cmple(self.max).all()
    }

    /// The cells round the footprint that [`Self::touches`].
    pub(crate) fn ring(self) -> impl Iterator<Item = IVec2> {
        Self {
            min: self.min - IVec2::ONE,
            max: self.max + IVec2::ONE,
        }
        .cells()
        .filter(move |&cell| self.touches(cell))
    }

    pub(crate) fn cells(self) -> impl Iterator<Item = IVec2> {
        (self.min.y..=self.max.y)
            .flat_map(move |y| (self.min.x..=self.max.x).map(move |x| IVec2::new(x, y)))
    }

    /// The point of the footprint nearest to `ground`: `ground` itself when on it.
    pub(crate) fn nearest_point(self, ground: Vec2) -> Vec2 {
        let half = Vec2::splat(MAP_HALF_M);
        let on_map = rotate(ground);
        let low = self.min.as_vec2() - half;
        let high = (self.max + IVec2::ONE).as_vec2() - half;
        rotate(on_map.clamp(low, high))
    }

    /// The ground point at the middle of the footprint.
    pub(crate) fn centre(self) -> Vec2 {
        rotate((self.min + self.max + IVec2::ONE).as_vec2() * 0.5 - Vec2::splat(MAP_HALF_M))
    }

    /// The footprint's outer corners as ground points (`u`, `v`), in order round it: the
    /// diamond it covers on screen.
    pub(crate) fn corners(self) -> [Vec2; 4] {
        let low = self.min.as_vec2() - Vec2::splat(MAP_HALF_M);
        let high = (self.max + IVec2::ONE).as_vec2() - Vec2::splat(MAP_HALF_M);
        [
            Vec2::new(low.x, low.y),
            Vec2::new(high.x, low.y),
            Vec2::new(high.x, high.y),
            Vec2::new(low.x, high.y),
        ]
        .map(rotate)
    }

    /// The cheapest a walk from `cell` to the nearest cell of this footprint could possibly cost.
    fn estimate_from(self, cell: IVec2) -> u32 {
        let gap = (self.min - cell).max(cell - self.max).max(IVec2::ZERO);
        octile(gap)
    }
}

/// Who is walking: a palisade lets the player's own units through and stops monsters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Side {
    #[default]
    Own,
    Monsters,
}

/// The Town center's base.
pub(crate) fn building_footprint() -> Footprint {
    Footprint::centred(BUILDING_FOOTPRINT_HALF_M)
}

/// What it costs to cross `gap` cells with no obstacle in the way.
fn octile(gap: IVec2) -> u32 {
    let gap = gap.abs();
    let (short, long) = (gap.min_element(), gap.max_element());
    let (short, long) = (
        u32::try_from(short).unwrap_or(0),
        u32::try_from(long).unwrap_or(0),
    );
    DIAGONAL * short + STRAIGHT * (long - short)
}

/// Which cells something stands on. A cell can hold more than one thing for a moment (a farm laid
/// over a villager's last tree stump is refused, but counting keeps unblocking honest), so each
/// keeps a count. Every change bumps the grid's version, which tells the [`FlowField`] to catch
/// up.
///
/// Catching up is cheap when cells only came free (a tree felled, a node mined out): the grid
/// remembers which, and the field lowers the distances round them. A cell that got blocked can
/// lengthen walks anywhere behind it, so the field rebuilds from scratch then.
#[derive(Resource, Debug, Clone)]
pub(crate) struct NavGrid {
    blocked: Vec<u8>,
    /// For each cell, how much longer a way through it is to a monster, which has to break what
    /// stands there first. 0 where there is nothing to break.
    barriers: Vec<u32>,
    /// Tells this grid from every other one made, whose versions count up from the same start.
    id: u64,
    version: u64,
    /// A [`FlowField`] older than this version has to be rebuilt from scratch.
    rebuild_from: u64,
    /// Cells that came free since `rebuild_from`, each with the version that freed it, oldest
    /// first.
    opened: Vec<(u64, IVec2)>,
}

impl Default for NavGrid {
    fn default() -> Self {
        /// The id the next grid gets.
        static NEXT_ID: AtomicU64 = AtomicU64::new(0);
        let cells = usize::try_from(MAP_CELLS * MAP_CELLS).unwrap_or(0);
        Self {
            blocked: vec![0; cells],
            barriers: vec![0; cells],
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            version: 0,
            rebuild_from: 0,
            opened: Vec::new(),
        }
    }
}

impl NavGrid {
    fn index(cell: IVec2) -> Option<usize> {
        let inside = cell.cmpge(IVec2::ZERO).all() && cell.cmplt(IVec2::splat(MAP_CELLS)).all();
        if !inside {
            return None;
        }
        usize::try_from(cell.y * MAP_CELLS + cell.x).ok()
    }

    fn cell_at(index: usize) -> IVec2 {
        let index = i32::try_from(index).unwrap_or(0);
        IVec2::new(index % MAP_CELLS, index / MAP_CELLS)
    }

    /// On the map and with nothing standing on it.
    pub(crate) fn is_free(&self, cell: IVec2) -> bool {
        Self::index(cell).and_then(|i| self.blocked.get(i)) == Some(&0)
    }

    /// How much longer it makes a monster's way to go through `cell`: 0 on open ground, `None`
    /// where it can neither walk nor break through.
    fn toll(&self, cell: IVec2) -> Option<u32> {
        let index = Self::index(cell)?;
        match (self.barriers.get(index)?, self.blocked.get(index)?) {
            (0, 0) => Some(0),
            (0, _) => None,
            (&barrier, _) => Some(barrier),
        }
    }

    /// Whether `side` can walk onto `cell` as things stand.
    pub(crate) fn is_open(&self, cell: IVec2, side: Side) -> bool {
        match side {
            Side::Own => self.is_free(cell),
            Side::Monsters => self.toll(cell) == Some(0),
        }
    }

    /// Every cell of `footprint` is on the map with nothing standing on it, so something can be
    /// put up there.
    pub(crate) fn fits(&self, footprint: Footprint) -> bool {
        footprint
            .cells()
            .all(|cell| self.is_free(cell) && self.toll(cell) == Some(0))
    }

    /// Puts up a barrier monsters have to break: going through one of its cells counts as `toll`
    /// more of a walk to them ([`STRAIGHT`] a metre). A `solid` one stops the player's own units
    /// as well.
    pub(crate) fn raise(&mut self, footprint: Footprint, toll: u32, solid: bool) {
        for index in footprint.cells().filter_map(Self::index) {
            if let Some(barrier) = self.barriers.get_mut(index) {
                *barrier = toll;
            }
        }
        if solid {
            self.block(footprint);
        }
        self.changed_everywhere();
    }

    /// Takes away a barrier put up by [`NavGrid::raise`].
    pub(crate) fn raze(&mut self, footprint: Footprint, solid: bool) {
        for index in footprint.cells().filter_map(Self::index) {
            if let Some(barrier) = self.barriers.get_mut(index) {
                *barrier = 0;
            }
        }
        if solid {
            self.unblock(footprint);
        } else {
            self.version += 1;
            let version = self.version;
            self.opened
                .extend(footprint.cells().map(|cell| (version, cell)));
        }
    }

    /// Frees every cell, for a new map. Unlike a fresh [`NavGrid::default`], the version keeps
    /// counting on, so a [`FlowField`] left over from the last map can never pass for current.
    pub(crate) fn clear(&mut self) {
        self.blocked.fill(0);
        self.barriers.fill(0);
        self.changed_everywhere();
    }

    pub(crate) fn block(&mut self, footprint: Footprint) {
        let mut closed = false;
        for cell in footprint.cells() {
            if let Some(count) = Self::index(cell).and_then(|i| self.blocked.get_mut(i)) {
                closed |= *count == 0;
                *count = count.saturating_add(1);
            }
        }
        if closed {
            self.changed_everywhere();
        } else {
            self.version += 1;
        }
    }

    pub(crate) fn unblock(&mut self, footprint: Footprint) {
        self.version += 1;
        for cell in footprint.cells() {
            if let Some(count) = Self::index(cell).and_then(|i| self.blocked.get_mut(i))
                && *count > 0
            {
                *count -= 1;
                if *count == 0 {
                    self.opened.push((self.version, cell));
                }
            }
        }
        if self.opened.len() > OPENED_LIMIT {
            self.changed_everywhere();
        }
    }

    /// Moves the version on past a change the [`FlowField`] can't catch up on cell by cell.
    fn changed_everywhere(&mut self) {
        self.version += 1;
        self.rebuild_from = self.version;
        self.opened.clear();
    }

    /// The cells that came free after `version`, if the grid still remembers them all: `None`
    /// when something since then needs a rebuild from scratch.
    fn opened_since(&self, version: u64) -> Option<impl Iterator<Item = IVec2> + '_> {
        if version < self.rebuild_from || version > self.version {
            return None;
        }
        let newer = self.opened.partition_point(|&(freed, _)| freed <= version);
        Some(self.opened.iter().skip(newer).map(|&(_, cell)| cell))
    }

    /// The neighbours of `cell` a monster can make for, and what each step costs without what is
    /// in the way: open ground as in [`NavGrid::steps`], and barriers, which are only gone into
    /// and out of straight on.
    fn monster_steps(&self, cell: IVec2) -> impl Iterator<Item = (IVec2, u32)> + '_ {
        let open = move |cell| self.is_open(cell, Side::Monsters);
        NEIGHBOURS.into_iter().filter_map(move |(offset, cost)| {
            let next = cell + offset;
            let passable = if offset.x == 0 || offset.y == 0 {
                self.toll(next).is_some()
            } else {
                open(cell)
                    && open(next)
                    && open(cell + IVec2::new(offset.x, 0))
                    && open(cell + IVec2::new(0, offset.y))
            };
            passable.then_some((next, cost))
        })
    }

    /// The neighbours of `cell` one of the player's units can step to, and what each step costs:
    /// free cells, and diagonals only where both cells beside the step are free too.
    fn steps(&self, cell: IVec2) -> impl Iterator<Item = (IVec2, u32)> + '_ {
        NEIGHBOURS.into_iter().filter_map(move |(offset, cost)| {
            let next = cell + offset;
            let corners_clear = offset.x == 0
                || offset.y == 0
                || (self.is_free(cell + IVec2::new(offset.x, 0))
                    && self.is_free(cell + IVec2::new(0, offset.y)));
            (self.is_free(next) && corners_clear).then_some((next, cost))
        })
    }

    /// Whether one of the player's units can walk straight from `from` to `to`
    /// ([`NavGrid::clear_line_for`]).
    pub(crate) fn clear_line(&self, from: Vec2, to: Vec2) -> bool {
        self.clear_line_for(Side::Own, from, to)
    }

    /// Whether `side` can walk straight from `from` to `to` without crossing a blocked cell. The
    /// cell `from` stands in doesn't count, so a unit caught on a cell that just got blocked can
    /// still walk out of it.
    pub(crate) fn clear_line_for(&self, side: Side, from: Vec2, to: Vec2) -> bool {
        let start = cell_of(from);
        let length = from.distance(to);
        let mut travelled = 0.0;
        while travelled < length {
            let cell = cell_of(from.lerp(to, travelled / length));
            if cell != start && !self.is_open(cell, side) {
                return false;
            }
            travelled += LINE_STEP_M;
        }
        let end = cell_of(to);
        end == start || self.is_open(end, side)
    }

    /// The free cell nearest `cell` (itself if it is free), searching rings out to `reach` cells.
    pub(crate) fn nearest_free(&self, cell: IVec2, reach: i32) -> Option<IVec2> {
        (0..=reach).find_map(|ring| {
            ring_cells(cell, ring)
                .filter(|&c| self.is_free(c))
                .min_by_key(|&c| (c - cell).length_squared())
        })
    }

    /// Up to `count` different free cells round `cell`, nearest first: where a group ordered to
    /// one spot spreads out.
    pub(crate) fn free_cells_around(&self, cell: IVec2, count: usize) -> Vec<IVec2> {
        let mut found = Vec::with_capacity(count);
        for ring in 0..=8 {
            let mut cells: Vec<IVec2> = ring_cells(cell, ring)
                .filter(|&c| self.is_free(c))
                .collect();
            cells.sort_by_key(|&c| (c - cell).length_squared());
            for c in cells {
                if found.len() == count {
                    return found;
                }
                found.push(c);
            }
        }
        found
    }
}

/// The cells exactly `ring` steps from `centre` (the square ring round it; `centre` itself for 0).
fn ring_cells(centre: IVec2, ring: i32) -> impl Iterator<Item = IVec2> {
    (-ring..=ring).flat_map(move |y| {
        (-ring..=ring).filter_map(move |x| {
            (x.abs() == ring || y.abs() == ring).then_some(centre + IVec2::new(x, y))
        })
    })
}

/// What a monster making for the Town center does next.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Way {
    /// Walk straight at that point.
    Walk(Vec2),
    /// Break what stands on that cell, right beside it.
    Break(IVec2),
}

/// Every cell's walking cost to the Town center, for monsters. Kept up to date with the
/// [`NavGrid`] as it changes.
#[derive(Resource, Debug, Default)]
pub(crate) struct FlowField {
    distance: Vec<u32>,
    /// The id of the grid the field was worked out on.
    grid: u64,
    /// That grid's version when the field was last brought up to date with it.
    version: Option<u64>,
}

impl FlowField {
    /// Brings the field up to date with `grid`: cell by cell when cells only came free since it
    /// was last brought up to date, from scratch otherwise.
    fn catch_up(&mut self, grid: &NavGrid, goal: Footprint) {
        if self.grid != grid.id {
            self.version = None;
        }
        if self.version == Some(grid.version) {
            return;
        }
        let opened = self.version.and_then(|version| grid.opened_since(version));
        match opened {
            Some(cells) => {
                for cell in cells {
                    self.open(grid, goal, cell);
                }
                self.version = Some(grid.version);
            }
            None => self.compute(grid, goal),
        }
    }

    /// Costs from every cell to the cells touching `goal`, by Dijkstra's algorithm.
    fn compute(&mut self, grid: &NavGrid, goal: Footprint) {
        self.distance.clear();
        self.distance.resize(grid.blocked.len(), FAR);
        let mut open = BinaryHeap::new();
        let ring = Footprint {
            min: goal.min - IVec2::ONE,
            max: goal.max + IVec2::ONE,
        };
        for cell in ring
            .cells()
            .filter(|&c| goal.touches(c) && grid.is_open(c, Side::Monsters))
        {
            if let Some(i) = NavGrid::index(cell) {
                self.distance[i] = 0;
                open.push(Reverse((0, i)));
            }
        }
        self.spread(grid, open);
        self.grid = grid.id;
        self.version = Some(grid.version);
    }

    /// Lowers distances after `cell` came free. Every step that opens up has an end within one
    /// cell of it: steps onto `cell` itself, and diagonal steps that no longer cut its corner. So
    /// each cell round it takes the best its neighbours now offer, and whatever got shorter
    /// spreads outward as in [`FlowField::compute`]. Nothing gets longer, so nothing else changes.
    fn open(&mut self, grid: &NavGrid, goal: Footprint, cell: IVec2) {
        let mut open = BinaryHeap::new();
        for y in -1..=1 {
            for x in -1..=1 {
                let near = cell + IVec2::new(x, y);
                let Some(i) = NavGrid::index(near).filter(|_| grid.toll(near).is_some()) else {
                    continue;
                };
                let best = if goal.touches(near) {
                    0
                } else {
                    grid.monster_steps(near)
                        .map(|(next, step)| self.through(grid, next).saturating_add(step))
                        .min()
                        .unwrap_or(FAR)
                };
                if best < self.distance[i] {
                    self.distance[i] = best;
                    open.push(Reverse((best, i)));
                }
            }
        }
        self.spread(grid, open);
    }

    /// Dijkstra's algorithm from the cells in `open`, whose distances are already set.
    fn spread(&mut self, grid: &NavGrid, mut open: BinaryHeap<Reverse<(u32, usize)>>) {
        while let Some(Reverse((cost, i))) = open.pop() {
            if cost > self.distance[i] {
                continue;
            }
            let cell = NavGrid::cell_at(i);
            // Whoever comes this way has to get through this cell first.
            let toll = grid.toll(cell).unwrap_or(0);
            for (next, step) in grid.monster_steps(cell) {
                let Some(j) = NavGrid::index(next) else {
                    continue;
                };
                let through = cost.saturating_add(step).saturating_add(toll);
                if through < self.distance[j] {
                    self.distance[j] = through;
                    open.push(Reverse((through, j)));
                }
            }
        }
    }

    fn distance(&self, cell: IVec2) -> u32 {
        NavGrid::index(cell)
            .and_then(|i| self.distance.get(i).copied())
            .unwrap_or(FAR)
    }

    /// The cost from `cell` on, counting what it takes to get into it.
    fn through(&self, grid: &NavGrid, cell: IVec2) -> u32 {
        self.distance(cell)
            .saturating_add(grid.toll(cell).unwrap_or(FAR))
    }

    /// The neighbour of `cell` one step nearer the goal, if any.
    fn downhill(&self, grid: &NavGrid, cell: IVec2) -> Option<IVec2> {
        let here = self.distance(cell);
        let candidates: Vec<IVec2> = if grid.toll(cell).is_some() {
            grid.monster_steps(cell).map(|(next, _)| next).collect()
        } else {
            // Standing on a blocked cell (spawned in a wood, or pushed there): any
            // free neighbour will do as a way out.
            NEIGHBOURS
                .iter()
                .map(|&(offset, _)| cell + offset)
                .filter(|&next| grid.is_open(next, Side::Monsters))
                .collect()
        };
        candidates
            .into_iter()
            .map(|next| (next, self.through(grid, next)))
            .filter(|&(_, distance)| distance < here)
            .min_by_key(|&(_, distance)| distance)
            .map(|(next, _)| next)
    }

    /// What a monster standing at `from` does next: walk to the furthest of the next few cells
    /// downhill it can reach in a straight line, or break the barrier right in front of it.
    /// `None` when no way leads to the building from there (or it is already beside it).
    pub(crate) fn way(&self, grid: &NavGrid, from: Vec2) -> Option<Way> {
        let mut cell = cell_of(from);
        let mut ahead = Vec::with_capacity(LOOKAHEAD);
        while ahead.len() < LOOKAHEAD {
            let Some(next) = self.downhill(grid, cell) else {
                break;
            };
            if !grid.is_open(next, Side::Monsters) {
                if ahead.is_empty() {
                    return Some(Way::Break(next));
                }
                break;
            }
            ahead.push(next);
            cell = next;
            if self.distance(next) == 0 {
                break;
            }
        }
        let first = *ahead.first()?;
        let target = ahead
            .iter()
            .rev()
            .map(|&c| cell_centre(c))
            .find(|&point| grid.clear_line_for(Side::Monsters, from, point))
            .unwrap_or_else(|| cell_centre(first));
        Some(Way::Walk(target))
    }
}

/// Brings the [`FlowField`] up to date after anything was placed on or cleared off the map.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
pub(crate) fn refresh_flow_field(grid: Res<NavGrid>, mut field: ResMut<FlowField>) {
    field.catch_up(&grid, building_footprint());
}

/// Where a villager's walk ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Goal {
    /// That cell, or the free cell nearest it.
    Cell(IVec2),
    /// Any free cell right beside the footprint: where a villager works a tree, a mine, a farm,
    /// or drops off at the Town center.
    Beside(Footprint),
}

impl Goal {
    fn reached(self, cell: IVec2) -> bool {
        match self {
            Self::Cell(goal) => cell == goal,
            Self::Beside(footprint) => footprint.touches(cell),
        }
    }

    fn estimate_from(self, cell: IVec2) -> u32 {
        match self {
            Self::Cell(goal) => octile(goal - cell),
            Self::Beside(footprint) => footprint.estimate_from(cell).saturating_sub(DIAGONAL),
        }
    }
}

/// A walk from `from` to `goal`, as the ground points to walk through in straight legs, the last
/// one where it ends. An empty path means `from` is there already. `None` if nothing on the map
/// can be reached. When the goal is too far to search out, the walk ends as close as it got.
pub(crate) fn find_path(grid: &NavGrid, from: Vec2, goal: Goal) -> Option<Vec<Vec2>> {
    let goal = match goal {
        Goal::Cell(cell) => Goal::Cell(grid.nearest_free(cell, 8)?),
        beside @ Goal::Beside(_) => beside,
    };
    let start = cell_of(from);
    if goal.reached(start) {
        return Some(Vec::new());
    }
    let mut cost: HashMap<IVec2, u32> = HashMap::from([(start, 0)]);
    let mut came_from: HashMap<IVec2, IVec2> = HashMap::new();
    let mut open = BinaryHeap::from([Reverse((
        goal.estimate_from(start),
        0_u32,
        start.to_array(),
    ))]);
    let mut closest = (goal.estimate_from(start), start);
    let mut searched = 0;
    let mut end = None;
    while let Some(Reverse((_, so_far, cell))) = open.pop() {
        let cell = IVec2::from_array(cell);
        if cost.get(&cell).is_some_and(|&best| so_far > best) {
            continue;
        }
        if goal.reached(cell) {
            end = Some(cell);
            break;
        }
        searched += 1;
        if searched > SEARCH_LIMIT {
            break;
        }
        // The start may be blocked (a villager spawned in a wood); stepping off it is allowed.
        for (next, step) in grid.steps(cell).chain(
            (!grid.is_free(cell))
                .then(|| NEIGHBOURS.into_iter().map(move |(o, c)| (cell + o, c)))
                .into_iter()
                .flatten()
                .filter(|&(next, _)| grid.is_free(next)),
        ) {
            let through = so_far + step;
            if cost.get(&next).is_some_and(|&best| best <= through) {
                continue;
            }
            cost.insert(next, through);
            came_from.insert(next, cell);
            let estimate = goal.estimate_from(next);
            if estimate < closest.0 {
                closest = (estimate, next);
            }
            open.push(Reverse((through + estimate, through, next.to_array())));
        }
    }
    let end = end.unwrap_or(closest.1);
    if end == start {
        return None;
    }
    let mut cells = vec![end];
    let mut at = end;
    while let Some(&previous) = came_from.get(&at) {
        if previous == start {
            break;
        }
        cells.push(previous);
        at = previous;
    }
    cells.reverse();
    Some(pull_tight(grid, from, &cells))
}

/// Straightens a cell-by-cell path into legs: from each corner, walk to the furthest cell still
/// in a clear straight line.
fn pull_tight(grid: &NavGrid, from: Vec2, cells: &[IVec2]) -> Vec<Vec2> {
    let mut legs = Vec::new();
    let mut anchor = from;
    let mut next = 0;
    while next < cells.len() {
        let mut reach = next;
        for (i, &cell) in cells.iter().enumerate().skip(next + 1) {
            let point = cell_centre(cell);
            if anchor.distance(point) > MAX_LEG_M || !grid.clear_line(anchor, point) {
                break;
            }
            reach = i;
        }
        anchor = cell_centre(cells[reach]);
        legs.push(anchor);
        next = reach + 1;
    }
    legs
}

#[cfg(test)]
mod tests {
    use bevy::prelude::*;

    use super::{
        FlowField, Footprint, Goal, MAP_CELLS, NavGrid, Side, Way, building_footprint, cell_centre,
        cell_of, find_path, rotate,
    };
    use crate::iso::square_distance;
    use crate::map::SplitMix64;
    use crate::run::BUILDING_FOOTPRINT_HALF_M;

    fn grid_with_building() -> NavGrid {
        let mut grid = NavGrid::default();
        grid.block(building_footprint());
        grid
    }

    fn walk_flow(field: &FlowField, grid: &NavGrid, mut at: Vec2) -> Vec2 {
        for _ in 0..400 {
            let Some(Way::Walk(next)) = field.way(grid, at) else {
                break;
            };
            at = next;
        }
        at
    }

    #[test]
    fn a_cell_centre_lies_in_its_own_cell() {
        for cell in [IVec2::ZERO, IVec2::new(191, 192), IVec2::new(383, 7)] {
            assert_eq!(cell_of(cell_centre(cell)), cell);
        }
        assert_eq!(cell_of(Vec2::ZERO), IVec2::splat(MAP_CELLS / 2));
    }

    #[test]
    fn rotating_twice_gives_back_the_point() {
        let point = Vec2::new(3.0, -7.5);
        assert!(rotate(rotate(point)).distance(point) < 1e-5);
    }

    #[test]
    fn the_building_covers_the_cells_under_its_base() {
        let base = building_footprint();
        for cell in base.cells() {
            let centre = square_distance(cell_centre(cell));
            assert!(centre < BUILDING_FOOTPRINT_HALF_M + 0.5, "{cell}");
        }
        assert_eq!(base.max - base.min, IVec2::splat(5));
        assert!(base.centre().length() < 1e-4);
    }

    #[test]
    fn touching_means_beside_but_not_on() {
        let tree = Footprint::cell(IVec2::new(10, 10));
        assert!(tree.touches(IVec2::new(11, 11)));
        assert!(tree.touches(IVec2::new(9, 10)));
        assert!(!tree.touches(IVec2::new(10, 10)));
        assert!(!tree.touches(IVec2::new(12, 10)));
    }

    #[test]
    fn grunts_follow_the_flow_to_the_building_round_a_wall() {
        let mut grid = grid_with_building();
        // A wall across the straight way in from +X, open at both ends.
        let wall = Footprint {
            min: IVec2::new(210, 170),
            max: IVec2::new(211, 214),
        };
        grid.block(wall);
        let mut field = FlowField::default();
        field.compute(&grid, building_footprint());

        let start = cell_centre(IVec2::new(230, 192));
        let end = walk_flow(&field, &grid, start);
        assert!(building_footprint().touches(cell_of(end)), "ended at {end}");
    }

    #[test]
    fn grunts_head_straight_across_open_ground() {
        let grid = grid_with_building();
        let mut field = FlowField::default();
        field.compute(&grid, building_footprint());

        let from = Vec2::new(-40.0, 10.0);
        let Some(Way::Walk(next)) = field.way(&grid, from) else {
            panic!("open ground leads in");
        };
        assert!(next.distance(from) > 4.0, "looked ahead to {next}");
        assert!(next.length() < from.length());
    }

    #[test]
    fn walled_in_ground_has_no_flow() {
        let mut grid = grid_with_building();
        let pen = Footprint {
            min: IVec2::new(300, 300),
            max: IVec2::new(304, 304),
        };
        for cell in pen
            .cells()
            .filter(|&c| c.x == 300 || c.x == 304 || c.y == 300 || c.y == 304)
        {
            grid.block(Footprint::cell(cell));
        }
        let mut field = FlowField::default();
        field.compute(&grid, building_footprint());
        assert_eq!(field.way(&grid, cell_centre(IVec2::new(302, 302))), None);
    }

    #[test]
    fn a_villager_walks_round_a_wood_to_the_tree_behind_it() {
        let mut grid = grid_with_building();
        let wood = Footprint {
            min: IVec2::new(200, 185),
            max: IVec2::new(204, 199),
        };
        grid.block(wood);
        let tree = Footprint::cell(IVec2::new(208, 192));
        grid.block(tree);
        let from = cell_centre(IVec2::new(198, 192));

        let path = find_path(&grid, from, Goal::Beside(tree)).expect("the tree can be reached");
        let end = *path.last().expect("a walk");
        assert!(tree.touches(cell_of(end)));
        let mut at = from;
        for &leg in &path {
            assert!(
                grid.clear_line(at, leg),
                "leg {at} -> {leg} crosses the wood"
            );
            at = leg;
        }
    }

    #[test]
    fn standing_beside_the_goal_needs_no_walk() {
        let grid = grid_with_building();
        let beside = cell_centre(building_footprint().max + IVec2::ONE);
        assert_eq!(
            find_path(&grid, beside, Goal::Beside(building_footprint())),
            Some(Vec::new())
        );
    }

    #[test]
    fn a_walk_to_a_blocked_cell_ends_next_to_it() {
        let mut grid = grid_with_building();
        let rock = IVec2::new(220, 220);
        grid.block(Footprint::cell(rock));
        let path =
            find_path(&grid, Vec2::ZERO + Vec2::new(0.0, 6.0), Goal::Cell(rock)).expect("a walk");
        let end = cell_of(*path.last().expect("a leg"));
        assert!(Footprint::cell(rock).touches(end));
    }

    #[test]
    fn a_group_spreads_over_different_cells() {
        let grid = grid_with_building();
        let cells = grid.free_cells_around(IVec2::new(250, 250), 5);
        assert_eq!(cells.len(), 5);
        assert_eq!(cells.first(), Some(&IVec2::new(250, 250)));
        for (i, a) in cells.iter().enumerate() {
            assert!(cells.iter().skip(i + 1).all(|b| a != b));
        }
    }

    #[test]
    fn unblocking_frees_the_cells_and_moves_the_version_on() {
        let mut grid = NavGrid::default();
        let farm = Footprint::square(IVec2::new(50, 50), 3);
        grid.block(farm);
        let blocked = grid.version;
        assert!(!grid.fits(farm));
        grid.unblock(farm);
        assert!(grid.fits(farm));
        assert_ne!(grid.version, blocked);
    }

    /// A field kept up to date cell by cell, beside one rebuilt from scratch: they must agree.
    fn assert_caught_up(field: &mut FlowField, grid: &NavGrid) {
        field.catch_up(grid, building_footprint());
        let mut rebuilt = FlowField::default();
        rebuilt.compute(grid, building_footprint());
        assert_eq!(field.version, Some(grid.version));
        assert!(
            field.distance == rebuilt.distance,
            "the field drifted from a rebuild"
        );
    }

    #[test]
    fn felling_trees_updates_the_flow_as_a_rebuild_would() {
        let mut grid = grid_with_building();
        // A thick wood round the building, with every gap shape a felled tree can leave: dense
        // enough that a tree is often the one corner a diagonal step was cutting.
        let mut rng = SplitMix64::new(11);
        let mut wood: Vec<IVec2> = (150..235)
            .flat_map(|x| (150..235).map(move |y| IVec2::new(x, y)))
            .filter(|&cell| grid.is_free(cell) && !building_footprint().touches(cell))
            .filter(|_| rng.unit() < 0.45)
            .collect();
        for &tree in &wood {
            grid.block(Footprint::cell(tree));
        }
        let mut field = FlowField::default();
        assert_caught_up(&mut field, &grid);

        // Felled in a random order, a few between each check.
        for i in (1..wood.len()).rev() {
            let j = usize::try_from(rng.next_u64() % (i as u64 + 1)).unwrap_or(0);
            wood.swap(i, j);
        }
        for felled in wood.chunks(7).take(40) {
            for &tree in felled {
                grid.unblock(Footprint::cell(tree));
            }
            assert_caught_up(&mut field, &grid);
        }

        // A farm laid over a stump: the cell is only free once both are gone.
        let stump = Footprint::cell(wood[300]);
        grid.block(stump);
        assert_caught_up(&mut field, &grid);
        grid.unblock(stump);
        assert_caught_up(&mut field, &grid);
        grid.unblock(stump);
        assert_caught_up(&mut field, &grid);
    }

    #[test]
    fn a_new_map_never_passes_for_the_last_one() {
        let mut grid = grid_with_building();
        let mut field = FlowField::default();
        field.catch_up(&grid, building_footprint());

        grid.clear();
        grid.block(Footprint::square(IVec2::new(100, 100), 40));
        assert_caught_up(&mut field, &grid);
    }

    #[test]
    fn a_grid_put_in_another_ones_place_never_passes_for_it() {
        let first = grid_with_building();
        let mut field = FlowField::default();
        field.catch_up(&first, building_footprint());

        let mut second = NavGrid::default();
        second.block(Footprint::square(IVec2::new(100, 100), 40));
        assert_eq!(second.version, first.version);
        assert_caught_up(&mut field, &second);
    }

    /// A wall across the way in along +X, `half` cells to either side of it, that monsters can
    /// break through.
    fn walled_off(half: i32) -> (NavGrid, Footprint) {
        let mut grid = grid_with_building();
        let wall = Footprint {
            min: IVec2::new(205, 192 - half),
            max: IVec2::new(205, 192 + half),
        };
        grid.raise(wall, 15 * super::STRAIGHT, false);
        (grid, wall)
    }

    /// Follows the flow in from beyond the wall, to the cell it breaks through, if any.
    fn breaks_at(grid: &NavGrid) -> Option<IVec2> {
        let mut field = FlowField::default();
        field.compute(grid, building_footprint());
        let mut at = cell_centre(IVec2::new(215, 192));
        for _ in 0..400 {
            match field.way(grid, at)? {
                Way::Walk(next) => at = next,
                Way::Break(cell) => return Some(cell),
            }
        }
        None
    }

    #[test]
    fn monsters_walk_round_a_short_wall_and_break_through_a_long_one() {
        let (short, _) = walled_off(5);
        assert_eq!(breaks_at(&short), None);
        let (long, wall) = walled_off(40);
        let cell = breaks_at(&long).expect("going round is too long");
        assert!(wall.contains(cell));
    }

    #[test]
    fn a_fallen_section_lets_monsters_through() {
        let (mut grid, _) = walled_off(40);
        grid.raze(Footprint::cell(IVec2::new(205, 192)), false);
        assert_eq!(breaks_at(&grid), None);
    }

    #[test]
    fn the_players_units_walk_through_a_palisade_and_round_a_camp() {
        let (mut grid, wall) = walled_off(40);
        let (inside, outside) = (IVec2::new(202, 192), IVec2::new(208, 192));
        let (from, to) = (cell_centre(inside), cell_centre(outside));
        assert!(grid.clear_line_for(Side::Own, from, to));
        assert!(!grid.clear_line_for(Side::Monsters, from, to));
        grid.raze(wall, false);
        grid.raise(wall, 15 * super::STRAIGHT, true);
        assert!(!grid.clear_line_for(Side::Own, from, to));
        grid.raze(wall, true);
        assert!(grid.clear_line_for(Side::Monsters, from, to));
    }
}
