//! The game's baked art: which sheet or image draws what, and the RON manifest the bake writes next
//! to each (`tools/art-rig/bake.py`, `docs/asset-pipeline.md`). The manifests are compiled in, so a
//! sheet's layout can never drift from the code that plays it without a test failing.
//!
//! `world.rs` puts it on entities. Placement contract with the bake: each manifest's `origin` is
//! the pixel corner, from the image's top-left, that the entity's position falls on; [`anchor`]
//! turns it into the sprite's [`Anchor`], so a sprite drawn at its entity's screen position lines
//! up with the ground exactly as it did in the bake's preview.

use core::time::Duration;

use bevy::prelude::*;
use bevy::sprite::Anchor;
use serde::Deserialize;

use crate::buildings::{Building, Structure};
use crate::economy::{Activity, Farm, ResourceKind, Role};
use crate::monsters::MonsterKind;
use crate::run::Age;

const GROUND_IMAGE: &str = "images/world/ground.png";

/// A sheet the bake writes: its image, and its manifest compiled in.
#[derive(Debug, Clone, Copy)]
struct SheetSource {
    name: &'static str,
    image: &'static str,
    manifest: &'static str,
}

/// Names a sheet's files from its folder and its name, the way the bake does.
macro_rules! sheet_source {
    ($folder:literal, $name:literal) => {
        SheetSource {
            name: $name,
            image: concat!("images/", $folder, "/", $name, ".png"),
            manifest: include_str!(concat!(
                "../assets/images/",
                $folder,
                "/",
                $name,
                ".atlas.ron"
            )),
        }
    };
}

const FLAME: SheetSource = sheet_source!("world", "torch_flame");
const TREES: SheetSource = sheet_source!("world", "trees");
const ORES: SheetSource = sheet_source!("world", "ores");
const FARM: SheetSource = sheet_source!("world", "farm");
const CAMPS: SheetSource = sheet_source!("world", "camps");
const BARRACKS: SheetSource = sheet_source!("world", "barracks");
const PALISADE: SheetSource = sheet_source!("world", "palisade");

const fn monster_source(kind: MonsterKind) -> SheetSource {
    match kind {
        MonsterKind::Grunt => sheet_source!("units", "grunt"),
        MonsterKind::Brute => sheet_source!("units", "brute"),
        MonsterKind::Scavenger => sheet_source!("units", "scavenger"),
    }
}

const fn unit_source(role: Role) -> SheetSource {
    match role {
        Role::Villager => sheet_source!("units", "villager"),
        Role::Fighter => sheet_source!("units", "fighter"),
    }
}

/// The Town center's images in one age, and their manifest.
#[derive(Debug, Clone, Copy)]
struct TownCenterSource {
    name: &'static str,
    image: &'static str,
    ground_image: &'static str,
    manifest: &'static str,
}

const fn town_center_source(age: Age) -> TownCenterSource {
    match age {
        Age::First => TownCenterSource {
            name: "town_center",
            image: "images/world/town_center.png",
            ground_image: "images/world/town_center_ground.png",
            manifest: include_str!("../assets/images/world/town_center.ron"),
        },
        Age::Middle => TownCenterSource {
            name: "town_center_middle_age",
            image: "images/world/town_center_middle_age.png",
            ground_image: "images/world/town_center_middle_age_ground.png",
            manifest: include_str!("../assets/images/world/town_center_middle_age.ron"),
        },
    }
}

/// The tree sheet's variants, each listed once per tenth of the forest it makes up: mostly
/// living oaks and pines, the odd dead snag.
pub(crate) const TREE_MIX: [&str; 10] = [
    "oak_a", "oak_a", "oak_a", "oak_b", "oak_b", "oak_b", "pine", "pine", "pine", "snag",
];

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

/// The Town center's manifest in one age (`town_center*.ron`).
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
    #[error("{sheet}'s manifest does not read: re-run its bake")]
    Manifest {
        sheet: &'static str,
        source: Box<ron::error::SpannedError>,
    },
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
pub(crate) struct Clip {
    pub(crate) start: usize,
    pub(crate) frames: usize,
    fps: f32,
    pub(crate) looping: bool,
}

