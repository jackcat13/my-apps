//! Keeps units from standing in one another: every unit and monster has a round [`Body`], and
//! after everything has moved each frame, [`separate_bodies`] pushes apart any two that overlap.
//!
//! A push never shoves a unit onto a blocked cell of the [`NavGrid`] (a tree, an ore heap, the
//! base of a building) nor against the Town center's walls. An [`Anchored`] unit (a monster
//! striking the wall) holds its ground against the others, which give way round it instead.
//! Units move first and are pushed apart after, so one walking into a crowd stops at its edge;
//! [`Body::crowded`] tells its walker that it is being held back.
//!
//! Pushing is the last resort. Walkers look ahead first: [`separate_bodies`] also records in the
//! [`Crowd`] where every body stands and how fast it is going, and [`Crowd::steer`] turns a
//! walker aside from anyone it would run into within the next second, so it walks round them
//! instead of sliding along them.

use std::collections::HashMap;

use bevy::prelude::*;

use crate::iso::{GroundPosition, square_distance};
use crate::nav::{NavGrid, Side, cell_centre, cell_of};
use crate::run::BUILDING_FOOTPRINT_HALF_M;

/// How many times a frame overlaps are worked out and pushed apart: one push can shove a unit
/// into a third, so a crowd takes a few rounds to settle.
const PASSES: usize = 4;
/// How far a unit pushed off an [`Anchored`] one also steps aside, as a share of the push: enough
/// that a file of grunts walking at the same spot on the wall fans out round it instead of
/// queueing straight behind the first. Always the same way round, so a file keeps to one side.
const SIDESTEP: f32 = 0.5;
/// The side of the buckets bodies are sorted into to find their neighbours, in metres: at least
/// the widest two bodies side by side, so any overlap is with a body in the same or a
/// neighbouring bucket.
const BUCKET_M: f32 = 2.5;
/// Overlaps thinner than this, in metres, are left alone: float noise, not a crowd.
const SLOP_M: f32 = 1e-4;
/// How far ahead a walker looks for others to walk round, in seconds.
const LOOK_AHEAD_S: f32 = 1.0;
/// How far round a walker looks, in metres, and the side of the [`Crowd`]'s buckets: a second's
/// walk for the quickest unit plus its own body's and a boss's worth.
const LOOK_M: f32 = 3.5;
/// The headings a walker weighs, as turns away from the one it wants, in radians: every 20° out to
/// 100° either way. For each angle the turn to the left comes before the one to the right, so on a
/// tie two units meeting head-on both turn the same way and pass each other.
const HEADINGS: [f32; 11] = [
    0.0, 0.35, -0.35, 0.7, -0.7, 1.05, -1.05, 1.4, -1.4, 1.75, -1.75,
];
/// How much a walker minds running into someone, in metres: the cost of a heading is how far its
/// velocity is from the one wanted (m/s), plus this over the time to the first collision on it.
const AVOIDANCE_M: f32 = 1.0;
/// Collisions sooner than this, in seconds, all count as this soon, so the cost stays finite.
const SOONEST_S: f32 = 0.05;
/// Slower than this, in metres a second, a body counts as standing still where it is.
const STILL_M_S: f32 = 0.1;
/// How far past its own edge a walker checks the ground is clear before turning aside, in metres:
/// with its 0.3 m body or more, far enough to reach out of a one-metre cell whichever way it looks
/// (0.71 m from the centre to a corner).
const PROBE_M: f32 = 0.5;

/// The round space a unit takes up on the ground. `pub(crate)` so units can be given one where
/// they are spawned.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub(crate) struct Body {
    /// In metres.
    pub(crate) radius: f32,
    /// Overlapped another body this frame and was pushed (or pushed it) apart: something stands
    /// where this unit is trying to be.
    pub(crate) crowded: bool,
    /// Whose way it walks: a push never carries a monster through a palisade.
    pub(crate) side: Side,
}

impl Body {
    /// A body of `radius` metres, not yet in anyone's way.
    pub(crate) const fn new(radius: f32) -> Self {
        Self {
            radius,
            crowded: false,
            side: Side::Own,
        }
    }

    pub(crate) const fn monster(radius: f32) -> Self {
        Self {
            radius,
            crowded: false,
            side: Side::Monsters,
        }
    }
}

