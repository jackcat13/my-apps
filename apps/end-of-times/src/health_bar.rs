//! Health bars over whatever has been worn down, the way real-time strategy games draw them: a
//! short bar floating over it, filled with the share of its health it has left. That is the
//! [`Health`] of the Town center, buildings, units and monsters, what a tree or ore node still holds
//! ([`ResourceNode::health`]), and how far a farm is built, then how
//! much food is left in it ([`Farm::health`]). Untouched things
//! carry no bar, so a glance at the field shows what is hurt, half-felled or going up. The exact
//! figure is in the selection panel (`control.rs`).
//!
//! Each bar is made of flat-colour sprites at whole-pixel sizes (no art to load), parented to
//! what it measures so it follows it and goes when it goes. A map holds some 21k trees and ore
//! nodes, so a bar is only spawned the first time its owner is worn down, never up front. The fill
//! takes the colour `xray.rs` tints the side with: torch orange for the village, essence purple
//! for monsters; what is gathered is pale gold.

use bevy::prelude::*;
use bevy::sprite::Anchor;

use crate::buildings::{Building, Structure};
use crate::economy::{Farm, ResourceKind, ResourceNode};
use crate::iso::{self, PX_PER_M_UP};
use crate::monsters::{Enemy, MonsterKind};
use crate::palette::{EMBER4, EMBER5, ESSENCE3, PURPLE1, VOID};
use crate::run::{Age, Fallen, Health};

/// Where bars draw: above every sprite on the ground (`iso::depth` keeps those within a few
/// units of 0) and the xray silhouettes (`xray::GHOST_Z`), below the HUD's markers
/// (`hud::MARKER_Z`).
const BAR_Z: f32 = 60.0;
/// The dark frame round the track, in screen pixels.
const BORDER_PX: f32 = 1.0;
/// How tall the track (and its fill) is, in screen pixels.
const TRACK_HEIGHT_PX: f32 = 2.0;
/// Between the top of what a bar floats over and the bar's frame, in screen pixels.
const GAP_PX: f32 = 4.0;
/// Track, then fill, drawn just over the frame within the bar.
const TRACK_Z: f32 = 0.001;
const FILL_Z: f32 = 0.002;

/// How a bar is laid out over what it measures, and its fill's colour.
#[derive(Debug, Clone, Copy, PartialEq)]
struct BarShape {
    /// The track's width in screen pixels: even, so the bar's edges land on whole pixels.
    track_px: f32,
    /// How tall what it floats over stands, in metres.
    height_m: f32,
    fill: Color,
}