impl Clip {
    /// In `f64`, so a frame at 10 fps lasts exactly 100 ms and a looping clip comes round on
    /// whole milliseconds.
    pub(crate) fn frame_time(self) -> Duration {
        Duration::from_secs_f64(1.0 / f64::from(self.fps))
    }

    /// How long the clip plays before it loops or holds. In `f64` so whole-millisecond lengths,
    /// like the attack's 6 frames at 12 fps, come out exact: tests check
    /// `monsters::ENEMY_STRIKE_TIME` against it.
    #[cfg(test)]
    #[expect(
        clippy::cast_precision_loss,
        reason = "a clip has a handful of frames, exact in f64"
    )]
    pub(crate) fn duration(self) -> Duration {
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
pub(crate) struct Sheet {
    image: Handle<Image>,
    layout: Handle<TextureAtlasLayout>,
    pub(crate) anchor: Anchor,
    pub(crate) columns: usize,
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

    fn atlas(&self, index: usize) -> TextureAtlas {
        TextureAtlas {
            layout: self.layout.clone(),
            index,
        }
    }

    /// A sprite showing frame `index` of this sheet.
    pub(crate) fn sprite(&self, index: usize) -> Sprite {
        Sprite::from_atlas_image(self.image.clone(), self.atlas(index))
    }

    /// A UI image showing frame `index` of this sheet.
    pub(crate) fn ui_image(&self, index: usize) -> ImageNode {
        ImageNode::from_atlas_image(self.image.clone(), self.atlas(index))
    }
}

impl SheetSource {
    fn parse(&self) -> Result<SheetManifest, ArtError> {
        ron::from_str(self.manifest).map_err(|source| ArtError::Manifest {
            sheet: self.name,
            source: Box::new(source),
        })
    }
}

impl TownCenterSource {
    fn parse(&self) -> Result<BuildingManifest, ArtError> {
        ron::from_str(self.manifest).map_err(|source| ArtError::Manifest {
            sheet: self.name,
            source: Box::new(source),
        })
    }
}

/// Every handle and clip the game's art needs, loaded once at startup so dressing an entity never
/// waits on a manifest.
#[derive(Resource, Debug)]
pub(crate) struct Art {
    pub(crate) ground: Handle<Image>,
    first_age: TownCenterArt,
    middle_age: TownCenterArt,
    pub(crate) flame: Sheet,
    pub(crate) burn: Clip,
    grunt: MonsterArt,
    brute: MonsterArt,
    scavenger: MonsterArt,
    villager: UnitArt,
    fighter: UnitArt,
    pub(crate) trees: Sheet,
    /// The tree sheet's frame for each of [`TREE_MIX`].
    pub(crate) tree_mix: [usize; TREE_MIX.len()],
    pub(crate) ores: Sheet,
    pub(crate) ore_frames: OreFrames,
    pub(crate) farm: Sheet,
    farm_site: usize,
    farm_field: usize,
    camps: Sheet,
    barracks: Sheet,
    palisade: Sheet,
    structure_frames: StructureFrames,
}

impl Art {
    pub(crate) const fn town_center(&self, age: Age) -> &TownCenterArt {
        match age {
            Age::First => &self.first_age,
            Age::Middle => &self.middle_age,
        }
    }

    pub(crate) const fn monster(&self, kind: MonsterKind) -> &MonsterArt {
        match kind {
            MonsterKind::Grunt => &self.grunt,
            MonsterKind::Brute => &self.brute,
            MonsterKind::Scavenger => &self.scavenger,
        }
    }

    pub(crate) const fn unit(&self, role: Role) -> &UnitArt {
        match role {
            Role::Villager => &self.villager,
            Role::Fighter => &self.fighter,
        }
    }

    pub(crate) const fn structure(&self, kind: Structure) -> &Sheet {
        match kind {
            Structure::MiningCamp | Structure::FoodStorage | Structure::LumberjackCamp => {
                &self.camps
            }
            Structure::Barracks => &self.barracks,
            Structure::Palisade => &self.palisade,
        }
    }

    /// The frame of [`Art::structure`]'s sheet that shows `building`: its staked-out site until it
    /// is built. `join` only matters to a palisade.
    pub(crate) fn structure_frame(&self, building: Building, join: Join) -> usize {
        self.structure_frames.frame(building, join)
    }

    /// A farm shows its staked-out site until it is built, then its field.
    pub(crate) fn farm_frame(&self, farm: Farm) -> usize {
        if farm.is_built() {
            self.farm_field
        } else {
            self.farm_site
        }
    }
}

/// The Town center in one age.
#[derive(Debug)]
pub(crate) struct TownCenterArt {
    pub(crate) image: Handle<Image>,
    pub(crate) anchor: Anchor,
    pub(crate) ground: Handle<Image>,
    pub(crate) ground_anchor: Anchor,
    /// Where each flame burns, relative to the building's centre, +y up.
    pub(crate) flames: Vec<Vec2>,
}

impl TownCenterArt {
    fn load(age: Age, asset_server: &AssetServer) -> Result<Self, ArtError> {
        let source = town_center_source(age);
        let manifest = source.parse()?;
        let place = |image: ImageManifest| anchor(image.width, image.height, image.origin);
        #[expect(
            clippy::cast_precision_loss,
            reason = "flame offsets are a few dozen pixels, exact in f32"
        )]
        let flames = manifest
            .flames
            .iter()
            .map(|&(x, y)| Vec2::new(x as f32, -y as f32))
            .collect();
        Ok(Self {
            image: asset_server.load(source.image),
            anchor: place(manifest.sprite),
            ground: asset_server.load(source.ground_image),
            ground_anchor: place(manifest.ground),
            flames,
        })
    }
}