/// A unit others cannot push: they move round it. Another anchored unit still can, so two never
/// end up stuck inside each other.
#[derive(Component, Debug, Clone, Copy, Default)]
pub(crate) struct Anchored;

/// Where every body stood at the end of the last frame and how fast it was going, sorted into
/// [`LOOK_M`]-wide buckets, for walkers to look ahead with ([`Crowd::steer`]).
#[derive(Resource, Debug, Default)]
pub(crate) struct Crowd {
    buckets: HashMap<IVec2, Vec<Seen>>,
    at: HashMap<Entity, Vec2>,
}

/// One body as the [`Crowd`] last saw it.
#[derive(Debug, Clone, Copy)]
struct Seen {
    entity: Entity,
    at: Vec2,
    radius: f32,
    /// In metres a second; nothing for an [`Anchored`] body, which holds its place.
    velocity: Vec2,
}

/// A unit about to walk, as [`Crowd::steer`] sees it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Walker {
    pub(crate) entity: Entity,
    pub(crate) at: Vec2,
    pub(crate) radius: f32,
    /// Its walking pace, in metres a second.
    pub(crate) speed: f32,
    pub(crate) side: Side,
}

impl Crowd {
    /// Records where `bodies` (entity, position, radius, anchored) stand now, `dt` seconds after
    /// the last record, working out how fast each has been going.
    fn record(&mut self, dt: f32, bodies: impl Iterator<Item = (Entity, Vec2, f32, bool)>) {
        let mut buckets: HashMap<IVec2, Vec<Seen>> = HashMap::new();
        let mut at = HashMap::new();
        for (entity, now, radius, anchored) in bodies {
            let velocity = match self.at.get(&entity) {
                Some(&before) if dt > 0.0 && !anchored => (now - before) / dt,
                _ => Vec2::ZERO,
            };
            buckets.entry(bucket_of(now)).or_default().push(Seen {
                entity,
                at: now,
                radius,
                velocity,
            });
            at.insert(entity, now);
        }
        self.buckets = buckets;
        self.at = at;
    }

    /// The way `walker` should walk to make for `toward` (a unit vector) without running into
    /// anyone in the next [`LOOK_AHEAD_S`]: `toward` itself when the way is clear, else the
    /// heading among [`HEADINGS`] that strays least for the trouble it saves. It never turns
    /// aside onto blocked ground or in against the building's walls; with nowhere better to go it
    /// keeps to `toward` and lets [`separate_bodies`] sort it out.
    pub(crate) fn steer(&self, grid: &NavGrid, walker: Walker, toward: Vec2) -> Vec2 {
        let others: Vec<Seen> = self.near(walker);
        if others.is_empty() {
            return toward;
        }
        let wanted = toward * walker.speed;
        let mut best = (f32::INFINITY, toward);
        for angle in HEADINGS {
            let heading = Vec2::from_angle(angle).rotate(toward);
            let probe = walker.at + heading * (walker.radius + PROBE_M);
            if angle != 0.0 && !can_stand(grid, walker.side, walker.at, probe, walker.radius) {
                continue;
            }
            let velocity = heading * walker.speed;
            let soonest = others
                .iter()
                .map(|other| time_to_collision(walker, velocity, other))
                .fold(f32::INFINITY, f32::min);
            let cost = velocity.distance(wanted)
                + AVOIDANCE_M * (1.0 / soonest.max(SOONEST_S) - 1.0 / LOOK_AHEAD_S).max(0.0);
            if cost < best.0 {
                best = (cost, heading);
            }
        }
        best.1
    }

    /// Whether a body other than `except` stands still on `cell`, so that it is no place to go and
    /// stand.
    pub(crate) fn taken(&self, cell: IVec2, except: Entity) -> bool {
        let home = bucket_of(cell_centre(cell));
        (-1..=1)
            .flat_map(|dx| (-1..=1).map(move |dy| home + IVec2::new(dx, dy)))
            .filter_map(|key| self.buckets.get(&key))
            .flatten()
            .any(|seen| {
                seen.entity != except
                    && cell_of(seen.at) == cell
                    && seen.velocity.length() < STILL_M_S
            })
    }