/// The first age's Town center's: wide, clear of the crossed poles on the hall's ridge (`RIDGE_Z + HORN_Z` in
/// `tools/art-rig/eot/assets/town_center.py`), which stand behind the centre and so draw higher
/// than they are.
const TOWN_CENTER_BAR: BarShape = BarShape {
    track_px: 46.0,
    height_m: 6.5,
    fill: EMBER4,
};
/// The Middle age's Town center's: over its watchtower
/// (`tools/art-rig/eot/assets/town_center_middle_age.py`).
const MIDDLE_AGE_TOWN_CENTER_BAR: BarShape = BarShape {
    height_m: 9.75,
    ..TOWN_CENTER_BAR
};
/// A camp's: over the roof of the tallest (`tools/art-rig/eot/assets/camps.py`).
const CAMP_BAR: BarShape = BarShape {
    track_px: 30.0,
    height_m: 2.15,
    fill: EMBER4,
};
/// The barracks': over its roof (`tools/art-rig/eot/assets/barracks.py`).
const BARRACKS_BAR: BarShape = BarShape {
    track_px: 38.0,
    height_m: 3.2,
    fill: EMBER4,
};
/// A palisade section's: over its stakes (`tools/art-rig/eot/assets/palisade.py`), narrower than
/// the metre it stands on so a row's bars read apart.
const PALISADE_BAR: BarShape = BarShape {
    track_px: 14.0,
    height_m: 1.65,
    fill: EMBER4,
};
/// A grunt's: over its head, about 1.35 m up (`tools/art-rig/eot/assets/grunt.py`).
const GRUNT_BAR: BarShape = BarShape {
    track_px: 18.0,
    height_m: 1.35,
    fill: ESSENCE3,
};
/// A brute's: over its hump, about 2.15 m up (`tools/art-rig/eot/assets/brute.py`).
const BRUTE_BAR: BarShape = BarShape {
    track_px: 24.0,
    height_m: 2.15,
    fill: ESSENCE3,
};
/// The Scavenger's: wide, as befits the boss, over the bones on its back, about 7 m up
/// (`tools/art-rig/eot/assets/scavenger.py`).
const SCAVENGER_BAR: BarShape = BarShape {
    track_px: 72.0,
    height_m: 7.0,
    fill: ESSENCE3,
};
/// A villager's or fighter's: over its head, about 1.8 m up (`tools/art-rig/eot/assets/villager.py`).
const UNIT_BAR: BarShape = BarShape {
    track_px: 18.0,
    height_m: 1.8,
    fill: EMBER4,
};
/// A tree's: over its crown, about 4 m up (`tools/art-rig/eot/assets/trees.py`).
const TREE_BAR: BarShape = BarShape {
    track_px: 18.0,
    height_m: 4.0,
    fill: EMBER5,
};
/// An ore node's: over its heap, about a metre up (`tools/art-rig/eot/assets/ores.py`).
const ORE_BAR: BarShape = BarShape {
    track_px: 18.0,
    height_m: 1.0,
    fill: EMBER5,
};
/// A farm's: wider, over its low crops on the 3 m plot (`tools/art-rig/eot/assets/farm.py`).
const FARM_BAR: BarShape = BarShape {
    track_px: 30.0,
    height_m: 0.4,
    fill: EMBER4,
};

/// What a bar floats over.
#[derive(Debug, Clone, Copy)]
enum Owner {
    TownCenter(Age),
    Building(Structure),
    Monster(MonsterKind),
    Node(ResourceKind),
    Farm,
    /// A villager or a fighter.
    Unit,
}

impl BarShape {
    const fn of(owner: Owner) -> Self {
        match owner {
            Owner::TownCenter(Age::First) => TOWN_CENTER_BAR,
            Owner::TownCenter(Age::Middle) => MIDDLE_AGE_TOWN_CENTER_BAR,
            Owner::Building(
                Structure::MiningCamp | Structure::FoodStorage | Structure::LumberjackCamp,
            ) => CAMP_BAR,
            Owner::Building(Structure::Barracks) => BARRACKS_BAR,
            Owner::Building(Structure::Palisade) => PALISADE_BAR,
            Owner::Monster(MonsterKind::Grunt) => GRUNT_BAR,
            Owner::Monster(MonsterKind::Brute) => BRUTE_BAR,
            Owner::Monster(MonsterKind::Scavenger) => SCAVENGER_BAR,
            Owner::Node(ResourceKind::Wood) => TREE_BAR,
            Owner::Node(_) => ORE_BAR,
            Owner::Farm => FARM_BAR,
            Owner::Unit => UNIT_BAR,
        }
    }

    /// Where the bar's centre sits, in whole screen pixels above the base of what it floats over.
    fn lift_px(self) -> f32 {
        (self.height_m * PX_PER_M_UP + GAP_PX + BORDER_PX + TRACK_HEIGHT_PX / 2.0).round()
    }

    /// The frame's size, in screen pixels: the track with the border all round.
    fn frame_size(self) -> Vec2 {
        Vec2::new(self.track_px, TRACK_HEIGHT_PX) + Vec2::splat(2.0 * BORDER_PX)
    }
}

/// How many whole pixels of a `track_px` track the fill covers with `fraction` of its health
/// left. Only worn-down things show a bar, so it never reads as empty or full: at least one
/// pixel, and always one short of the whole track.
fn fill_px(fraction: f32, track_px: f32) -> f32 {
    (fraction * track_px).round().clamp(1.0, track_px - 1.0)
}

/// Whatever an owner's health is read from: see the module doc comment.
type Gauge = (
    Option<&'static Health>,
    Option<&'static ResourceNode>,
    Option<&'static Farm>,
);