#[derive(Debug)]
pub(crate) struct MonsterArt {
    pub(crate) sheet: Sheet,
    pub(crate) clips: MonsterClips,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct MonsterClips {
    pub(crate) idle: Clip,
    pub(crate) walk: Clip,
    pub(crate) attack: Clip,
    pub(crate) death: Clip,
}

impl MonsterClips {
    fn load(kind: MonsterKind) -> Result<Self, ArtError> {
        let source = monster_source(kind);
        let manifest = source.parse()?;
        Ok(Self {
            idle: manifest.clip(source.name, "idle")?,
            walk: manifest.clip(source.name, "walk")?,
            attack: manifest.clip(source.name, "attack")?,
            death: manifest.clip(source.name, "death")?,
        })
    }
}

#[derive(Debug)]
pub(crate) struct UnitArt {
    pub(crate) sheet: Sheet,
    pub(crate) clips: UnitClips,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct UnitClips {
    pub(crate) idle: Clip,
    walk: Clip,
    work: Clip,
    carry: Clip,
    farm: Clip,
    pub(crate) death: Clip,
}

impl UnitClips {
    fn load(role: Role) -> Result<Self, ArtError> {
        let source = unit_source(role);
        let manifest = source.parse()?;
        let walk = manifest.clip(source.name, "walk")?;
        let work = manifest.clip(source.name, "work")?;
        let (carry, farm) = match role {
            Role::Villager => (
                manifest.clip(source.name, "carry")?,
                manifest.clip(source.name, "farm")?,
            ),
            // It never gathers, so it was baked without a load or a hoe.
            Role::Fighter => (walk, work),
        };
        Ok(Self {
            idle: manifest.clip(source.name, "idle")?,
            walk,
            work,
            carry,
            farm,
            death: manifest.clip(source.name, "death")?,
        })
    }