    /// Everyone but `walker` standing within [`LOOK_M`] of it.
    fn near(&self, walker: Walker) -> Vec<Seen> {
        let home = bucket_of(walker.at);
        let mut found = Vec::new();
        for dx in -1..=1 {
            for dy in -1..=1 {
                let Some(bucket) = self.buckets.get(&(home + IVec2::new(dx, dy))) else {
                    continue;
                };
                found.extend(bucket.iter().filter(|seen| {
                    seen.entity != walker.entity && seen.at.distance(walker.at) <= LOOK_M
                }));
            }
        }
        found
    }
}

/// The [`Crowd`] bucket `at` falls in.
fn bucket_of(at: Vec2) -> IVec2 {
    (at / LOOK_M).floor().as_ivec2()
}

/// In how many seconds `walker`, going at `velocity`, would touch `other` if both kept going as
/// they are: infinite if never, nought if they already overlap and it walks further in.
fn time_to_collision(walker: Walker, velocity: Vec2, other: &Seen) -> f32 {
    let apart = other.at - walker.at;
    let closing = velocity - other.velocity;
    let reach = walker.radius + other.radius;
    let clearance = apart.length_squared() - reach * reach;
    let approach = apart.dot(closing);
    if clearance < 0.0 {
        return if approach > 0.0 { 0.0 } else { f32::INFINITY };
    }
    let speed_squared = closing.length_squared();
    if approach <= 0.0 || speed_squared < 1e-8 {
        return f32::INFINITY;
    }
    // |apart - closing·t| = reach  ⇔  s²t² - 2·approach·t + clearance = 0, first root.
    let discriminant = approach * approach - speed_squared * clearance;
    if discriminant <= 0.0 {
        return f32::INFINITY;
    }
    (approach - discriminant.sqrt()) / speed_squared
}

/// Pushes apart every two bodies that overlap, a few times over so a crowd settles, then records
/// where everyone ended up in the [`Crowd`] for the next frame's walkers.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
pub(crate) fn separate_bodies(
    time: Res<Time>,
    grid: Res<NavGrid>,
    mut crowd: ResMut<Crowd>,
    mut bodies: Query<(Entity, &mut GroundPosition, &mut Body, Has<Anchored>)>,
) {
    let mut units: Vec<Unit> = bodies
        .iter()
        .map(|(_, position, body, anchored)| Unit {
            at: position.0,
            radius: body.radius,
            anchored,
            crowded: false,
            side: body.side,
        })
        .collect();
    separate(&grid, &mut units);
    for ((_, mut position, mut body, _), unit) in bodies.iter_mut().zip(&units) {
        if position.0 != unit.at {
            position.0 = unit.at;
        }
        if body.crowded != unit.crowded {
            body.crowded = unit.crowded;
        }
    }
    crowd.record(
        time.delta_secs(),
        bodies
            .iter()
            .map(|(entity, position, body, anchored)| (entity, position.0, body.radius, anchored)),
    );
}

/// One body, as [`separate`] works on it.
#[derive(Debug, Clone, Copy)]
struct Unit {
    at: Vec2,
    radius: f32,
    anchored: bool,
    crowded: bool,
    side: Side,
}

/// Pushes `units` apart where they overlap, without shoving any onto blocked ground. Each push
/// lands straight away, so the next pair already sees it and a file settles in one frame.
fn separate(grid: &NavGrid, units: &mut [Unit]) {
    for _ in 0..PASSES {
        let buckets = bucket(units);
        let mut overlapped = false;
        for (&key, members) in &buckets {
            for dx in -1..=1 {
                for dy in -1..=1 {
                    let Some(others) = buckets.get(&(key + IVec2::new(dx, dy))) else {
                        continue;
                    };
                    for &a in members {
                        for &b in others.iter().filter(|&&b| b > a) {
                            if push_apart(grid, units, a, b) {
                                overlapped = true;
                            }
                        }
                    }
                }
            }
        }
        if !overlapped {
            return;
        }
    }
}

/// Sorts units into [`BUCKET_M`]-wide buckets by where they stand.
fn bucket(units: &[Unit]) -> HashMap<IVec2, Vec<usize>> {
    let mut buckets: HashMap<IVec2, Vec<usize>> = HashMap::new();
    for (index, unit) in units.iter().enumerate() {
        let key = (unit.at / BUCKET_M).floor().as_ivec2();
        buckets.entry(key).or_default().push(index);
    }
    buckets
}