/// An owner's health, if it has any.
fn health_of(
    (health, node, farm): (Option<&Health>, Option<&ResourceNode>, Option<&Farm>),
) -> Option<Health> {
    health
        .copied()
        .or_else(|| node.map(|node| node.health()))
        .or_else(|| farm.map(|farm| farm.health()))
}

/// Whether an owner's bar shows: while it is worn down and still standing.
fn shown(health: Option<Health>, fallen: bool) -> bool {
    health.is_some_and(Health::is_damaged) && !fallen
}

/// The bar floating over something worn down.
#[derive(Component, Debug)]
struct HealthBar;

/// The part of a [`HealthBar`] that shrinks with health.
#[derive(Component, Debug)]
struct HealthBarFill;

/// On something that has been worn down at some point: its bar and that bar's fill.
#[derive(Component, Debug, Clone, Copy)]
struct HealthBarParts {
    bar: Entity,
    fill: Entity,
    track_px: f32,
}

/// Owns the health bars. Needs no window or art, so its tests run under `MinimalPlugins`.
#[derive(Debug, Default)]
pub struct HealthBarPlugin;

impl Plugin for HealthBarPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (add_bars, update_bars).chain().after(iso::place_on_screen),
        );
    }
}

/// Something with no bar yet whose health may just have changed.
type MaybeWorn = (
    Without<HealthBarParts>,
    Or<(Changed<Health>, Changed<ResourceNode>, Changed<Farm>)>,
);

/// What [`add_bars`] reads of a thing: its health, and what decides its bar's shape.
type BarOwner = (
    Entity,
    Gauge,
    Option<&'static Age>,
    Option<&'static Building>,
    Option<&'static Enemy>,
    Has<Fallen>,
);

/// What a thing with these components is; a unit if it has none of them.
fn owner_of(
    (_, node, farm): (Option<&Health>, Option<&ResourceNode>, Option<&Farm>),
    age: Option<&Age>,
    building: Option<&Building>,
    enemy: Option<&Enemy>,
) -> Owner {
    age.map(|&age| Owner::TownCenter(age))
        .or_else(|| building.map(|building| Owner::Building(building.kind)))
        .or_else(|| enemy.map(|enemy| Owner::Monster(enemy.kind)))
        .or_else(|| node.map(|node| Owner::Node(node.kind)))
        .or_else(|| farm.map(|_| Owner::Farm))
        .unwrap_or(Owner::Unit)
}

/// Gives each thing its bar the first time it is worn down. [`update_bars`] shows it.
fn add_bars(mut commands: Commands, changed: Query<BarOwner, MaybeWorn>) {
    for (owner, gauge, age, building, enemy, fallen) in &changed {
        if !shown(health_of(gauge), fallen) {
            continue;
        }
        let shape = BarShape::of(owner_of(gauge, age, building, enemy));
        // The bar inherits visibility from what it floats over; art (`world.rs`) gives that a
        // `Visibility` too, but not before this runs, nor at all in tests.
        commands.entity(owner).insert_if_new(Visibility::default());
        let fill = commands
            .spawn((
                HealthBarFill,
                Sprite::from_color(shape.fill, Vec2::new(shape.track_px, TRACK_HEIGHT_PX)),
                Anchor::CENTER_LEFT,
                Transform::from_xyz(-shape.track_px / 2.0, 0.0, FILL_Z),
            ))
            .id();
        let bar = commands
            .spawn((
                HealthBar,
                Transform::from_xyz(0.0, shape.lift_px(), BAR_Z),
                Visibility::Hidden,
                ChildOf(owner),
            ))
            .with_children(|bar| {
                bar.spawn(Sprite::from_color(VOID, shape.frame_size()));
                bar.spawn((
                    Sprite::from_color(PURPLE1, Vec2::new(shape.track_px, TRACK_HEIGHT_PX)),
                    Transform::from_xyz(0.0, 0.0, TRACK_Z),
                ));
            })
            .add_child(fill)
            .id();
        commands.entity(owner).insert(HealthBarParts {
            bar,
            fill,
            track_px: shape.track_px,
        });
    }
}