    pub(crate) const fn for_activity(self, activity: Activity) -> Clip {
        match activity {
            Activity::Idle => self.idle,
            Activity::Walk => self.walk,
            Activity::Work => self.work,
            Activity::Farm => self.farm,
            Activity::Carry => self.carry,
        }
    }
}

/// How a palisade section meets the ones next to it: which way its stakes line up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Join {
    AlongX,
    AlongY,
    Corner,
}

/// Each building's frame in its own sheet.
#[derive(Debug, Clone, Copy)]
struct StructureFrames {
    camp_site: usize,
    mining_camp: usize,
    food_storage: usize,
    lumberjack_camp: usize,
    barracks_site: usize,
    barracks: usize,
    palisade_site: usize,
    palisade_x: usize,
    palisade_y: usize,
    palisade_corner: usize,
}

impl StructureFrames {
    fn load() -> Result<Self, ArtError> {
        let (camps, barracks, palisade) = (CAMPS.parse()?, BARRACKS.parse()?, PALISADE.parse()?);
        Ok(Self {
            camp_site: camps.still(CAMPS.name, "site")?,
            mining_camp: camps.still(CAMPS.name, "mining_camp")?,
            food_storage: camps.still(CAMPS.name, "food_storage")?,
            lumberjack_camp: camps.still(CAMPS.name, "lumberjack_camp")?,
            barracks_site: barracks.still(BARRACKS.name, "site")?,
            barracks: barracks.still(BARRACKS.name, "barracks")?,
            palisade_site: palisade.still(PALISADE.name, "site")?,
            palisade_x: palisade.still(PALISADE.name, "along_x")?,
            palisade_y: palisade.still(PALISADE.name, "along_y")?,
            palisade_corner: palisade.still(PALISADE.name, "corner")?,
        })
    }

    fn frame(self, building: Building, join: Join) -> usize {
        match (building.kind, building.is_built()) {
            (Structure::MiningCamp | Structure::FoodStorage | Structure::LumberjackCamp, false) => {
                self.camp_site
            }
            (Structure::MiningCamp, true) => self.mining_camp,
            (Structure::FoodStorage, true) => self.food_storage,
            (Structure::LumberjackCamp, true) => self.lumberjack_camp,
            (Structure::Barracks, false) => self.barracks_site,
            (Structure::Barracks, true) => self.barracks,
            (Structure::Palisade, false) => self.palisade_site,
            (Structure::Palisade, true) => match join {
                Join::AlongX => self.palisade_x,
                Join::AlongY => self.palisade_y,
                Join::Corner => self.palisade_corner,
            },
        }
    }
}

/// The ore sheet's frame for each kind an ore node holds.
#[derive(Debug, Clone, Copy)]
pub(crate) struct OreFrames {
    stone: usize,
    coal: usize,
    copper: usize,
    iron: usize,
    gold: usize,
}

impl OreFrames {
    fn load(manifest: &SheetManifest) -> Result<Self, ArtError> {
        Ok(Self {
            stone: manifest.still(ORES.name, "stone")?,
            coal: manifest.still(ORES.name, "coal")?,
            copper: manifest.still(ORES.name, "copper")?,
            iron: manifest.still(ORES.name, "iron")?,
            gold: manifest.still(ORES.name, "gold")?,
        })
    }