/// If units `a` and `b` overlap, pushes them apart and marks both crowded. An [`Anchored`] unit
/// leaves all the moving to one that isn't, which also steps aside round it ([`SIDESTEP`]).
fn push_apart(grid: &NavGrid, units: &mut [Unit], a: usize, b: usize) -> bool {
    let (first, second) = (units[a], units[b]);
    let apart = first.at - second.at;
    let distance = apart.length();
    let overlap = first.radius + second.radius - distance;
    if overlap <= SLOP_M {
        return false;
    }
    // Two standing on the very same spot part along a fixed direction picked by their order, so
    // they still come apart.
    let away = if distance > SLOP_M {
        apart / distance
    } else {
        #[expect(
            clippy::cast_precision_loss,
            reason = "only picks a direction to part along; any angle will do"
        )]
        let angle = (a ^ b) as f32;
        Vec2::from_angle(angle)
    };
    let share_a = match (first.anchored, second.anchored) {
        (true, false) => 0.0,
        (false, true) => 1.0,
        _ => 0.5,
    };
    let aside = if first.anchored == second.anchored {
        0.0
    } else {
        SIDESTEP
    };
    let push = (away + away.perp() * aside) * overlap;
    units[a].at = shove(grid, first, push * share_a);
    units[b].at = shove(grid, second, -push * (1.0 - share_a));
    units[a].crowded = true;
    units[b].crowded = true;
    true
}

/// Where a unit of `radius` at `from` ends up pushed by `push`: all the way if the ground there is
/// clear, else as far as it can slide along one axis, else nowhere.
fn shove(grid: &NavGrid, unit: Unit, push: Vec2) -> Vec2 {
    let from = unit.at;
    if push == Vec2::ZERO {
        return from;
    }
    [push, Vec2::new(push.x, 0.0), Vec2::new(0.0, push.y)]
        .into_iter()
        .map(|step| from + step)
        .find(|&to| can_stand(grid, unit.side, from, to, unit.radius))
        .unwrap_or(from)
}

/// Whether a unit of `radius` can be pushed from `from` to `to`: onto a free cell, and not in
/// against the building's walls (a unit already there may be pushed back out).
fn can_stand(grid: &NavGrid, side: Side, from: Vec2, to: Vec2, radius: f32) -> bool {
    let clear_of_walls = BUILDING_FOOTPRINT_HALF_M + radius;
    let into_walls =
        square_distance(to) < clear_of_walls && square_distance(to) < square_distance(from);
    let onto_blocked = cell_of(to) != cell_of(from) && !grid.is_open(cell_of(to), side);
    !into_walls && !onto_blocked
}

#[cfg(test)]
mod tests {
    use bevy::prelude::*;

    use super::{BUCKET_M, Crowd, Unit, Walker, can_stand, separate};
    use crate::monsters::MonsterKind;
    use crate::nav::{Footprint, NavGrid, Side, building_footprint, cell_centre, cell_of};

    fn unit(at: Vec2) -> Unit {
        Unit {
            at,
            radius: 0.3,
            anchored: false,
            crowded: false,
            side: Side::Own,
        }
    }

    fn open_ground() -> NavGrid {
        let mut grid = NavGrid::default();
        grid.block(building_footprint());
        grid
    }

    /// Entities to stand bodies in a [`Crowd`] with.
    fn entities(count: usize) -> Vec<Entity> {
        let mut world = World::new();
        (0..count).map(|_| world.spawn_empty().id()).collect()
    }

    /// A crowd that saw each of `bodies` (entity, where it stood, where it stands a tenth of a
    /// second later) move that way.
    fn crowd_of(bodies: &[(Entity, Vec2, Vec2)]) -> Crowd {
        let mut crowd = Crowd::default();
        crowd.record(
            0.0,
            bodies.iter().map(|&(e, before, _)| (e, before, 0.3, false)),
        );
        crowd.record(0.1, bodies.iter().map(|&(e, _, now)| (e, now, 0.3, false)));
        crowd
    }

    fn walker(entity: Entity, at: Vec2) -> Walker {
        Walker {
            entity,
            at,
            radius: 0.3,
            speed: 1.5,
            side: Side::Own,
        }
    }

    #[test]
    fn a_walker_with_nobody_near_keeps_its_heading() {
        let [me, far] = entities(2)[..] else { panic!() };
        let at = Vec2::new(20.0, 0.0);
        let crowd = crowd_of(&[
            (me, at, at),
            (far, Vec2::new(25.0, 0.0), Vec2::new(25.0, 0.0)),
        ]);
        assert_eq!(
            crowd.steer(&open_ground(), walker(me, at), Vec2::X),
            Vec2::X
        );
    }