/// Shows the bar of everything worn down and still standing, filled to what it has left, and
/// keeps it at [`BAR_Z`] however its owner's depth changes.
fn update_bars(
    owners: Query<(Gauge, &Transform, &HealthBarParts, Has<Fallen>), Without<HealthBar>>,
    mut bars: Query<(&mut Transform, &mut Visibility), With<HealthBar>>,
    mut fills: Query<&mut Sprite, With<HealthBarFill>>,
) {
    for (gauge, transform, parts, fallen) in &owners {
        let Ok((mut bar_transform, mut visibility)) = bars.get_mut(parts.bar) else {
            continue;
        };
        let health = health_of(gauge);
        let shown = shown(health, fallen);
        visibility.set_if_neq(if shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        let Some(health) = health.filter(|_| shown) else {
            continue;
        };
        let z = BAR_Z - transform.translation.z;
        if (bar_transform.translation.z - z).abs() > f32::EPSILON {
            bar_transform.translation.z = z;
        }
        let Ok(mut fill) = fills.get_mut(parts.fill) else {
            continue;
        };
        let size = Vec2::new(fill_px(health.fraction(), parts.track_px), TRACK_HEIGHT_PX);
        if fill.custom_size != Some(size) {
            fill.custom_size = Some(size);
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::prelude::*;

    use super::{
        BAR_Z, BARRACKS_BAR, BRUTE_BAR, BarShape, CAMP_BAR, FARM_BAR, GRUNT_BAR, HealthBar,
        HealthBarFill, HealthBarParts, HealthBarPlugin, MIDDLE_AGE_TOWN_CENTER_BAR, ORE_BAR,
        PALISADE_BAR, SCAVENGER_BAR, TOWN_CENTER_BAR, TRACK_HEIGHT_PX, TREE_BAR, UNIT_BAR, fill_px,
    };
    use crate::buildings::{Building, Structure};
    use crate::economy::{Farm, ResourceKind, ResourceNode, Unit};
    use crate::monsters::{Enemy, MonsterKind};
    use crate::run::{Age, Fallen, Health};

    const EVERY_BAR: [BarShape; 12] = [
        MIDDLE_AGE_TOWN_CENTER_BAR,
        CAMP_BAR,
        BARRACKS_BAR,
        PALISADE_BAR,
        BRUTE_BAR,
        SCAVENGER_BAR,
        TOWN_CENTER_BAR,
        GRUNT_BAR,
        UNIT_BAR,
        TREE_BAR,
        ORE_BAR,
        FARM_BAR,
    ];

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).add_plugins(HealthBarPlugin);
        app
    }

    fn parts(app: &App, owner: Entity) -> HealthBarParts {
        *app.world()
            .get::<HealthBarParts>(owner)
            .expect("it has been worn down, so it has a bar")
    }

    /// The bar's visibility, its z, and how wide its fill is.
    fn bar(app: &App, owner: Entity) -> (Visibility, f32, f32) {
        let parts = parts(app, owner);
        let world = app.world();
        let visibility = *world
            .get::<Visibility>(parts.bar)
            .expect("the bar is drawn");
        let z = world
            .get::<Transform>(parts.bar)
            .expect("placed")
            .translation
            .z;
        let fill = world
            .get::<Sprite>(parts.fill)
            .and_then(|sprite| sprite.custom_size)
            .expect("the fill is sized");
        assert!((fill.y - TRACK_HEIGHT_PX).abs() < f32::EPSILON);
        (visibility, z, fill.x)
    }

    fn lift(app: &App, owner: Entity) -> f32 {
        app.world()
            .get::<Transform>(parts(app, owner).bar)
            .expect("placed")
            .translation
            .y
    }

    fn hurt(app: &mut App, owner: Entity, current: f32) {
        app.world_mut()
            .get_mut::<Health>(owner)
            .expect("it has health")
            .current = current;
        app.update();
    }

    fn bar_count(app: &mut App) -> usize {
        let mut bars = app.world_mut().query_filtered::<(), With<HealthBar>>();
        bars.iter(app.world()).count()
    }

    #[test]
    fn a_bar_shows_only_once_something_is_damaged_and_shrinks_with_it() {
        let mut app = app();
        let grunt = app
            .world_mut()
            .spawn((
                Enemy::default(),
                Health::full(20.0),
                Transform::from_xyz(10.0, 20.0, 0.5),
            ))
            .id();
        app.update();
        app.update();
        assert!(
            app.world().get::<HealthBarParts>(grunt).is_none(),
            "untouched: no bar at all"
        );

        hurt(&mut app, grunt, 10.0);
        let (visibility, z, fill) = bar(&app, grunt);
        assert_eq!(visibility, Visibility::Inherited);
        assert!((fill - GRUNT_BAR.track_px / 2.0).abs() < f32::EPSILON);
        assert!(
            (z + 0.5 - BAR_Z).abs() < f32::EPSILON,
            "drawn at BAR_Z whatever its owner's depth"
        );

        hurt(&mut app, grunt, 0.0);
        assert_eq!(bar(&app, grunt).0, Visibility::Hidden, "nothing left");
        assert_eq!(bar_count(&mut app), 1, "one bar, spawned once");
    }

    #[test]
    fn a_fallen_grunt_carries_no_bar() {
        let mut app = app();
        let grunt = app
            .world_mut()
            .spawn((Enemy::default(), Health::full(20.0), Transform::default()))
            .id();
        app.update();
        hurt(&mut app, grunt, 5.0);
        assert_eq!(bar(&app, grunt).0, Visibility::Inherited);

        app.world_mut()
            .entity_mut(grunt)
            .remove::<Enemy>()
            .insert(Fallen::new());
        app.update();
        assert_eq!(bar(&app, grunt).0, Visibility::Hidden);
    }

    #[test]
    fn the_building_gets_a_wider_bar_over_its_roof() {
        let mut app = app();
        let building = app
            .world_mut()
            .spawn((Age::First, Health::full(200.0), Transform::default()))
            .id();
        app.update();
        hurt(&mut app, building, 190.0);
        assert!((parts(&app, building).track_px - TOWN_CENTER_BAR.track_px).abs() < f32::EPSILON);
        assert!((lift(&app, building) - TOWN_CENTER_BAR.lift_px()).abs() < f32::EPSILON);
        assert!(TOWN_CENTER_BAR.lift_px() > UNIT_BAR.lift_px());

        assert_eq!(bar_count(&mut app), 1);
        let mut fills = app.world_mut().query_filtered::<(), With<HealthBarFill>>();
        assert_eq!(fills.iter(app.world()).count(), 1);
    }

    #[test]
    fn a_hurt_villager_gets_a_bar_over_its_head() {
        let mut app = app();
        let villager = app
            .world_mut()
            .spawn((Unit::default(), Transform::default()))
            .id();
        app.update();
        let health = *app
            .world()
            .get::<Health>(villager)
            .expect("every villager has health");
        assert!(!health.is_damaged());

        hurt(&mut app, villager, health.max / 2.0);
        assert_eq!(bar(&app, villager).0, Visibility::Inherited);
        assert!((lift(&app, villager) - UNIT_BAR.lift_px()).abs() < f32::EPSILON);
    }

    #[test]
    fn a_tree_shows_what_it_still_holds_once_gathered_from() {
        let mut app = app();
        let untouched = ResourceNode {
            kind: ResourceKind::Wood,
            remaining: ResourceKind::Wood.per_node(),
        };
        let tree = app
            .world_mut()
            .spawn((untouched, Transform::default()))
            .id();
        let rock = app
            .world_mut()
            .spawn((
                ResourceNode {
                    kind: ResourceKind::Gold,
                    remaining: ResourceKind::Gold.per_node(),
                },
                Transform::default(),
            ))
            .id();
        app.update();
        assert_eq!(bar_count(&mut app), 0, "untouched deposits spawn no bars");

        app.world_mut()
            .get_mut::<ResourceNode>(tree)
            .expect("a tree")
            .remaining = untouched.remaining / 2;
        app.world_mut()
            .get_mut::<ResourceNode>(rock)
            .expect("a gold node")
            .remaining -= 1;
        app.update();
        let (visibility, _, fill) = bar(&app, tree);
        assert_eq!(visibility, Visibility::Inherited);
        assert!((fill - TREE_BAR.track_px / 2.0).abs() < f32::EPSILON);
        assert!((lift(&app, tree) - TREE_BAR.lift_px()).abs() < f32::EPSILON);
        assert!((lift(&app, rock) - ORE_BAR.lift_px()).abs() < f32::EPSILON);
    }

    #[test]
    fn a_farm_shows_its_health_growing_while_it_is_built() {
        let mut app = app();
        let farm = app
            .world_mut()
            .spawn((Farm::default(), Transform::default()))
            .id();
        app.update();
        assert_eq!(bar(&app, farm).0, Visibility::Inherited, "a bare site");
        assert!((bar(&app, farm).2 - 1.0).abs() < f32::EPSILON);
        assert!((parts(&app, farm).track_px - FARM_BAR.track_px).abs() < f32::EPSILON);

        app.world_mut()
            .get_mut::<Farm>(farm)
            .expect("a farm")
            .progress = 0.5;
        app.update();
        assert!((bar(&app, farm).2 - FARM_BAR.track_px / 2.0).abs() < f32::EPSILON);

        app.world_mut()
            .get_mut::<Farm>(farm)
            .expect("a farm")
            .progress = 1.0;
        app.update();
        assert_eq!(bar(&app, farm).0, Visibility::Hidden, "built: whole again");
    }

    #[test]
    fn the_fill_never_reads_as_empty_or_full_while_damaged() {
        assert!((fill_px(0.5, 18.0) - 9.0).abs() < f32::EPSILON);
        assert!((fill_px(0.001, 18.0) - 1.0).abs() < f32::EPSILON);
        assert!((fill_px(0.999, 18.0) - 17.0).abs() < f32::EPSILON);
    }

    #[test]
    fn every_bar_sits_on_whole_pixels() {
        for shape in EVERY_BAR {
            let BarShape { track_px, .. } = shape;
            assert!(
                track_px % 2.0 == 0.0,
                "an odd track puts its ends on half pixels"
            );
            assert_eq!(shape.lift_px().fract(), 0.0);
            let frame = shape.frame_size();
            assert!(frame.x % 2.0 == 0.0 && frame.y % 2.0 == 0.0);
        }
    }

    #[test]
    fn each_kind_of_thing_gets_its_own_bar() {
        let mut app = app();
        let mut owners = Vec::new();
        for (age, shape) in [
            (Age::First, TOWN_CENTER_BAR),
            (Age::Middle, MIDDLE_AGE_TOWN_CENTER_BAR),
        ] {
            owners.push((app.world_mut().spawn(age).id(), shape));
        }
        for (kind, shape) in [
            (Structure::MiningCamp, CAMP_BAR),
            (Structure::FoodStorage, CAMP_BAR),
            (Structure::LumberjackCamp, CAMP_BAR),
            (Structure::Barracks, BARRACKS_BAR),
            (Structure::Palisade, PALISADE_BAR),
        ] {
            owners.push((app.world_mut().spawn(Building::site(kind)).id(), shape));
        }
        for (kind, shape) in [
            (MonsterKind::Grunt, GRUNT_BAR),
            (MonsterKind::Brute, BRUTE_BAR),
            (MonsterKind::Scavenger, SCAVENGER_BAR),
        ] {
            owners.push((app.world_mut().spawn(Enemy::new(kind)).id(), shape));
        }
        for &(owner, _) in &owners {
            app.world_mut()
                .entity_mut(owner)
                .insert((Health::full(20.0), Transform::default()));
            hurt(&mut app, owner, 10.0);
        }

        for (owner, shape) in owners {
            assert!((lift(&app, owner) - shape.lift_px()).abs() < f32::EPSILON);
            assert!((parts(&app, owner).track_px - shape.track_px).abs() < f32::EPSILON);
        }
    }
}