    /// `None` for what no ore node holds: food grows on farms, wood on trees.
    pub(crate) const fn frame(self, kind: ResourceKind) -> Option<usize> {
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

fn load_tree_mix() -> Result<[usize; TREE_MIX.len()], ArtError> {
    let trees = TREES.parse()?;
    let mut mix = [0; TREE_MIX.len()];
    for (frame, name) in mix.iter_mut().zip(TREE_MIX) {
        *frame = trees.still(TREES.name, name)?;
    }
    Ok(mix)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
pub(crate) fn load_art(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut layouts: ResMut<Assets<TextureAtlasLayout>>,
) -> Result {
    let mut sheet = |source: SheetSource| -> Result<Sheet, ArtError> {
        let manifest = source.parse()?;
        Ok(Sheet::load(
            &manifest,
            source.image,
            &asset_server,
            &mut layouts,
        ))
    };
    let mut monster = |kind| -> Result<MonsterArt, ArtError> {
        Ok(MonsterArt {
            sheet: sheet(monster_source(kind))?,
            clips: MonsterClips::load(kind)?,
        })
    };
    let (grunt, brute, scavenger) = (
        monster(MonsterKind::Grunt)?,
        monster(MonsterKind::Brute)?,
        monster(MonsterKind::Scavenger)?,
    );
    let mut unit = |role| -> Result<UnitArt, ArtError> {
        Ok(UnitArt {
            sheet: sheet(unit_source(role))?,
            clips: UnitClips::load(role)?,
        })
    };
    let (villager, fighter) = (unit(Role::Villager)?, unit(Role::Fighter)?);
    let farm = FARM.parse()?;
    commands.insert_resource(Art {
        ground: asset_server.load(GROUND_IMAGE),
        first_age: TownCenterArt::load(Age::First, &asset_server)?,
        middle_age: TownCenterArt::load(Age::Middle, &asset_server)?,
        flame: sheet(FLAME)?,
        burn: FLAME.parse()?.clip(FLAME.name, "burn")?,
        grunt,
        brute,
        scavenger,
        villager,
        fighter,
        trees: sheet(TREES)?,
        tree_mix: load_tree_mix()?,
        ores: sheet(ORES)?,
        ore_frames: OreFrames::load(&ORES.parse()?)?,
        farm: sheet(FARM)?,
        farm_site: farm.still(FARM.name, "site")?,
        farm_field: farm.still(FARM.name, "field")?,
        camps: sheet(CAMPS)?,
        barracks: sheet(BARRACKS)?,
        palisade: sheet(PALISADE)?,
        structure_frames: StructureFrames::load()?,
    });
    Ok(())
}

/// Clips and sizes other modules' tests check their own numbers against.
#[cfg(test)]
pub(crate) mod testing {
    use bevy::prelude::*;

    use super::{FLAME, MonsterClips, UnitClips, monster_source, unit_source};
    use crate::economy::Role;
    use crate::monsters::MonsterKind;

    pub(crate) fn monster_clips(kind: MonsterKind) -> MonsterClips {
        MonsterClips::load(kind).expect("the monster's sheet has every clip")
    }

    pub(crate) fn unit_clips(role: Role) -> UnitClips {
        UnitClips::load(role).expect("the unit's sheet has every clip")
    }

    /// How many frames each row of the monster's sheet holds.
    pub(crate) fn monster_columns(kind: MonsterKind) -> usize {
        let manifest = monster_source(kind).parse().expect("the manifest parses");
        usize::try_from(manifest.columns()).expect("a few dozen columns")
    }

    /// The rows of every unit's and monster's sheet, one per facing.
    pub(crate) fn figure_rows() -> Vec<usize> {
        MonsterKind::ALL
            .map(monster_source)
            .into_iter()
            .chain(Role::ALL.map(unit_source))
            .map(|source| {
                let manifest = source.parse().expect("the manifest parses");
                usize::try_from(manifest.directions).expect("eight rows")
            })
            .collect()
    }

    pub(crate) fn flame_frame_size() -> UVec2 {
        let flame = FLAME.parse().expect("the flame's manifest parses");
        UVec2::new(flame.frame_width, flame.frame_height)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use bevy::prelude::*;

    use super::testing::unit_clips;
    use super::{
        BARRACKS, CAMPS, FARM, FLAME, Join, MonsterClips, ORES, OreFrames, PALISADE, SheetSource,
        StructureFrames, TREES, UnitClips, anchor, load_tree_mix, monster_source,
        town_center_source, unit_source,
    };
    use crate::buildings::{Building, Structure};
    use crate::economy::{Activity, ResourceKind, Role};
    use crate::monsters::MonsterKind;
    use crate::run::{Age, Health};

    const PROPS: [SheetSource; 6] = [TREES, ORES, FARM, CAMPS, BARRACKS, PALISADE];

    /// Width and height from a PNG's header, which always opens with its `IHDR` chunk.
    fn png_size(image: &str) -> UVec2 {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join(image);
        let png = std::fs::read(&path).expect("the baked image is there");
        let field = |at: usize| {
            let bytes: [u8; 4] = png
                .get(at..at + 4)
                .and_then(|b| b.try_into().ok())
                .expect("a PNG header is 24 bytes long");
            u32::from_be_bytes(bytes)
        };
        UVec2::new(field(16), field(20))
    }

    fn built(kind: Structure) -> Building {
        let mut building = Building::site(kind);
        let mut health = Health::full(kind.stats().health);
        building.build(kind.stats().build_secs, &mut health);
        building
    }

    #[test]
    fn the_baked_manifests_hold_every_clip_the_game_plays() {
        for kind in MonsterKind::ALL {
            assert!(MonsterClips::load(kind).is_ok(), "{kind:?}");
        }
        for role in Role::ALL {
            assert!(UnitClips::load(role).is_ok(), "{role:?}");
        }
        let flame = FLAME.parse().expect("the flame's manifest parses");
        assert!(flame.clip(FLAME.name, "burn").is_ok());
        assert!(load_tree_mix().is_ok());
        assert!(StructureFrames::load().is_ok());
        let ores = ORES.parse().expect("the ores' manifest parses");
        let ores = OreFrames::load(&ores).expect("every ore has a heap");
        for kind in ResourceKind::ALL {
            let gathered_elsewhere = matches!(kind, ResourceKind::Food | ResourceKind::Wood);
            assert_eq!(ores.frame(kind).is_none(), gathered_elsewhere, "{kind:?}");
        }
        let farm = FARM.parse().expect("the farm's manifest parses");
        assert!(farm.still(FARM.name, "site").is_ok());
        assert!(farm.still(FARM.name, "field").is_ok());
        for prop in PROPS {
            let manifest = prop.parse().expect("the prop's manifest parses");
            assert_eq!(manifest.directions, 1, "{} faces one way", prop.name);
        }
    }

    #[test]
    fn the_town_center_burns_five_flames_in_every_age() {
        for age in Age::ALL {
            let manifest = town_center_source(age).parse().expect("it parses");
            assert_eq!(manifest.flames.len(), 5, "{age:?}");
        }
    }

    #[test]
    fn every_baked_image_matches_its_manifest() {
        let figures = MonsterKind::ALL
            .map(monster_source)
            .into_iter()
            .chain(Role::ALL.map(unit_source));
        for source in figures.chain(PROPS).chain([FLAME]) {
            let manifest = source.parse().expect("the manifest parses");
            assert_eq!(
                png_size(source.image),
                UVec2::new(
                    manifest.frame_width * manifest.columns(),
                    manifest.frame_height * manifest.directions
                ),
                "{}",
                source.name
            );
        }
        for age in Age::ALL {
            let source = town_center_source(age);
            let manifest = source.parse().expect("the manifest parses");
            for (image, layout) in [
                (source.image, manifest.sprite),
                (source.ground_image, manifest.ground),
            ] {
                assert_eq!(png_size(image), UVec2::new(layout.width, layout.height));
            }
        }
        assert_eq!(
            png_size(super::GROUND_IMAGE).as_vec2(),
            crate::world::GROUND_TILE_PX
        );
    }

    #[test]
    fn a_building_shows_its_site_until_it_is_built() {
        let frames = StructureFrames::load().expect("every building has its frames");
        for kind in Structure::ALL {
            let site = frames.frame(Building::site(kind), Join::AlongX);
            assert_ne!(site, frames.frame(built(kind), Join::AlongX), "{kind:?}");
        }
    }

    #[test]
    fn each_camp_and_each_palisade_join_has_its_own_look() {
        let frames = StructureFrames::load().expect("every building has its frames");
        let camps = [
            Structure::MiningCamp,
            Structure::FoodStorage,
            Structure::LumberjackCamp,
        ]
        .map(|kind| frames.frame(built(kind), Join::AlongX));
        let joins = [Join::AlongX, Join::AlongY, Join::Corner]
            .map(|join| frames.frame(built(Structure::Palisade), join));
        for looks in [camps, joins] {
            let [a, b, c] = looks;
            assert!(a != b && b != c && a != c, "{looks:?}");
        }
    }

    #[test]
    fn a_villager_shows_its_load_and_its_hoe_and_a_fighter_never_has_either() {
        let villager = unit_clips(Role::Villager);
        assert_ne!(
            villager.for_activity(Activity::Carry),
            villager.for_activity(Activity::Walk)
        );
        assert_ne!(
            villager.for_activity(Activity::Farm),
            villager.for_activity(Activity::Work)
        );
        let fighter = unit_clips(Role::Fighter);
        assert_eq!(
            fighter.for_activity(Activity::Carry),
            fighter.for_activity(Activity::Walk)
        );
    }

    #[test]
    fn the_anchor_puts_the_manifest_origin_on_the_entity() {
        assert_eq!(anchor(84, 72, (42, 54)).0, Vec2::new(0.0, -0.25));
        assert_eq!(anchor(100, 50, (0, 0)).0, Vec2::new(-0.5, 0.5));
    }
}