    #[test]
    fn a_walker_turns_aside_from_one_standing_in_its_way() {
        let [me, other] = entities(2)[..] else {
            panic!()
        };
        let at = Vec2::new(20.0, 0.0);
        let ahead = Vec2::new(21.2, 0.0);
        let crowd = crowd_of(&[(me, at, at), (other, ahead, ahead)]);
        let heading = crowd.steer(&open_ground(), walker(me, at), Vec2::X);

        assert!(heading.x > 0.0, "still makes headway: {heading}");
        assert!(heading.y.abs() > 0.3, "turns aside: {heading}");
    }

    #[test]
    fn a_walker_keeps_behind_one_walking_ahead_at_its_pace() {
        let [me, other] = entities(2)[..] else {
            panic!()
        };
        let at = Vec2::new(20.0, 0.0);
        let ahead = Vec2::new(21.0, 0.0);
        let crowd = crowd_of(&[
            (me, at - Vec2::new(0.15, 0.0), at),
            (other, ahead - Vec2::new(0.15, 0.0), ahead),
        ]);
        assert_eq!(
            crowd.steer(&open_ground(), walker(me, at), Vec2::X),
            Vec2::X
        );
    }

    #[test]
    fn two_walkers_meeting_head_on_turn_so_as_to_pass() {
        let [west, east] = entities(2)[..] else {
            panic!()
        };
        let (from_west, from_east) = (Vec2::new(20.0, 0.0), Vec2::new(21.5, 0.0));
        let crowd = crowd_of(&[
            (west, from_west - Vec2::new(0.15, 0.0), from_west),
            (east, from_east + Vec2::new(0.15, 0.0), from_east),
        ]);
        let grid = open_ground();
        let west_heads = crowd.steer(&grid, walker(west, from_west), Vec2::X);
        let east_heads = crowd.steer(&grid, walker(east, from_east), -Vec2::X);

        assert!(
            west_heads.y * east_heads.y < 0.0,
            "{west_heads} and {east_heads}"
        );
    }

    #[test]
    fn the_buckets_hold_the_widest_two_bodies_side_by_side() {
        for kind in MonsterKind::ALL {
            assert!(2.0 * kind.stats().radius <= BUCKET_M, "{kind:?}");
        }
    }

    #[test]
    fn a_walker_never_turns_aside_onto_blocked_ground() {
        let [me, other] = entities(2)[..] else {
            panic!()
        };
        let mut grid = open_ground();
        let here = cell_of(Vec2::new(20.5, 0.5));
        let at = cell_centre(here);
        // Walking along a row of cells, with trees down one side of it all the way.
        let along = (cell_centre(here + IVec2::X) - at).normalize();
        let side = (cell_centre(here + IVec2::Y) - at).normalize();
        for ahead in -1..=4 {
            grid.block(Footprint::cell(here + IVec2::new(ahead, 1)));
        }
        let blocker = at + along * 1.2;
        let crowd = crowd_of(&[(me, at, at), (other, blocker, blocker)]);
        let heading = crowd.steer(&grid, walker(me, at), along);

        assert!(
            heading.dot(side) < -0.3,
            "turns away from the trees: {heading}"
        );
        // And with the trees on the other side, it turns the other way.
        let mut grid = open_ground();
        for ahead in -1..=4 {
            grid.block(Footprint::cell(here + IVec2::new(ahead, -1)));
        }
        let heading = crowd.steer(&grid, walker(me, at), along);
        assert!(
            heading.dot(side) > 0.3,
            "turns away from the trees: {heading}"
        );
    }

    #[test]
    fn a_cell_is_taken_only_by_someone_standing_still_on_it() {
        let [me, stander, passer] = entities(3)[..] else {
            panic!()
        };
        let (here, spot, path) = (
            cell_of(Vec2::new(20.0, 0.0)),
            cell_of(Vec2::new(25.0, 0.0)),
            cell_of(Vec2::new(30.0, 0.0)),
        );
        let (spot_at, path_at) = (cell_centre(spot), cell_centre(path));
        let crowd = crowd_of(&[
            (me, cell_centre(here), cell_centre(here)),
            (stander, spot_at, spot_at),
            (passer, path_at - Vec2::new(0.15, 0.0), path_at),
        ]);

        assert!(crowd.taken(spot, me));
        assert!(!crowd.taken(path, me), "only walking by");
        assert!(!crowd.taken(here, me), "nobody else stands there");
    }

    fn assert_apart(units: &[Unit]) {
        for (i, a) in units.iter().enumerate() {
            for b in &units[i + 1..] {
                let gap = a.at.distance(b.at) - (a.radius + b.radius);
                assert!(gap > -1e-3, "{} and {} overlap by {}", a.at, b.at, -gap);
            }
        }
    }

    #[test]
    fn two_overlapping_units_are_pushed_apart_evenly() {
        let mut units = [unit(Vec2::new(10.0, 10.0)), unit(Vec2::new(10.4, 10.0))];
        separate(&open_ground(), &mut units);

        assert_apart(&units);
        assert!((units[0].at.x - 9.9).abs() < 1e-4);
        assert!((units[1].at.x - 10.5).abs() < 1e-4);
        assert!(units.iter().all(|unit| unit.crowded));
    }

    #[test]
    fn units_on_the_very_same_spot_still_come_apart() {
        let spot = Vec2::new(-20.0, 5.5);
        let mut units = [unit(spot), unit(spot), unit(spot)];
        separate(&open_ground(), &mut units);

        for (i, a) in units.iter().enumerate() {
            for b in &units[i + 1..] {
                assert!(
                    a.at.distance(b.at) > 0.3,
                    "{} and {} still stacked",
                    a.at,
                    b.at
                );
            }
        }
    }

    #[test]
    fn units_clear_of_each_other_are_left_where_they_stand() {
        let mut units = [unit(Vec2::new(10.0, 10.0)), unit(Vec2::new(10.7, 10.0))];
        separate(&open_ground(), &mut units);

        assert_eq!(units[0].at, Vec2::new(10.0, 10.0));
        assert_eq!(units[1].at, Vec2::new(10.7, 10.0));
        assert!(units.iter().all(|unit| !unit.crowded));
    }

    #[test]
    fn an_anchored_unit_holds_its_ground() {
        let mut anchored = unit(Vec2::new(10.0, 10.0));
        anchored.anchored = true;
        let mut units = [anchored, unit(Vec2::new(10.4, 10.0))];
        separate(&open_ground(), &mut units);

        assert_eq!(units[0].at, Vec2::new(10.0, 10.0));
        assert!(units[1].at.distance(units[0].at) >= 0.6 - 1e-4);
        assert!(units[1].at.y > 10.0, "steps aside round it");
    }

    #[test]
    fn a_unit_is_never_pushed_onto_blocked_ground() {
        let mut grid = open_ground();
        let tree = cell_of(Vec2::new(10.5, 10.5));
        grid.block(Footprint::cell(tree));
        // Pushed straight at the tree on the cell to its west.
        let west = cell_centre(tree - IVec2::X);
        let mut units = [
            unit(west + Vec2::new(0.45, 0.0)),
            unit(west + Vec2::new(0.0, 0.0)),
        ];
        separate(&grid, &mut units);

        assert!(units.iter().all(|unit| grid.is_free(cell_of(unit.at))));
    }

    #[test]
    fn a_unit_is_never_pushed_in_against_the_building() {
        let grid = open_ground();
        let wall = super::BUILDING_FOOTPRINT_HALF_M + 0.3;
        assert!(!can_stand(
            &grid,
            Side::Own,
            Vec2::new(wall + 0.1, 0.0),
            Vec2::new(wall - 0.1, 0.0),
            0.3
        ));
        // One already too close may still be pushed back out.
        assert!(can_stand(
            &grid,
            Side::Own,
            Vec2::new(wall - 0.2, 0.0),
            Vec2::new(wall - 0.1, 0.0),
            0.3
        ));
    }

    #[test]
    fn a_crowd_settles_with_nobody_overlapping() {
        let mut units: Vec<Unit> = (0..20_u8)
            .map(|i| {
                unit(Vec2::new(
                    30.0 + f32::from(i % 5) * 0.1,
                    f32::from(i / 5) * 0.1,
                ))
            })
            .collect();
        // A few frames' worth of passes, as the game would run.
        for _ in 0..30 {
            separate(&open_ground(), &mut units);
        }
        assert_apart(&units);
    }
}
