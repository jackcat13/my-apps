//! Commanding the village with the mouse, the way real-time strategy games do: left-click a
//! villager or a fighter (or drag a box round several) to select them, right-click a tree, an ore
//! node, a farm or a construction site to set them working there, a monster to fight it, or the
//! ground to send them there. Select the Town center to train villagers, or a barracks to train
//! fighters; with villagers selected, the build buttons lay out a farm and whatever else the skills
//! bought let the player build. A palisade is laid by dragging a line, one section per metre.
//! A monster, a tree, an ore node or a building can be clicked too, to look at it. Whatever single
//! thing is selected, the panel gives its exact health: a tree's or ore node's is what it still
//! holds, a farm's grows as it is built and falls as it is reaped (`health_bar.rs` draws the rough share over anything worn
//! down). Also the stock readout down the left of the screen.
//!
//! Gameplay stays in `economy.rs` and `buildings.rs`: this module only turns clicks into their
//! messages ([`Order`], [`TrainVillager`], [`PlaceFarm`], [`PlaceBuilding`], [`TrainFighter`]). It
//! reads the cursor through a real `Window` and `Camera` and loads the pixel font, so like `hud.rs`
//! it is never added under `MinimalPlugins`; what it decides is in plain functions the tests call
//! directly.
//!
//! Hotkeys: `H` selects the Town center; `I` selects the next villager with nothing to do, and
//! brings the camera to it if it is out of sight; every command button has the letter [`Command::key`] gives
//! it; `Esc` cancels laying something out, or else clears the selection, or else opens the settings
//! (`settings.rs`), which list them all; and `Shift` adds to the selection or keeps laying things
//! out. The letters are the ones the keyboard prints, wherever it has them (`keys.rs`).
//!
//! The mouse cursor says what a click would do (`cursor.rs` draws it): a finger over a unit to
//! select, a sword over a monster the selected units can be sent at. With a villager selected, the
//! tree or ore node a right click would send it to is outlined (`highlight.rs`).

use bevy::ecs::query::QueryData;
use bevy::ecs::system::SystemParam;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui::{InteractionDisabled, Pressed};
use bevy::ui_widgets::{Activate, Button};
use bevy::window::PrimaryWindow;

use crate::balance::FIGHTER_COST;
use crate::buildings::{Building, FighterTraining, PlaceBuilding, Structure, TrainFighter};
use crate::camera::LookAt;
use crate::cursor::Cursor;
use crate::economy::{
    CARRY_CAPACITY, Cost, FARM_CELLS, FARM_COST, Farm, MAX_TRAINING_QUEUE, Order, PlaceFarm,
    ResourceKind, ResourceNode, Role, Route, Stock, Target, Task, TrainVillager, Training, Unit,
    VILLAGER_COST, site_fits,
};
use crate::highlight::AimedNode;
use crate::iso::{GroundPosition, Silhouette, to_ground, to_screen};
use crate::keys::Typed;
use crate::menu::{
    BUTTON_BEVEL, BUTTON_GAP, BUTTON_OUTLINE, BUTTON_PADDING, BUTTON_SIZE, ButtonState, PIXEL_FONT,
    UI_PX, text,
};
use crate::monsters::{Enemy, MonsterKind};
use crate::nav::{Footprint, NavGrid, building_footprint, cell_of};
use crate::palette::{EMBER2, EMBER5, ESSENCE3, MOSS2, PURPLE5, PURPLE6, VOID};
use crate::run::{AppState, BUILDING_FOOTPRINT_HALF_M, Fallen, Health, Simulation, TownCenter};
use crate::settings::SettingsMenu;
use crate::skills::{Stat, Upgrades};

/// The letter that selects the Town center.
const TOWN_CENTER_KEY: char = 'h';
/// The letter that selects the next villager with nothing to do.
const IDLE_KEY: char = 'i';

/// How far, in screen pixels, the cursor may move between pressing and releasing the left button
/// and still count as a click rather than a box drag.
const CLICK_SLOP_PX: f32 = 6.0;

/// A villager as drawn (`tools/art-rig/eot/assets/villager.py`): a body about 0.7 m across and
/// 1.8 m tall. A fighter has the same build.
const VILLAGER_SILHOUETTE: Silhouette = Silhouette {
    half_m: 0.35,
    height_m: 1.8,
};
/// A grunt as drawn (`tools/art-rig/eot/assets/grunt.py`): a hunched body about 0.8 m across and
/// 1.35 m tall.
const GRUNT_SILHOUETTE: Silhouette = Silhouette {
    half_m: 0.4,
    height_m: 1.35,
};
/// A brute as drawn (`tools/art-rig/eot/assets/brute.py`): broad, and about 2 m tall.
const BRUTE_SILHOUETTE: Silhouette = Silhouette {
    half_m: 0.65,
    height_m: 2.0,
};
/// The Scavenger as drawn (`tools/art-rig/eot/assets/scavenger.py`): about 2.5 m across its shoulders
/// and 7 m tall.
const SCAVENGER_SILHOUETTE: Silhouette = Silhouette {
    half_m: 1.25,
    height_m: 7.0,
};
/// How tall the Town center is picked above its base, in metres: between its hall's eaves
/// (2.12 m) and ridge (4.35 m) in `tools/art-rig/eot/assets/town_center.py`, so the open square
/// and the low sheds are not swept far past what is drawn.
const BUILDING_PICK_HEIGHT_M: f32 = 3.0;
/// The Town center as drawn: its square base swept straight up by [`BUILDING_PICK_HEIGHT_M`].
const BUILDING_SILHOUETTE: Silhouette = Silhouette {
    half_m: BUILDING_FOOTPRINT_HALF_M,
    height_m: BUILDING_PICK_HEIGHT_M,
};
/// A tree as drawn (`tools/art-rig/eot/assets/trees.py`): its crown fills about its cell and
/// stands about 4 m tall.
const TREE_SILHOUETTE: Silhouette = Silhouette {
    half_m: 0.5,
    height_m: 4.0,
};
/// An ore node as drawn (`tools/art-rig/eot/assets/ores.py`): a rock heap on its cell, about a
/// metre high.
const ORE_SILHOUETTE: Silhouette = Silhouette {
    half_m: 0.5,
    height_m: 1.0,
};
/// A farm as drawn (`tools/art-rig/eot/assets/farm.py`): its 3×3 m plot, with low crops on it.
const FARM_SILHOUETTE: Silhouette = Silhouette {
    half_m: 1.5,
    height_m: 0.4,
};

/// The camps as drawn (`tools/art-rig/eot/assets/camps.py`): 2×2 m, their roofs about 1.8 m up.
const CAMP_SILHOUETTE: Silhouette = Silhouette {
    half_m: 1.0,
    height_m: 1.6,
};
/// The barracks as drawn (`tools/art-rig/eot/assets/barracks.py`): 3×3 m under a tall roof.
const BARRACKS_SILHOUETTE: Silhouette = Silhouette {
    half_m: 1.5,
    height_m: 2.0,
};
/// A palisade section as drawn (`tools/art-rig/eot/assets/palisade.py`): a metre of stakes.
const PALISADE_SILHOUETTE: Silhouette = Silhouette {
    half_m: 0.5,
    height_m: 1.5,
};

/// The selection ring under a villager's feet, as half its width and height in screen pixels.
const RING_HALF_SIZE: Vec2 = Vec2::new(14.0, 7.0);

/// How opaque the dotted line from a selected villager to what it is busy with, and the cross on
/// that, are drawn: faint enough to read as a hint under the solid selection ring.
const TASK_ALPHA: f32 = 0.5;
/// The dotted line's dots and the gaps between them, in screen pixels along it.
const TASK_DOT_PX: f32 = 2.0;
const TASK_GAP_PX: f32 = 4.0;
/// How far each arm of the cross on a villager's target reaches from its centre, in metres along
/// the models' X/Y axes, so it lies flat on the ground like a footprint's outline.
const TASK_CROSS_ARM_M: f32 = 0.45;

/// The panel and the stock readout: the darkness they stand in, like the menu's column.
const PANEL_ALPHA: f32 = 0.82;
const PANEL_PADDING: f32 = 6.0 * UI_PX;
const PANEL_INSET: f32 = 6.0 * UI_PX;
/// The stock readout's top: below the run's clock (`hud.rs`).
const STOCK_TOP: f32 = 24.0 * UI_PX;
/// Between a resource's name and its amount, so the amounts line up.
const STOCK_NAME_WIDTH: f32 = 80.0 * UI_PX;
const STOCK_ROW_GAP: f32 = 2.0 * UI_PX;
/// Wider than the menu's buttons, to fit a building's name with its cost.
const COMMAND_WIDTH: f32 = 208.0 * UI_PX;

/// Marks what the player has selected: villagers, or one other thing on its own.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Selected;

/// Where the left button went down, on the world, while it is held to drag a box.
#[derive(Resource, Debug, Default)]
struct Drag(Option<Vec2>);

/// What the cursor is laying out, if anything.
#[derive(Resource, Debug, Default)]
struct Placing(Option<Plan>);

/// Something that can be laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Plan {
    Farm,
    Building(Structure),
}

impl Plan {
    const fn cost(self) -> &'static Cost {
        match self {
            Self::Farm => &FARM_COST,
            Self::Building(kind) => kind.stats().cost,
        }
    }

    /// What it would cover, laid out with the cursor over `ground`: centred on its cell, or on the
    /// corner of it nearest the cursor when it is an even number of cells across.
    fn footprint(self, ground: Vec2) -> Footprint {
        let cells = match self {
            Self::Farm => FARM_CELLS,
            Self::Building(kind) => kind.stats().cells,
        };
        let under = cell_of(ground) - IVec2::splat(cells / 2);
        let odd = cells % 2 == 1;
        let shifts = [IVec2::ZERO, IVec2::X, IVec2::Y, IVec2::ONE];
        let away = |site: Footprint| site.centre().distance_squared(ground);
        shifts
            .into_iter()
            .filter(|&shift| !odd || shift == IVec2::ZERO)
            .map(|shift| Footprint::square(under + shift, cells))
            .min_by(|&a, &b| away(a).total_cmp(&away(b)))
            .unwrap_or_else(|| Footprint::square(under, cells))
    }

    /// Whether it is laid out by dragging a line of sections rather than with one click.
    const fn is_line(self) -> bool {
        matches!(self, Self::Building(Structure::Palisade))
    }

    /// Every place it would stand, dragged from the ground point `from` to `to`.
    fn sites(self, from: Vec2, to: Vec2) -> Vec<Footprint> {
        if self.is_line() {
            line(cell_of(from), cell_of(to))
                .map(Footprint::cell)
                .collect()
        } else {
            vec![self.footprint(to)]
        }
    }
}

/// The cells of a wall from `from` to `to`: along X, then along Y, so that every section shares a
/// side with the next and nothing slips between two corners.
fn line(from: IVec2, to: IVec2) -> impl Iterator<Item = IVec2> {
    let step = (to - from).signum();
    let away = (to - from).abs();
    let along_x = (0..=away.x).map(move |i| from + IVec2::new(i * step.x, 0));
    let along_y = (1..=away.y).map(move |i| IVec2::new(to.x, from.y + i * step.y));
    along_x.chain(along_y)
}

/// A UI panel: clicks on it are not clicks on the world behind it.
#[derive(Component, Debug)]
struct BlocksWorld;

/// The panel holding the command buttons.
#[derive(Component, Debug)]
struct CommandPanel;

/// What a command button does.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum Command {
    TrainVillager,
    TrainFighter,
    LayOut(Plan),
}

impl Command {
    const ALL: [Self; 8] = [
        Self::TrainVillager,
        Self::TrainFighter,
        Self::LayOut(Plan::Farm),
        Self::LayOut(Plan::Building(Structure::LumberjackCamp)),
        Self::LayOut(Plan::Building(Structure::MiningCamp)),
        Self::LayOut(Plan::Building(Structure::FoodStorage)),
        Self::LayOut(Plan::Building(Structure::Barracks)),
        Self::LayOut(Plan::Building(Structure::Palisade)),
    ];

    /// What it trains or lays out.
    fn name(self) -> &'static str {
        match self {
            Self::TrainVillager => Role::Villager.name(),
            Self::TrainFighter => Role::Fighter.name(),
            Self::LayOut(Plan::Farm) => "Farm",
            Self::LayOut(Plan::Building(kind)) => kind.name(),
        }
    }

    fn label(self) -> String {
        let cost = match self {
            Self::TrainVillager => &VILLAGER_COST[..],
            Self::TrainFighter => FIGHTER_COST,
            Self::LayOut(plan) => plan.cost(),
        };
        let mut label = self.name().to_owned();
        for (kind, amount) in cost {
            label = format!("{label} {amount} {}", kind.name());
        }
        label.to_uppercase()
    }

    /// The letter that does the same as its button.
    const fn key(self) -> char {
        match self {
            Self::TrainVillager => 'v',
            Self::TrainFighter => 't',
            Self::LayOut(plan) => match plan {
                Plan::Farm => 'f',
                Plan::Building(kind) => match kind {
                    Structure::LumberjackCamp => 'l',
                    Structure::MiningCamp => 'm',
                    Structure::FoodStorage => 'o',
                    Structure::Barracks => 'b',
                    Structure::Palisade => 'p',
                },
            },
        }
    }

    /// Whether it applies to what is selected, with the skills bought.
    fn shown(self, selection: Selection, upgrades: &Upgrades) -> bool {
        match self {
            Self::TrainVillager => selection.building,
            Self::TrainFighter => {
                let barracks = Lone::Building {
                    kind: Structure::Barracks,
                    built: true,
                };
                selection.lone == Some(barracks) && upgrades.has(Stat::Fighter)
            }
            Self::LayOut(Plan::Farm) => selection.villagers > 0,
            Self::LayOut(Plan::Building(kind)) => {
                selection.villagers > 0 && upgrades.has(kind.unlocked_by())
            }
        }
    }

    /// Whether the stock lets it go ahead, and what trains there (if anything) has room for one
    /// more in its queue.
    fn ready(self, stock: &Stock, queued: u32) -> bool {
        match self {
            Self::TrainVillager => stock.can_afford(&VILLAGER_COST) && queued < MAX_TRAINING_QUEUE,
            Self::TrainFighter => stock.can_afford(FIGHTER_COST) && queued < MAX_TRAINING_QUEUE,
            Self::LayOut(plan) => stock.can_afford(plan.cost()),
        }
    }
}

/// Every letter that does something in a run, and what, for the settings to list.
pub(crate) fn shortcuts() -> impl Iterator<Item = (char, String)> {
    let commands = Command::ALL.into_iter().map(|command| {
        let verb = match command {
            Command::TrainVillager | Command::TrainFighter => "TRAIN",
            Command::LayOut(_) => "BUILD",
        };
        let does = format!("{verb} {}", command.name().to_uppercase());
        (command.key(), does)
    });
    let selects = [
        (TOWN_CENTER_KEY, "SELECT THE TOWN CENTER".to_owned()),
        (IDLE_KEY, "SELECT THE NEXT IDLE VILLAGER".to_owned()),
    ];
    selects.into_iter().chain(commands)
}

/// A command button's label, recoloured with the button's state.
#[derive(Component, Debug)]
struct CommandLabel;

/// Says what is selected, at the top of the panel.
#[derive(Component, Debug)]
struct SelectionText;

/// Gives the exact health of the one thing selected, when it has any.
#[derive(Component, Debug)]
struct HealthText;

/// Says how training goes in the building selected, or how far a site is built.
#[derive(Component, Debug)]
struct TrainingText;

/// The amount of one resource in the stock readout.
#[derive(Component, Debug)]
struct StockAmount(ResourceKind);

/// The count of villagers and fighters in the stock readout.
#[derive(Component, Debug)]
struct PopulationAmount;

/// Something selected on its own, other than the Town center.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lone {
    Monster(MonsterKind),
    Node(ResourceKind),
    Farm,
    Building { kind: Structure, built: bool },
}

impl Lone {
    fn describe(self) -> String {
        match self {
            Self::Monster(kind) => kind.name().to_uppercase(),
            Self::Node(ResourceKind::Wood) => "TREE".to_owned(),
            Self::Node(kind) => format!("{} NODE", kind.name().to_uppercase()),
            Self::Farm => "FARM".to_owned(),
            Self::Building { kind, .. } => kind.name().to_uppercase(),
        }
    }
}

/// What is selected, in short.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Selection {
    villagers: usize,
    fighters: usize,
    /// The Town center.
    building: bool,
    lone: Option<Lone>,
}

impl Selection {
    fn describe(self) -> String {
        if self.building {
            return "TOWN CENTER".to_owned();
        }
        if let Some(lone) = self.lone {
            return lone.describe();
        }
        [(self.villagers, "VILLAGER"), (self.fighters, "FIGHTER")]
            .into_iter()
            .filter(|&(count, _)| count > 0)
            .map(|(count, name)| format!("{count} {name}{}", if count == 1 { "" } else { "S" }))
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn is_empty(self) -> bool {
        self == Self::default()
    }
}

/// What a selected entity is, for [`selection`], and what the panel says of it.
#[derive(QueryData)]
struct Traits {
    unit: Option<&'static Unit>,
    town_center: Has<TownCenter>,
    enemy: Option<&'static Enemy>,
    node: Option<&'static ResourceNode>,
    farm: Option<&'static Farm>,
    building: Option<&'static Building>,
    training: Option<&'static FighterTraining>,
    health: Option<&'static Health>,
}

impl TraitsItem<'_, '_> {
    /// Which of the things selected on their own it is, if any.
    fn lone(&self) -> Option<Lone> {
        self.enemy
            .map(|enemy| Lone::Monster(enemy.kind))
            .or_else(|| self.node.map(|node| Lone::Node(node.kind)))
            .or_else(|| self.farm.map(|_| Lone::Farm))
            .or_else(|| {
                self.building.map(|building| Lone::Building {
                    kind: building.kind,
                    built: building.is_built(),
                })
            })
    }
}

type SelectedKinds<'w, 's> = Query<'w, 's, Traits, With<Selected>>;

/// Owns selecting and commanding villagers, the command panel and the stock readout. Added by
/// `lib::run` only: see the module doc comment.
#[derive(Debug, Default)]
pub struct ControlPlugin;

impl Plugin for ControlPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Drag>()
            .init_resource::<Placing>()
            .add_systems(OnEnter(AppState::InRun), (reset_control, spawn_control_ui))
            .add_systems(
                Update,
                (
                    deselect_fallen,
                    (hotkeys, left_click, right_click)
                        .chain()
                        .run_if(in_state(SettingsMenu::Closed)),
                    aim_cursor,
                    show_commands,
                    style_command_buttons,
                    update_texts,
                    draw_overlays,
                    draw_tasks,
                )
                    .chain()
                    .before(Simulation)
                    .run_if(in_state(AppState::InRun)),
            )
            .add_systems(OnExit(AppState::InRun), rest_cursor)
            .add_observer(on_command_activated);
    }
}

/// The cursor, where it points on the world, and the buttons and keys held.
#[derive(SystemParam)]
struct Pointer<'w, 's> {
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    cameras: Query<'w, 's, (&'static Camera, &'static GlobalTransform)>,
    panels: Query<'w, 's, &'static Hovered, With<BlocksWorld>>,
    mouse: Res<'w, ButtonInput<MouseButton>>,
    keys: Res<'w, ButtonInput<KeyCode>>,
}

impl Pointer<'_, '_> {
    /// The world point (screen pixels, +y up) under the cursor, if it is over the window.
    fn world(&self) -> Option<Vec2> {
        let window = self.windows.single().ok()?;
        let (camera, transform) = self.cameras.single().ok()?;
        let cursor = window.cursor_position()?;
        camera.viewport_to_world_2d(transform, cursor).ok()
    }

    /// Whether the cursor is over a panel rather than the world.
    fn over_ui(&self) -> bool {
        self.panels.iter().any(Hovered::get)
    }

    fn shift(&self) -> bool {
        self.keys
            .any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight])
    }
}

/// Of the things whose silhouette covers `cursor` (a world point), the one drawn in front: the
/// one standing nearest the camera.
fn frontmost<T>(
    cursor: Vec2,
    candidates: impl IntoIterator<Item = (T, Vec2, Silhouette)>,
) -> Option<T> {
    candidates
        .into_iter()
        .filter(|&(_, ground, shape)| shape.covers(cursor - to_screen(ground)))
        .max_by(|(_, a, _), (_, b, _)| a.y.total_cmp(&b.y))
        .map(|(thing, _, _)| thing)
}

/// What a left click can land on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pick {
    Unit(Entity),
    /// A grunt, a tree, an ore node or a farm: selected on its own.
    Lone(Entity),
    Building,
}

/// What a left click at `cursor` (a world point) lands on, each candidate given with where it
/// stands and its shape: the frontmost of the `units` (villagers and grunts) under it, or else of
/// what `stands` (the Town center, trees and ore nodes), or else of what lies `flat` (farms).
/// Units come first even when something is drawn in front of them, since `xray.rs` then draws
/// their silhouette over it, and that is what was clicked. Farms come last, as what stands on or
/// beside one is drawn over it.
fn clicked<T>(
    cursor: Vec2,
    units: impl IntoIterator<Item = (T, Vec2, Silhouette)>,
    stands: impl IntoIterator<Item = (T, Vec2, Silhouette)>,
    flat: impl IntoIterator<Item = (T, Vec2, Silhouette)>,
) -> Option<T> {
    frontmost(cursor, units)
        .or_else(|| frontmost(cursor, stands))
        .or_else(|| frontmost(cursor, flat))
}

/// Whether `ground` stands inside the box dragged between world points `a` and `b`.
fn in_box(a: Vec2, b: Vec2, ground: Vec2) -> bool {
    let screen = to_screen(ground);
    let min = a.min(b);
    let max = a.max(b);
    screen.cmpge(min).all() && screen.cmple(max).all()
}

/// The silhouette of a tree or ore node of `kind`.
const fn node_silhouette(kind: ResourceKind) -> Silhouette {
    match kind {
        ResourceKind::Wood => TREE_SILHOUETTE,
        ResourceKind::Food
        | ResourceKind::Stone
        | ResourceKind::Coal
        | ResourceKind::Copper
        | ResourceKind::Iron
        | ResourceKind::Gold => ORE_SILHOUETTE,
    }
}

/// The silhouette of a monster.
const fn monster_silhouette(kind: MonsterKind) -> Silhouette {
    match kind {
        MonsterKind::Grunt => GRUNT_SILHOUETTE,
        MonsterKind::Brute => BRUTE_SILHOUETTE,
        MonsterKind::Scavenger => SCAVENGER_SILHOUETTE,
    }
}

const fn building_silhouette(kind: Structure) -> Silhouette {
    match kind {
        Structure::MiningCamp | Structure::FoodStorage | Structure::LumberjackCamp => {
            CAMP_SILHOUETTE
        }
        Structure::Barracks => BARRACKS_SILHOUETTE,
        Structure::Palisade => PALISADE_SILHOUETTE,
    }
}

fn reset_control(mut drag: ResMut<Drag>, mut placing: ResMut<Placing>) {
    *drag = Drag::default();
    *placing = Placing::default();
}

/// Carries out a command, from its button or its key.
#[derive(SystemParam)]
struct CarryOut<'w, 's> {
    placing: ResMut<'w, Placing>,
    villagers: MessageWriter<'w, TrainVillager>,
    fighters: MessageWriter<'w, TrainFighter>,
    barracks: Query<'w, 's, Entity, (With<Selected>, With<FighterTraining>)>,
}

impl CarryOut<'_, '_> {
    fn run(&mut self, command: Command) {
        match command {
            Command::TrainVillager => {
                self.villagers.write(TrainVillager);
            }
            Command::TrainFighter => {
                for barracks in &self.barracks {
                    self.fighters.write(TrainFighter { barracks });
                }
            }
            Command::LayOut(plan) => self.placing.0 = Some(plan),
        }
    }
}

/// What decides which commands are offered and which can go ahead.
#[derive(SystemParam)]
struct Offer<'w, 's> {
    selected: SelectedKinds<'w, 's>,
    upgrades: Res<'w, Upgrades>,
    stock: Res<'w, Stock>,
    training: Res<'w, Training>,
}

impl Offer<'_, '_> {
    /// What is being trained at the building selected, if it trains anything.
    fn training(&self) -> Option<&Training> {
        self.selected.iter().find_map(|one| {
            if one.town_center {
                return Some(&*self.training);
            }
            one.training.map(|training| &training.0)
        })
    }

    fn shown(&self, command: Command) -> bool {
        command.shown(selection(&self.selected), &self.upgrades)
    }

    fn ready(&self, command: Command) -> bool {
        command.ready(&self.stock, self.training().map_or(0, |it| it.queued))
    }
}

/// What is selected, for the keys that change it.
#[derive(SystemParam)]
struct Choice<'w, 's> {
    commands: Commands<'w, 's>,
    selected: Query<'w, 's, Entity, With<Selected>>,
    town_center: Query<'w, 's, Entity, With<TownCenter>>,
    units: Query<'w, 's, (Entity, &'static Unit, &'static GroundPosition), Without<Fallen>>,
    look_at: MessageWriter<'w, LookAt>,
}

impl Choice<'_, '_> {
    fn clear(&mut self) {
        for entity in &self.selected {
            self.commands.entity(entity).remove::<Selected>();
        }
    }

    fn town_center(&mut self) {
        self.clear();
        for entity in &self.town_center {
            self.commands.entity(entity).insert(Selected);
        }
    }

    /// Selects the villager with nothing to do that comes after the one selected, and looks at it.
    /// `false`, leaving the selection alone, if they are all at work.
    fn next_idle(&mut self) -> bool {
        let idle = self
            .units
            .iter()
            .filter(|(_, unit, _)| unit.role == Role::Villager && unit.task == Task::Idle)
            .map(|(entity, ..)| entity);
        let Some(next) = next_after(self.selected.iter().max(), idle) else {
            return false;
        };
        self.clear();
        self.commands.entity(next).insert(Selected);
        if let Ok((.., ground)) = self.units.get(next) {
            self.look_at.write(LookAt(to_screen(ground.0)));
        }
        true
    }
}

/// The one of `candidates` that follows `last`, going round: the first again after the last.
fn next_after<T: Ord + Copy>(
    last: Option<T>,
    candidates: impl Iterator<Item = T> + Clone,
) -> Option<T> {
    candidates
        .clone()
        .filter(|&one| last.is_some_and(|last| one > last))
        .min()
        .or_else(|| candidates.min())
}

/// See the module doc comment.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn hotkeys(
    keys: Res<ButtonInput<KeyCode>>,
    typed: Res<Typed>,
    mut choice: Choice,
    offer: Offer,
    mut carry_out: CarryOut,
    mut drag: ResMut<Drag>,
    mut settings: ResMut<NextState<SettingsMenu>>,
) {
    if keys.just_pressed(KeyCode::Escape) {
        if carry_out.placing.0.take().is_some() {
            drag.0 = None;
        } else if !choice.selected.is_empty() {
            choice.clear();
        } else {
            // The button may be let go while the settings are open, where nothing would see it.
            drag.0 = None;
            settings.set(SettingsMenu::Open);
        }
    }
    if typed.has(TOWN_CENTER_KEY) {
        choice.town_center();
        carry_out.placing.0 = None;
        drag.0 = None;
    }
    if typed.has(IDLE_KEY) && choice.next_idle() {
        carry_out.placing.0 = None;
        drag.0 = None;
    }
    for command in Command::ALL {
        if typed.has(command.key()) && offer.shown(command) && offer.ready(command) {
            carry_out.run(command);
        }
    }
}

/// A monster that falls leaves the selection: there is nothing left of it to look at. (A spent tree
/// or node is despawned, which takes it out of the selection with it.)
fn deselect_fallen(mut commands: Commands, fallen: Query<Entity, (With<Fallen>, With<Selected>)>) {
    for entity in &fallen {
        commands.entity(entity).remove::<Selected>();
    }
}

/// What says whether something can be laid out under the cursor, while placing it.
#[derive(SystemParam)]
struct Ground<'w, 's> {
    placing: Res<'w, Placing>,
    grid: Res<'w, NavGrid>,
    stock: Res<'w, Stock>,
    farms: Query<'w, 's, &'static Footprint, With<Farm>>,
    enemies: Query<'w, 's, &'static GroundPosition, With<Enemy>>,
}

impl Ground<'_, '_> {
    /// Each of `sites`, with whether `plan` can go there: it fits, and the stock can pay for it
    /// after those before it.
    fn judge(&self, plan: Plan, sites: Vec<Footprint>) -> Vec<(Footprint, bool)> {
        let mut stock = self.stock.clone();
        sites
            .into_iter()
            .map(|site| {
                let fits = site_fits(&self.grid, self.farms.iter().copied(), site)
                    && !self.is_overrun(plan, site);
                (site, fits && stock.spend(plan.cost()))
            })
            .collect()
    }

    /// Whether a monster stands where a building would trap it. A farm is walked over.
    fn is_overrun(&self, plan: Plan, site: Footprint) -> bool {
        plan != Plan::Farm && self.enemies.iter().any(|at| site.contains(cell_of(at.0)))
    }
}

/// What a left click can select, and what is selected.
#[derive(SystemParam)]
struct Clickable<'w, 's> {
    units: Query<'w, 's, (Entity, &'static GroundPosition, Has<Selected>), With<Unit>>,
    things: Things<'w, 's>,
    building: Query<'w, 's, Entity, With<TownCenter>>,
    /// The thing selected on its own, if it is not the Town center.
    selected_lone: Query<'w, 's, Entity, (With<Selected>, LoneKinds)>,
}

/// Everything but units and the Town center that can be clicked, for either button.
#[derive(SystemParam)]
struct Things<'w, 's> {
    monsters: Query<'w, 's, (Entity, &'static GroundPosition, &'static Enemy)>,
    nodes: Query<'w, 's, (Entity, &'static GroundPosition, &'static ResourceNode)>,
    buildings: Query<'w, 's, (Entity, &'static GroundPosition, &'static Building)>,
    farms: Query<'w, 's, (Entity, &'static GroundPosition), With<Farm>>,
}

impl Things<'_, '_> {
    fn monsters(&self) -> impl Iterator<Item = (Entity, Vec2, Silhouette)> {
        self.monsters
            .iter()
            .map(|(entity, ground, enemy)| (entity, ground.0, monster_silhouette(enemy.kind)))
    }

    /// Trees, ore nodes and what the player has built.
    fn standing(&self) -> impl Iterator<Item = (Entity, Vec2, Silhouette)> {
        let nodes = self
            .nodes
            .iter()
            .map(|(entity, ground, node)| (entity, ground.0, node_silhouette(node.kind)));
        let buildings = self.buildings.iter().map(|(entity, ground, building)| {
            (entity, ground.0, building_silhouette(building.kind))
        });
        nodes.chain(buildings)
    }

    /// What a right click at `cursor` (a world point) sends the selected units to. A monster is
    /// picked over what it stands by, the way [`clicked`] picks units first.
    fn ordered(&self, cursor: Vec2) -> Option<Entity> {
        clicked(cursor, self.monsters(), self.standing(), self.flat())
    }

    fn flat(&self) -> impl Iterator<Item = (Entity, Vec2, Silhouette)> {
        self.farms
            .iter()
            .map(|(entity, ground)| (entity, ground.0, FARM_SILHOUETTE))
    }
}

/// What is only ever selected on its own, besides the Town center: see [`Lone`].
type LoneKinds = Or<(With<Enemy>, With<ResourceNode>, With<Farm>, With<Building>)>;

impl Clickable<'_, '_> {
    /// What a click at `cursor` (a world point) lands on.
    fn pick(&self, cursor: Vec2) -> Option<Pick> {
        let lone = |(entity, ground, shape)| (Pick::Lone(entity), ground, shape);
        let units = self
            .units
            .iter()
            .map(|(entity, ground, _)| (Pick::Unit(entity), ground.0, VILLAGER_SILHOUETTE));
        let building = self
            .building
            .iter()
            .map(|_| (Pick::Building, Vec2::ZERO, BUILDING_SILHOUETTE));
        clicked(
            cursor,
            units.chain(self.things.monsters().map(lone)),
            building.chain(self.things.standing().map(lone)),
            self.things.flat().map(lone),
        )
    }

    /// What is left selected on its own after a click on `target` (`None`: empty ground), unless
    /// that is the Town center. Such a thing is only ever selected on its own: picking anything
    /// else lets go of it, except a shift-click on empty ground, which changes nothing.
    fn kept_lone(&self, target: Option<Pick>, additive: bool) -> Option<Entity> {
        match target {
            Some(Pick::Lone(clicked)) => Some(clicked),
            None if additive => self.selected_lone.iter().next(),
            _ => None,
        }
    }

    fn selected_units(&self) -> Vec<Entity> {
        self.units
            .iter()
            .filter(|&(_, _, selected)| selected)
            .map(|(entity, _, _)| entity)
            .collect()
    }
}

/// The messages laying something out sends.
#[derive(SystemParam)]
struct Foreman<'w> {
    farms: MessageWriter<'w, PlaceFarm>,
    buildings: MessageWriter<'w, PlaceBuilding>,
}

impl Foreman<'_> {
    fn lay_out(&mut self, plan: Plan, sites: &[Footprint], builders: Vec<Entity>) {
        let mut corners = sites.iter().map(|site| site.min);
        match plan {
            Plan::Farm => {
                if let Some(min) = corners.next() {
                    self.farms.write(PlaceFarm { min, builders });
                }
            }
            Plan::Building(kind) => {
                self.buildings.write(PlaceBuilding {
                    kind,
                    sites: corners.collect(),
                    builders,
                });
            }
        }
    }
}

/// Left button: lays down what is being laid out (a palisade once the line dragged is let go);
/// otherwise selects what was clicked, or every unit in the box dragged.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn left_click(
    pointer: Pointer,
    mut commands: Commands,
    mut drag: ResMut<Drag>,
    mut placing: ResMut<Placing>,
    things: Clickable,
    mut foreman: Foreman,
) {
    let Some(cursor) = pointer.world() else {
        return;
    };
    if pointer.mouse.just_pressed(MouseButton::Left) && !pointer.over_ui() {
        drag.0 = Some(cursor);
    }
    if let Some(plan) = placing.0 {
        let laid = if plan.is_line() {
            pointer.mouse.just_released(MouseButton::Left)
        } else {
            pointer.mouse.just_pressed(MouseButton::Left)
        };
        if laid && let Some(from) = drag.0.take() {
            let sites = plan.sites(to_ground(from), to_ground(cursor));
            foreman.lay_out(plan, &sites, things.selected_units());
            if !pointer.shift() {
                placing.0 = None;
            }
        }
        return;
    }
    if !pointer.mouse.just_released(MouseButton::Left) {
        return;
    }
    let Some(start) = drag.0.take() else {
        return;
    };

    let additive = pointer.shift();
    let mut select = |entity: Entity, on: bool| {
        if on {
            commands.entity(entity).insert(Selected);
        } else {
            commands.entity(entity).remove::<Selected>();
        }
    };
    // `None` for a box drag.
    let target = (start.distance(cursor) <= CLICK_SLOP_PX).then(|| things.pick(cursor));
    // A box drag lets go of whatever was selected on its own.
    let kept_lone = target.and_then(|target| things.kept_lone(target, additive));
    for entity in &things.selected_lone {
        if Some(entity) != kept_lone {
            select(entity, false);
        }
    }
    if let Some(kept) = kept_lone {
        select(kept, true);
    }
    let Some(target) = target else {
        for (entity, ground, selected) in &things.units {
            select(
                entity,
                in_box(start, cursor, ground.0) || (additive && selected),
            );
        }
        for entity in &things.building {
            select(entity, false);
        }
        return;
    };

    match target {
        // A villager: on its own, or added to (or taken out of) the villagers already selected.
        Some(Pick::Unit(clicked)) => {
            for (entity, _, selected) in &things.units {
                let on = if entity == clicked {
                    !(additive && selected)
                } else {
                    additive && selected
                };
                select(entity, on);
            }
            for entity in &things.building {
                select(entity, false);
            }
        }
        // The Town center, or anything else on its own (seen to above).
        Some(Pick::Building | Pick::Lone(_)) => {
            for (entity, _, _) in &things.units {
                select(entity, false);
            }
            for entity in &things.building {
                select(entity, target == Some(Pick::Building));
            }
        }
        None if !additive => {
            for (entity, _, _) in &things.units {
                select(entity, false);
            }
            for entity in &things.building {
                select(entity, false);
            }
        }
        None => {}
    }
}

/// Right button: cancels laying something out; otherwise sends the selected units to fight the
/// monster clicked, to gather from (or build) what was clicked, or to the ground clicked.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Pointer holds Res<T>s, Bevy SystemParams; systems take them by value"
)]
fn right_click(
    pointer: Pointer,
    mut placing: ResMut<Placing>,
    mut drag: ResMut<Drag>,
    selected: Query<Entity, (With<Unit>, With<Selected>)>,
    things: Things,
    mut orders: MessageWriter<Order>,
) {
    if !pointer.mouse.just_pressed(MouseButton::Right) {
        return;
    }
    if placing.0.take().is_some() {
        drag.0 = None;
        return;
    }
    let Some(cursor) = pointer.world() else {
        return;
    };
    if pointer.over_ui() {
        return;
    }
    let villagers: Vec<Entity> = selected.iter().collect();
    if villagers.is_empty() {
        return;
    }
    let target = things
        .ordered(cursor)
        .map_or_else(|| Target::Ground(to_ground(cursor)), Target::Thing);
    orders.write(Order { villagers, target });
}

/// The cursor for pointing at `cursor` (a world point): a sword over one of the `monsters` when
/// there are units selected to send at it (`commanding`), as a right click would; otherwise a finger
/// over any monster or one of the player's `units`, as a left click would select it.
fn cursor_at(
    cursor: Vec2,
    commanding: bool,
    units: impl IntoIterator<Item = (Entity, Vec2, Silhouette)>,
    monsters: impl IntoIterator<Item = (Entity, Vec2, Silhouette)>,
) -> Cursor {
    if frontmost(cursor, monsters).is_some() {
        if commanding {
            Cursor::Sword
        } else {
            Cursor::Finger
        }
    } else if frontmost(cursor, units).is_some() {
        Cursor::Finger
    } else {
        Cursor::Pointer
    }
}

/// Picks the cursor: the plain pointer over a panel, while laying something out and with the settings
/// open, and otherwise what [`cursor_at`] says. Likewise the tree or ore node to outline: the one a
/// right click would send the selected villagers to.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn aim_cursor(
    pointer: Pointer,
    placing: Res<Placing>,
    settings: Res<State<SettingsMenu>>,
    things: Clickable,
    selected: Query<&Unit, With<Selected>>,
    mut cursor: ResMut<Cursor>,
    mut aimed_node: ResMut<AimedNode>,
) {
    let on_the_world =
        *settings.get() == SettingsMenu::Closed && placing.0.is_none() && !pointer.over_ui();
    let spot = pointer.world().filter(|_| on_the_world);
    let gathering = selected.iter().any(|unit| unit.role == Role::Villager);
    let node = spot
        .filter(|_| gathering)
        .and_then(|at| things.things.ordered(at))
        .filter(|&thing| things.things.nodes.contains(thing));
    aimed_node.set_if_neq(AimedNode(node));
    let aimed = spot.map(|at| {
        let commanding = things.units.iter().any(|(_, _, selected)| selected);
        let units = things
            .units
            .iter()
            .map(|(entity, ground, _)| (entity, ground.0, VILLAGER_SILHOUETTE));
        cursor_at(at, commanding, units, things.things.monsters())
    });
    cursor.set_if_neq(aimed.unwrap_or_default());
}

/// The screens outside a run only ever show the plain pointer, and outline nothing.
fn rest_cursor(mut cursor: ResMut<Cursor>, mut aimed_node: ResMut<AimedNode>) {
    cursor.set_if_neq(Cursor::default());
    aimed_node.set_if_neq(AimedNode::default());
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "On<E> and ResMut<T> are Bevy SystemParams (observer trigger, resource handle); \
               taken by value, not by reference"
)]
fn on_command_activated(event: On<Activate>, buttons: Query<&Command>, mut carry_out: CarryOut) {
    if let Ok(&command) = buttons.get(event.entity) {
        carry_out.run(command);
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn spawn_control_ui(mut commands: Commands, asset_server: Res<AssetServer>) {
    let font = asset_server.load(PIXEL_FONT);

    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(STOCK_TOP),
                left: Val::Px(PANEL_INSET),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(STOCK_ROW_GAP),
                padding: UiRect::all(Val::Px(PANEL_PADDING)),
                ..default()
            },
            BackgroundColor(VOID.with_alpha(PANEL_ALPHA)),
            BlocksWorld,
            Hovered::default(),
            DespawnOnExit(AppState::InRun),
        ))
        .with_children(|readout| {
            for kind in ResourceKind::ALL {
                readout.spawn(Node::default()).with_children(|row| {
                    row.spawn((
                        text(&font, &kind.name().to_uppercase(), PURPLE5),
                        Node {
                            width: Val::Px(STOCK_NAME_WIDTH),
                            ..default()
                        },
                    ));
                    row.spawn((text(&font, "0", EMBER5), StockAmount(kind)));
                });
            }
            readout.spawn(Node::default()).with_children(|row| {
                row.spawn((
                    text(&font, "PEOPLE", PURPLE5),
                    Node {
                        width: Val::Px(STOCK_NAME_WIDTH),
                        ..default()
                    },
                ));
                row.spawn((text(&font, "0", EMBER5), PopulationAmount));
            });
        });

    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                bottom: Val::Px(PANEL_INSET),
                left: Val::Px(PANEL_INSET),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(BUTTON_GAP),
                padding: UiRect::all(Val::Px(PANEL_PADDING + BUTTON_OUTLINE)),
                display: Display::None,
                ..default()
            },
            BackgroundColor(VOID.with_alpha(PANEL_ALPHA)),
            BlocksWorld,
            Hovered::default(),
            CommandPanel,
            DespawnOnExit(AppState::InRun),
        ))
        .with_children(|panel| {
            panel.spawn((text(&font, "", PURPLE6), SelectionText));
            panel.spawn((text(&font, "", PURPLE5), HealthText));
            panel.spawn((text(&font, "", PURPLE5), TrainingText));
            for command in Command::ALL {
                let look = ButtonState::Idle.look();
                panel
                    .spawn((
                        Button,
                        command,
                        Hovered::default(),
                        Node {
                            width: Val::Px(COMMAND_WIDTH),
                            height: Val::Px(BUTTON_SIZE.y),
                            align_items: AlignItems::Center,
                            border: UiRect::all(Val::Px(BUTTON_BEVEL)),
                            padding: UiRect::horizontal(Val::Px(BUTTON_PADDING)),
                            display: Display::None,
                            ..default()
                        },
                        Outline::new(Val::Px(BUTTON_OUTLINE), Val::ZERO, VOID),
                        BackgroundColor(look.fill),
                        look.bevel(),
                    ))
                    .with_children(|button| {
                        button.spawn((text(&font, &command.label(), look.label), CommandLabel));
                    });
            }
        });
}

/// Shows the panel while something is selected, with the buttons that apply to it, and disables
/// the ones the stock can't pay for.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn show_commands(
    mut commands: Commands,
    offer: Offer,
    mut panel: Query<&mut Node, (With<CommandPanel>, Without<Command>)>,
    mut buttons: Query<(Entity, &Command, &mut Node, Has<InteractionDisabled>)>,
) {
    let display = |shown: bool| if shown { Display::Flex } else { Display::None };
    for mut node in &mut panel {
        let shown = display(!selection(&offer.selected).is_empty());
        if node.display != shown {
            node.display = shown;
        }
    }
    for (entity, &command, mut node, disabled) in &mut buttons {
        let shown = display(offer.shown(command));
        if node.display != shown {
            node.display = shown;
        }
        let ready = offer.ready(command);
        if ready && disabled {
            commands.entity(entity).remove::<InteractionDisabled>();
        } else if !ready && !disabled {
            commands.entity(entity).insert(InteractionDisabled);
        }
    }
}

fn selection(selected: &SelectedKinds) -> Selection {
    selected.iter().fold(Selection::default(), |sum, one| {
        let is = |role| usize::from(one.unit.is_some_and(|unit| unit.role == role));
        Selection {
            villagers: sum.villagers + is(Role::Villager),
            fighters: sum.fighters + is(Role::Fighter),
            building: sum.building || one.town_center,
            lone: sum.lone.or_else(|| one.lone()),
        }
    })
}

/// Draws the command buttons like the menu's.
#[expect(
    clippy::type_complexity,
    reason = "a Bevy query tuple reads clearly as-is; a type alias would just hide the With \
               filter at the call site"
)]
fn style_command_buttons(
    mut buttons: Query<
        (
            &Hovered,
            Has<Pressed>,
            Has<InteractionDisabled>,
            &mut BackgroundColor,
            &mut BorderColor,
            &Children,
        ),
        With<Command>,
    >,
    mut labels: Query<&mut TextColor, With<CommandLabel>>,
) {
    for (hovered, pressed, disabled, mut fill, mut bevel, children) in &mut buttons {
        let look = ButtonState::of(disabled, hovered.get(), pressed).look();
        fill.set_if_neq(BackgroundColor(look.fill));
        bevel.set_if_neq(look.bevel());
        for child in children.iter() {
            if let Ok(mut label) = labels.get_mut(child) {
                label.set_if_neq(TextColor(look.label));
            }
        }
    }
}

/// What the readout and the panel's lines say.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
#[expect(
    clippy::type_complexity,
    reason = "a Bevy query tuple reads clearly as-is; a type alias would just hide the With/\
               Without filters at the call site"
)]
fn update_texts(
    offer: Offer,
    villagers: Query<(), With<Unit>>,
    mut amounts: Query<(&mut Text, &StockAmount)>,
    mut population: Query<&mut Text, (With<PopulationAmount>, Without<StockAmount>)>,
    mut lines: Query<
        (&mut Text, Has<SelectionText>, Has<HealthText>),
        (
            Or<(With<SelectionText>, With<HealthText>, With<TrainingText>)>,
            Without<StockAmount>,
            Without<PopulationAmount>,
        ),
    >,
) {
    for (mut text, amount) in &mut amounts {
        set_text(&mut text, offer.stock.get(amount.0).to_string());
    }
    for mut text in &mut population {
        set_text(&mut text, villagers.iter().count().to_string());
    }
    let single = offer.selected.single().ok();
    let health = single.as_ref().map_or_else(String::new, |one| {
        health_line(one.health.copied(), one.node.copied(), one.farm.copied())
    });
    let site = single.and_then(|one| one.building.copied());
    let loads = load_line(offer.selected.iter().filter_map(|one| one.unit));
    for (mut text, is_selection, is_health) in &mut lines {
        let line = if is_selection {
            selection(&offer.selected).describe()
        } else if is_health {
            health.clone()
        } else if loads.is_empty() {
            progress_line(offer.training(), site)
        } else {
            loads.clone()
        };
        set_text(&mut text, line);
    }
}

/// The exact health of the one thing selected, from its [`Health`], or else what a tree or ore
/// `node` still holds, or how far a `farm` is built. Rounded up, so it reads 0 only once it is
/// gone.
fn health_line(health: Option<Health>, node: Option<ResourceNode>, farm: Option<Farm>) -> String {
    if let Some(node) = node {
        let Health { current, max } = node.health();
        return format!("{} {current}/{max}", node.kind.name().to_uppercase());
    }
    let Some(Health { current, max }) = health.or_else(|| farm.map(Farm::health)) else {
        return String::new();
    };
    format!("HP {}/{}", current.max(0.0).ceil(), max.ceil())
}

/// What the villagers among the selected `units` have gathered and not yet brought back: for one,
/// out of what it can carry (`WOOD 6/10`); for several, the total of each resource.
fn load_line<'a>(units: impl Iterator<Item = &'a Unit>) -> String {
    let villagers: Vec<&Unit> = units.filter(|unit| unit.role == Role::Villager).collect();
    let loads = villagers.iter().filter_map(|unit| unit.carrying);
    let lines: Vec<String> = ResourceKind::ALL
        .into_iter()
        .filter_map(|kind| {
            let of_kind = loads.clone().filter(|load| load.kind == kind);
            let amount: u32 = of_kind.map(|load| load.amount).sum();
            let name = kind.name().to_uppercase();
            match villagers.len() {
                _ if amount == 0 => None,
                1 => Some(format!("{name} {amount}/{CARRY_CAPACITY}")),
                _ => Some(format!("{name} {amount}")),
            }
        })
        .collect();
    if lines.is_empty() && !villagers.is_empty() {
        return "CARRYING NOTHING".to_owned();
    }
    lines.join("  ")
}

fn set_text(text: &mut Mut<Text>, line: String) {
    if text.0 != line {
        text.0 = line;
    }
}

/// How far the building selected is built if it is a `site`, or how its `training` is going while
/// something is queued there.
fn progress_line(training: Option<&Training>, site: Option<Building>) -> String {
    if let Some(site) = site.filter(|site| !site.is_built()) {
        return format!("BUILDING {:.0}%", (site.progress() * 100.0).floor());
    }
    let Some(training) = training.filter(|training| training.queued > 0) else {
        return String::new();
    };
    format!(
        "TRAINING {} {:.0}%",
        training.queued,
        training.progress() * 100.0
    )
}

/// Rings under the selected units (or monster), the outline of the selected building, tree, ore
/// node or farm, the box being dragged and what is being laid out.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
#[expect(
    clippy::type_complexity,
    reason = "a Bevy query tuple reads clearly as-is; a type alias would just hide the With \
               filter at the call site"
)]
fn draw_overlays(
    mut gizmos: Gizmos,
    pointer: Pointer,
    drag: Res<Drag>,
    around: Ground,
    selected: Query<
        (
            Option<&GroundPosition>,
            Option<&Footprint>,
            Has<TownCenter>,
            Option<&Enemy>,
        ),
        With<Selected>,
    >,
) {
    for (ground, footprint, building, enemy) in &selected {
        if building {
            outline(&mut gizmos, building_footprint(), EMBER5);
        } else if let Some(&footprint) = footprint {
            outline(&mut gizmos, footprint, EMBER5);
        } else if let Some(ground) = ground {
            // In the tint `xray.rs` gives monsters, so it reads as theirs, not the village's.
            let (colour, half_m) = enemy.map_or((EMBER5, VILLAGER_SILHOUETTE.half_m), |enemy| {
                (ESSENCE3, monster_silhouette(enemy.kind).half_m)
            });
            let ring = RING_HALF_SIZE * (half_m / GRUNT_SILHOUETTE.half_m).max(1.0);
            gizmos.ellipse_2d(to_screen(ground.0), ring, colour);
        }
    }
    let Some(cursor) = pointer.world() else {
        return;
    };
    if let Some(plan) = around.placing.0 {
        let from = drag.0.unwrap_or(cursor);
        let sites = plan.sites(to_ground(from), to_ground(cursor));
        for (footprint, fits) in around.judge(plan, sites) {
            outline(&mut gizmos, footprint, if fits { MOSS2 } else { EMBER2 });
        }
    } else if let Some(start) = drag.0
        && start.distance(cursor) > CLICK_SLOP_PX
    {
        gizmos.rect_2d(start.midpoint(cursor), (cursor - start).abs(), PURPLE6);
    }
}

/// For each selected villager that is busy, a faint dotted line from its ring to what it works on
/// (the tree, ore node or farm it gathers from, the farm it builds, the grunt it fights, or where it
/// is walking to), and a faint cross on that, so what it is doing reads at a glance.
fn draw_tasks(
    mut gizmos: Gizmos,
    selected: Query<(&Unit, &Route, &GroundPosition), With<Selected>>,
    places: Query<&GroundPosition>,
) {
    let colour = EMBER5.with_alpha(TASK_ALPHA);
    let mut crossed: Vec<Vec2> = Vec::new();
    for (villager, route, ground) in &selected {
        let Some(target) = task_target(villager.task, route, |thing| {
            places.get(thing).ok().map(|place| place.0)
        }) else {
            continue;
        };
        let (from, to) = (to_screen(ground.0), to_screen(target));
        for (a, b) in dots(ring_edge(from, to), to) {
            gizmos.line_2d(a, b, colour);
        }
        if !crossed.contains(&target) {
            crossed.push(target);
            for [a, b] in cross_arms(target) {
                gizmos.line_2d(to_screen(a), to_screen(b), colour);
            }
        }
    }
}

/// The ground point a villager busy with `task` works toward: what it gathers from or builds (its
/// ground point from `place`), or the end of its walk. `None` when it is idle, or what it works
/// on is gone.
fn task_target(task: Task, route: &Route, place: impl Fn(Entity) -> Option<Vec2>) -> Option<Vec2> {
    match task {
        Task::Idle => None,
        Task::Walk => route.0.back().copied(),
        Task::Gather { target, .. } => place(target),
        Task::Build { site } => place(site),
        Task::Attack { enemy } => place(enemy),
    }
}

/// Where the line from a villager standing at screen point `centre` toward `toward` leaves its
/// selection ring, so the line doesn't cross its feet. `toward` itself if that lies inside the
/// ring, leaving no line to draw.
fn ring_edge(centre: Vec2, toward: Vec2) -> Vec2 {
    let offset = toward - centre;
    let scaled = offset / RING_HALF_SIZE;
    let reach = scaled.length();
    if reach <= 1.0 {
        return toward;
    }
    centre + offset / reach
}

/// The dots of a dotted line from `from` to `to` (screen points), each [`TASK_DOT_PX`] long with
/// [`TASK_GAP_PX`] between them, the first starting at `from` and none running past `to`.
fn dots(from: Vec2, to: Vec2) -> impl Iterator<Item = (Vec2, Vec2)> {
    let length = from.distance(to);
    let direction = (to - from).normalize_or_zero();
    let step = TASK_DOT_PX + TASK_GAP_PX;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a non-negative on-screen length over a few pixels: far below u32::MAX"
    )]
    let count = (length / step).ceil() as u32;
    (0..count).map(move |index| {
        #[expect(
            clippy::cast_precision_loss,
            reason = "a dot count along one screen-sized line: far below 2^24"
        )]
        let start = index as f32 * step;
        let end = (start + TASK_DOT_PX).min(length);
        (from + direction * start, from + direction * end)
    })
}

/// The two arms of the cross marking `centre` (a ground point), as ground-point pairs along the
/// models' X/Y axes: a diagonal cross on screen lying flat on the ground.
fn cross_arms(centre: Vec2) -> [[Vec2; 2]; 2] {
    let x_axis = Vec2::new(1.0, 1.0).normalize() * TASK_CROSS_ARM_M;
    let y_axis = Vec2::new(1.0, -1.0).normalize() * TASK_CROSS_ARM_M;
    [
        [centre - x_axis, centre + x_axis],
        [centre - y_axis, centre + y_axis],
    ]
}

/// The diamond `footprint` covers on screen.
fn outline(gizmos: &mut Gizmos, footprint: Footprint, colour: Color) {
    let [a, b, c, d] = footprint.corners().map(to_screen);
    gizmos.linestrip_2d([a, b, c, d, a], colour);
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::*;
    use bevy::window::PrimaryWindow;

    use core::f32::consts::{FRAC_1_SQRT_2, SQRT_2};

    use super::{
        BUILDING_PICK_HEIGHT_M, BUILDING_SILHOUETTE, COMMAND_WIDTH, Command, FARM_SILHOUETTE,
        GRUNT_SILHOUETTE, IDLE_KEY, Lone, ORE_SILHOUETTE, PANEL_INSET, PANEL_PADDING, Placing,
        Plan, RING_HALF_SIZE, STOCK_NAME_WIDTH, STOCK_ROW_GAP, STOCK_TOP, Selected, Selection,
        SettingsMenu, Silhouette, TASK_CROSS_ARM_M, TASK_DOT_PX, TASK_GAP_PX, TOWN_CENTER_KEY,
        TREE_SILHOUETTE, VILLAGER_SILHOUETTE, aim_cursor, clicked, cross_arms, cursor_at,
        deselect_fallen, dots, draw_overlays, draw_tasks, frontmost, health_line, hotkeys, in_box,
        left_click, line, load_line, next_after, progress_line, rest_cursor, right_click,
        ring_edge, show_commands, style_command_buttons, task_target, update_texts,
    };
    use crate::buildings::{Building, Structure};
    use crate::cursor::Cursor;
    use crate::economy::{
        CARRY_CAPACITY, FARM_CELLS, Farm, Leg, Load, MAX_TRAINING_QUEUE, Order, ResourceKind,
        ResourceNode, Role, Route, Stock, Target, Task, Training, Unit,
    };
    use crate::highlight::AimedNode;
    use crate::iso::{GroundPosition, PX_PER_M_UP, square_distance, to_screen};
    use crate::keys::Layout;
    use crate::menu::{BUTTON_BEVEL, BUTTON_PADDING, UI_PX};
    use crate::monsters::MonsterKind;
    use crate::nav::{Footprint, cell_centre, cell_of};
    use crate::run::AppState;
    use crate::run::{BUILDING_FOOTPRINT_HALF_M, Health};
    use crate::skills::{Stat, Upgrades};
    use crate::testing::{frames, go_to, press, whole_game};

    #[test]
    fn a_busy_villager_points_at_what_it_works_on_or_where_it_walks() {
        let mut world = World::new();
        let tree = world.spawn_empty().id();
        let site = world.spawn_empty().id();
        let felled = world.spawn_empty().id();
        let place = |thing: Entity| {
            if thing == tree {
                Some(Vec2::new(3.0, 1.0))
            } else if thing == site {
                Some(Vec2::new(-4.0, 2.0))
            } else {
                None
            }
        };
        let route = Route([Vec2::new(1.0, 1.0), Vec2::new(5.0, 6.0)].into());
        let gather = |target| Task::Gather {
            target,
            kind: ResourceKind::Wood,
            leg: Leg::Back,
        };

        assert_eq!(task_target(Task::Idle, &route, place), None);
        assert_eq!(
            task_target(Task::Walk, &route, place),
            Some(Vec2::new(5.0, 6.0)),
            "a walk points at where it ends"
        );
        assert_eq!(
            task_target(gather(tree), &route, place),
            Some(Vec2::new(3.0, 1.0)),
            "a gatherer points at its tree even while carrying a load home"
        );
        assert_eq!(
            task_target(Task::Build { site }, &route, place),
            Some(Vec2::new(-4.0, 2.0))
        );
        assert_eq!(
            task_target(Task::Attack { enemy: tree }, &route, place),
            Some(Vec2::new(3.0, 1.0)),
            "a fighter points at its grunt, not at where its chase leads"
        );
        assert_eq!(task_target(gather(felled), &route, place), None);
        assert_eq!(task_target(Task::Walk, &Route::default(), place), None);
    }

    #[test]
    fn the_line_is_dotted_from_its_start_and_stops_at_its_end() {
        let from = Vec2::new(10.0, 5.0);
        let to = Vec2::new(10.0 + 13.0, 5.0);
        let drawn: Vec<_> = dots(from, to).collect();
        let step = TASK_DOT_PX + TASK_GAP_PX;
        assert_eq!(drawn.len(), 3, "13 px holds dots at 0, 6 and 12 px");
        assert_eq!(drawn[0], (from, from + Vec2::X * TASK_DOT_PX));
        assert_eq!(drawn[1].0, from + Vec2::X * step);
        assert_eq!(
            drawn[2],
            (from + Vec2::X * 2.0 * step, to),
            "the last dot is cut at the end"
        );
        assert_eq!(dots(to, to).count(), 0, "no line, no dots");
    }

    #[test]
    fn the_line_leaves_from_the_edge_of_the_selection_ring() {
        let centre = Vec2::new(100.0, -40.0);
        assert_eq!(
            ring_edge(centre, centre + Vec2::new(200.0, 0.0)),
            centre + Vec2::new(RING_HALF_SIZE.x, 0.0)
        );
        assert_eq!(
            ring_edge(centre, centre + Vec2::new(0.0, -50.0)),
            centre + Vec2::new(0.0, -RING_HALF_SIZE.y)
        );
        let inside = centre + Vec2::new(3.0, 1.0);
        assert_eq!(
            ring_edge(centre, inside),
            inside,
            "nothing to draw inside the ring"
        );
    }

    #[test]
    fn the_cross_lies_flat_on_the_ground_round_its_target() {
        let centre = Vec2::new(7.5, -2.5);
        for [a, b] in cross_arms(centre) {
            assert!(
                (a.midpoint(b) - centre).length() < 1e-5,
                "each arm is centred on it"
            );
            for end in [a, b] {
                let reach = square_distance(end - centre);
                assert!((reach - TASK_CROSS_ARM_M).abs() < 1e-5, "{reach}");
            }
            let on_screen = to_screen(b) - to_screen(a);
            assert!(
                on_screen.x.abs() > 1.0 && on_screen.y.abs() > 1.0,
                "an arm runs along a footprint's edge, diagonally on screen: {on_screen}"
            );
        }
    }

    #[test]
    fn the_thing_in_front_is_picked_when_two_overlap() {
        // A tree just behind a villager: its trunk shows over the villager's head.
        let villager = Vec2::new(0.0, 1.0);
        let tree = Vec2::new(0.0, 0.0);
        let candidates = [
            ("tree", tree, TREE_SILHOUETTE),
            ("villager", villager, VILLAGER_SILHOUETTE),
        ];

        assert_eq!(frontmost(to_screen(villager), candidates), Some("villager"));
        // High above the villager's head, only the tree's crown is there.
        let crown = to_screen(tree) + Vec2::new(0.0, 3.5 * crate::iso::PX_PER_M_UP);
        assert_eq!(frontmost(crown, candidates), Some("tree"));
        assert_eq!(frontmost(to_screen(Vec2::new(5.0, 5.0)), candidates), None);
    }

    /// The Town center as a candidate for [`clicked`].
    const BUILDING: [(&str, Vec2, super::Silhouette); 1] =
        [("building", Vec2::ZERO, BUILDING_SILHOUETTE)];

    #[test]
    fn a_villager_behind_the_building_is_picked_through_its_wall() {
        // Standing just behind the building: its body is drawn over by the wall.
        let behind = Vec2::new(0.0, -3.0);
        let body = to_screen(behind) + Vec2::new(0.0, 0.9 * crate::iso::PX_PER_M_UP);
        assert!(
            BUILDING_SILHOUETTE.covers(body),
            "the click lands on the wall too"
        );

        let units = [("villager", behind, VILLAGER_SILHOUETTE)];
        assert_eq!(clicked(body, units, BUILDING, []), Some("villager"));
        // Anywhere else on the wall, the building is picked.
        let wall = Vec2::new(40.0, 60.0);
        assert_eq!(clicked(wall, units, BUILDING, []), Some("building"));
        assert_eq!(
            clicked(to_screen(Vec2::new(9.0, 9.0)), units, BUILDING, []),
            None
        );
    }

    #[test]
    fn a_grunt_is_picked_like_a_villager_in_front_of_it_or_the_wall() {
        let grunt = Vec2::new(4.0, 0.5);
        let villager = Vec2::new(4.0, 0.0);
        let units = [
            ("villager", villager, VILLAGER_SILHOUETTE),
            ("grunt", grunt, GRUNT_SILHOUETTE),
        ];
        // The grunt stands a little nearer the camera: its body is drawn over the villager's legs.
        let body = to_screen(grunt) + Vec2::new(0.0, 0.5 * PX_PER_M_UP);
        assert_eq!(clicked(body, units, BUILDING, []), Some("grunt"));
        // Above the grunt's head, only the villager is there.
        let head = to_screen(villager) + Vec2::new(0.0, 1.6 * PX_PER_M_UP);
        assert_eq!(clicked(head, units, BUILDING, []), Some("villager"));
    }

    #[test]
    fn a_tree_is_picked_over_the_farm_beside_it_and_a_villager_over_both() {
        let farm = Vec2::new(10.0, 10.0);
        // In the cell just behind the farm's back corner, so the front of its base is drawn over
        // the plot.
        let tree = farm - Vec2::new(0.0, 2.0 * SQRT_2);
        let stands = [("tree", tree, TREE_SILHOUETTE)];
        let flat = [("farm", farm, FARM_SILHOUETTE)];
        let trunk = to_screen(tree) - Vec2::new(0.0, 6.0);
        assert!(FARM_SILHOUETTE.covers(trunk - to_screen(farm)));
        assert!(TREE_SILHOUETTE.covers(trunk - to_screen(tree)));
        assert_eq!(clicked(trunk, [], stands, flat), Some("tree"));
        assert_eq!(clicked(to_screen(farm), [], stands, flat), Some("farm"));
        let units = [("villager", farm, VILLAGER_SILHOUETTE)];
        assert_eq!(
            clicked(to_screen(farm), units, stands, flat),
            Some("villager")
        );
    }

    #[test]
    fn the_building_is_picked_where_it_is_drawn_and_nowhere_else() {
        let corner = SQRT_2 * BUILDING_FOOTPRINT_HALF_M;
        let front = to_screen(Vec2::new(0.0, corner));
        let right = to_screen(Vec2::new(corner, 0.0));
        let top = Vec2::new(0.0, BUILDING_PICK_HEIGHT_M * PX_PER_M_UP - front.y);

        assert!(BUILDING_SILHOUETTE.covers(Vec2::ZERO));
        assert!(BUILDING_SILHOUETTE.covers(front + Vec2::Y));
        assert!(!BUILDING_SILHOUETTE.covers(front - Vec2::Y));
        assert!(BUILDING_SILHOUETTE.covers(right - Vec2::X));
        assert!(!BUILDING_SILHOUETTE.covers(right + Vec2::X));
        assert!(BUILDING_SILHOUETTE.covers(top - Vec2::Y));
        assert!(!BUILDING_SILHOUETTE.covers(top + Vec2::Y));
    }

    #[test]
    fn a_farm_is_picked_across_its_whole_plot() {
        let farm = Vec2::new(3.0, 2.0);
        let corner = to_screen(farm) + Vec2::new(1.3 * 32.0 * core::f32::consts::SQRT_2, 0.0);
        assert_eq!(
            frontmost(corner, [((), farm, FARM_SILHOUETTE)]),
            Some(()),
            "near the plot's right corner"
        );
        assert_eq!(
            frontmost(
                to_screen(farm) + Vec2::new(0.0, 2.0 * 32.0),
                [((), farm, ORE_SILHOUETTE)]
            ),
            None
        );
    }

    #[test]
    fn a_farm_is_picked_by_the_plot_it_stands_on() {
        assert_eq!(
            FARM_SILHOUETTE.half_m * 2.0,
            f32::from(u8::try_from(FARM_CELLS).unwrap())
        );
    }

    #[test]
    fn a_box_takes_in_what_stands_inside_it_dragged_either_way() {
        let a = Vec2::new(-100.0, 50.0);
        let b = Vec2::new(100.0, -50.0);
        let inside = Vec2::new(1.0, 1.0);
        let outside = Vec2::new(10.0, 0.0);

        assert!(in_box(a, b, inside));
        assert!(in_box(b, a, inside));
        assert!(!in_box(a, b, outside));
    }

    #[test]
    fn a_farm_is_laid_out_round_the_cell_under_the_cursor() {
        let cursor = cell_centre(IVec2::new(200, 210));
        let site = Plan::Farm.footprint(cursor);
        assert_eq!(site.min, IVec2::new(199, 209));
        assert_eq!(site.max - site.min, IVec2::splat(FARM_CELLS - 1));
    }

    fn nothing_bought() -> Upgrades {
        Upgrades::of(&[], &[])
    }

    /// Everything the skill tree unlocks.
    fn everything_bought() -> Upgrades {
        let mut unlocks: Vec<Stat> = Structure::ALL.map(Structure::unlocked_by).to_vec();
        unlocks.push(Stat::Fighter);
        Upgrades::of(&unlocks, &[])
    }

    fn looking_at(lone: Lone) -> Selection {
        Selection {
            lone: Some(lone),
            ..Selection::default()
        }
    }

    fn offered(selection: Selection, upgrades: &Upgrades) -> Vec<Command> {
        Command::ALL
            .into_iter()
            .filter(|command| command.shown(selection, upgrades))
            .collect()
    }

    #[test]
    fn the_panel_offers_what_applies_to_the_selection() {
        let building = Selection {
            building: true,
            ..Selection::default()
        };
        let villagers = Selection {
            villagers: 2,
            ..Selection::default()
        };
        let farm = Command::LayOut(Plan::Farm);
        assert_eq!(
            offered(building, &nothing_bought()),
            [Command::TrainVillager]
        );
        assert_eq!(offered(villagers, &nothing_bought()), [farm]);
        assert!(Selection::default().is_empty());
        assert_eq!(building.describe(), "TOWN CENTER");
        assert_eq!(villagers.describe(), "2 VILLAGERS");
    }

    #[test]
    fn villagers_are_offered_each_building_once_its_skill_is_bought() {
        let villagers = Selection {
            villagers: 1,
            ..Selection::default()
        };
        let fighters = Selection {
            fighters: 1,
            ..Selection::default()
        };
        for kind in Structure::ALL {
            let bought = Upgrades::of(&[kind.unlocked_by()], &[]);
            assert_eq!(
                offered(villagers, &bought),
                Command::ALL
                    .into_iter()
                    .filter(|&command| {
                        command == Command::LayOut(Plan::Farm)
                            || command == Command::LayOut(Plan::Building(kind))
                    })
                    .collect::<Vec<_>>()
            );
            assert!(
                offered(fighters, &bought).is_empty(),
                "fighters don't build"
            );
        }
    }

    #[test]
    fn a_barracks_offers_fighters_once_it_is_built() {
        let barracks = |built| {
            looking_at(Lone::Building {
                kind: Structure::Barracks,
                built,
            })
        };
        let upgrades = everything_bought();
        assert_eq!(offered(barracks(true), &upgrades), [Command::TrainFighter]);
        assert_eq!(offered(barracks(false), &upgrades), Vec::<Command>::new());
        assert_eq!(barracks(true).describe(), "BARRACKS");
    }

    #[test]
    fn what_is_only_looked_at_is_named_and_offered_nothing() {
        let camp = Lone::Building {
            kind: Structure::MiningCamp,
            built: true,
        };
        for (lone, name) in [
            (Lone::Monster(MonsterKind::Grunt), "GRUNT"),
            (Lone::Monster(MonsterKind::Brute), "BRUTE"),
            (Lone::Monster(MonsterKind::Scavenger), "THE SCAVENGER"),
            (Lone::Node(ResourceKind::Wood), "TREE"),
            (Lone::Node(ResourceKind::Copper), "COPPER NODE"),
            (Lone::Farm, "FARM"),
            (camp, "MINING CAMP"),
        ] {
            let selection = looking_at(lone);
            assert!(!selection.is_empty());
            assert_eq!(selection.describe(), name);
            assert_eq!(
                offered(selection, &everything_bought()),
                Vec::<Command>::new()
            );
        }
    }

    #[test]
    fn villagers_and_fighters_are_counted_apart() {
        let both = Selection {
            villagers: 1,
            fighters: 3,
            ..Selection::default()
        };
        assert_eq!(both.describe(), "1 VILLAGER 3 FIGHTERS");
    }

    #[test]
    fn every_command_has_its_own_key_and_a_label_that_fits_its_button() {
        let room = (COMMAND_WIDTH - 2.0 * (BUTTON_PADDING + BUTTON_BEVEL)) / UI_PX / 8.0;
        for (i, command) in Command::ALL.into_iter().enumerate() {
            let camera = [Layout::Qwerty, Layout::Azerty].map(Layout::camera_keys);
            let key = command.key();
            assert!(key.is_ascii_lowercase() && ![TOWN_CENTER_KEY, IDLE_KEY].contains(&key));
            let moves_the_camera = camera
                .iter()
                .any(|keys| keys.contains(key.to_ascii_uppercase()));
            assert!(!moves_the_camera, "{command:?}");
            let earlier = &Command::ALL[..i];
            assert!(earlier.iter().all(|other| other.key() != command.key()));
            let label = command.label();
            let length = u16::try_from(label.len()).expect("a short label");
            assert!(f32::from(length) <= room, "{label} is over {room} letters");
        }
        assert_eq!(Command::TrainVillager.label(), "VILLAGER 50 FOOD");
        assert_eq!(Command::TrainFighter.label(), "FIGHTER 80 FOOD 40 WOOD");
    }

    #[test]
    fn the_cursor_shows_what_a_click_would_do() {
        let unit = (
            Entity::from_raw_u32(1).expect("an id"),
            Vec2::ZERO,
            VILLAGER_SILHOUETTE,
        );
        let grunt = (
            Entity::from_raw_u32(2).expect("an id"),
            Vec2::new(6.0, 0.0),
            GRUNT_SILHOUETTE,
        );
        let over = |thing: (Entity, Vec2, Silhouette)| to_screen(thing.1) + Vec2::new(0.0, 10.0);
        for commanding in [false, true] {
            let at = |cursor| cursor_at(cursor, commanding, [unit], [grunt]);
            assert_eq!(at(over(unit)), Cursor::Finger);
            assert_eq!(at(Vec2::new(0.0, -300.0)), Cursor::Pointer);
            let enemy = if commanding {
                Cursor::Sword
            } else {
                Cursor::Finger
            };
            assert_eq!(at(over(grunt)), enemy);
        }
    }

    #[test]
    fn the_tree_outlined_is_the_one_a_right_click_sends_villagers_to() {
        let mut app = whole_game(0);
        go_to(&mut app, AppState::InRun);
        let world = app.world_mut();
        let villager = world
            .query_filtered::<Entity, With<Unit>>()
            .iter(world)
            .next()
            .expect("a run starts with villagers");
        // Two trees whose crowns overlap, clear of everything else near the middle of the view.
        let nodes: Vec<Entity> = world
            .query_filtered::<Entity, With<ResourceNode>>()
            .iter(world)
            .collect();
        for node in nodes {
            world.despawn(node);
        }
        let tree = ResourceNode {
            kind: ResourceKind::Wood,
            remaining: 60,
        };
        let middle = Vec2::new(6.0, 3.0);
        let [_behind, in_front] = [Vec2::ZERO, Vec2::new(0.0, 2.0)].map(|by| {
            let ground = middle + by;
            let footprint = Footprint::cell(cell_of(ground));
            world.spawn((tree, footprint, GroundPosition(ground))).id()
        });
        let (camera, transform) = world
            .query::<(&Camera, &GlobalTransform)>()
            .single(world)
            .expect("one camera");
        let over_both = to_screen(middle) + Vec2::new(0.0, 40.0);
        let cursor = camera
            .world_to_viewport(transform, over_both.extend(0.0))
            .expect("in view");
        world
            .query_filtered::<&mut Window, With<PrimaryWindow>>()
            .single_mut(world)
            .expect("the game's window")
            .set_cursor_position(Some(cursor));

        let aimed = |app: &mut App| {
            app.update();
            app.world().resource::<AimedNode>().0
        };
        assert_eq!(aimed(&mut app), None, "nobody to send");
        app.world_mut().entity_mut(villager).insert(Selected);
        assert_eq!(aimed(&mut app), Some(in_front));

        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Right);
        // Input is cleared at the start of a frame, so the click is played on its own.
        app.world_mut()
            .run_system_once(right_click)
            .expect("the click is played");
        let orders = app.world().resource::<Messages<Order>>();
        let ordered = orders.iter_current_update_messages().last();
        assert!(
            ordered.is_some_and(
                |order| matches!(order.target, Target::Thing(tree) if tree == in_front)
            ),
            "{ordered:?}"
        );

        app.world_mut().resource_mut::<Placing>().0 = Some(Plan::Farm);
        assert_eq!(aimed(&mut app), None, "a right click would cancel the farm");
    }

    #[test]
    fn escape_cancels_then_deselects_then_opens_the_settings() {
        let mut app = whole_game(0);
        go_to(&mut app, AppState::InRun);
        let villager = app
            .world_mut()
            .query_filtered::<Entity, With<Unit>>()
            .iter(app.world())
            .next()
            .expect("a run starts with villagers");
        app.world_mut().entity_mut(villager).insert(Selected);
        press(&mut app, KeyCode::KeyF, "f");
        assert!(app.world().resource::<Placing>().0.is_some());
        let mut escape = || {
            press(&mut app, KeyCode::Escape, "");
            app.update();
            let world = app.world();
            (
                world.resource::<Placing>().0.is_some(),
                world.get::<Selected>(villager).is_some(),
                *world.resource::<State<SettingsMenu>>().get(),
            )
        };

        assert_eq!(escape(), (false, true, SettingsMenu::Closed));
        assert_eq!(escape(), (false, false, SettingsMenu::Closed));
        assert_eq!(escape(), (false, false, SettingsMenu::Open));
    }

    #[test]
    fn the_idle_shortcut_goes_round_the_villagers_with_nothing_to_do() {
        let mut app = whole_game(0);
        go_to(&mut app, AppState::InRun);
        let mut units = app.world_mut().query_filtered::<Entity, With<Unit>>();
        let mut villagers: Vec<Entity> = units.iter(app.world()).collect();
        villagers.sort_unstable();
        let [first, busy, last] = villagers[..] else {
            panic!("a run starts with three villagers");
        };
        let set_task = |app: &mut App, one, task| {
            app.world_mut()
                .get_mut::<Unit>(one)
                .expect("a villager")
                .task = task;
        };
        let next = |app: &mut App| {
            press(app, KeyCode::KeyI, "i");
            let mut selected = app.world_mut().query_filtered::<Entity, With<Selected>>();
            selected.iter(app.world()).collect::<Vec<_>>()
        };
        set_task(&mut app, busy, Task::Walk);
        // Nothing to walk to would leave it idle at once.
        app.world_mut()
            .get_mut::<Route>(busy)
            .expect("a villager")
            .0 = [Vec2::splat(30.0)].into();

        for expected in [first, last, first] {
            assert_eq!(next(&mut app), [expected]);
        }
        let mut unit = app.world_mut().get_mut::<Unit>(first).expect("a villager");
        unit.role = Role::Fighter;
        assert_eq!(next(&mut app), [last], "a fighter is not a villager");
        assert_eq!(next(&mut app), [last], "the only one left");
    }

    #[test]
    fn the_next_one_comes_after_the_last_and_goes_round() {
        let next = |last| next_after(last, [5, 2, 9].into_iter());
        assert_eq!(next(None), Some(2));
        assert_eq!(next(Some(2)), Some(5));
        assert_eq!(next(Some(3)), Some(5), "one that has found work since");
        assert_eq!(next(Some(9)), Some(2));
        assert_eq!(next_after(Some(1), core::iter::empty()), None);
    }

    #[test]
    fn the_panel_says_what_the_selected_villagers_carry() {
        let carrying = |kind, amount| {
            let mut unit = Unit::default();
            unit.carrying = Some(Load { kind, amount });
            unit
        };
        let wood = carrying(ResourceKind::Wood, 6);
        let food = carrying(ResourceKind::Food, 3);
        let mut fighter = Unit::default();
        fighter.role = Role::Fighter;
        assert_eq!(
            load_line([&wood].into_iter()),
            format!("WOOD 6/{CARRY_CAPACITY}")
        );
        assert_eq!(
            load_line([&Unit::default()].into_iter()),
            "CARRYING NOTHING"
        );
        let several = load_line([&wood, &food, &wood, &fighter].into_iter());
        assert!(
            several.contains("WOOD 12") && several.contains("FOOD 3"),
            "{several}"
        );
        assert_eq!(load_line([&fighter].into_iter()), "");
        assert_eq!(load_line(core::iter::empty()), "");
    }

    #[test]
    fn no_shortcut_works_with_the_settings_open() {
        let mut app = whole_game(0);
        go_to(&mut app, AppState::InRun);
        press(&mut app, KeyCode::Escape, "");
        app.update();
        press(&mut app, KeyCode::KeyH, "h");
        frames(&mut app, 2);
        let mut selected = app.world_mut().query_filtered::<(), With<Selected>>();
        assert_eq!(selected.iter(app.world()).count(), 0);

        press(&mut app, KeyCode::Escape, "");
        app.update();
        press(&mut app, KeyCode::KeyH, "h");
        frames(&mut app, 2);
        let mut selected = app.world_mut().query_filtered::<(), With<Selected>>();
        assert_eq!(selected.iter(app.world()).count(), 1);
    }

    #[test]
    fn a_wall_runs_along_one_axis_then_the_other_with_no_gap() {
        let (from, to) = (IVec2::new(5, 5), IVec2::new(2, 7));
        let cells: Vec<IVec2> = line(from, to).collect();
        assert_eq!(cells.first(), Some(&from));
        assert_eq!(cells.last(), Some(&to));
        assert_eq!(cells.len(), 6);
        for pair in cells.windows(2) {
            assert_eq!((pair[1] - pair[0]).abs().element_sum(), 1, "{pair:?}");
        }
        assert_eq!(line(from, from).collect::<Vec<_>>(), [from]);
    }

    #[test]
    fn a_camp_is_laid_out_under_the_cursor() {
        let camp = Plan::Building(Structure::MiningCamp);
        for cursor in [Vec2::new(20.2, 7.9), Vec2::new(-3.4, 0.6)] {
            let off = camp.footprint(cursor).centre() - cursor;
            assert!(off.length() <= FRAC_1_SQRT_2, "{off} off the cursor");
        }
    }

    /// Bevy refuses, by panicking, a system whose parameters clash, and only does so once it first
    /// runs: which here would be in the game, as these need a window.
    #[test]
    fn no_control_system_asks_for_the_same_thing_twice() {
        fn check<M>(world: &mut World, system: impl IntoSystem<(), (), M>) {
            IntoSystem::into_system(system).initialize(world);
        }
        let mut world = World::new();
        check(&mut world, deselect_fallen);
        check(&mut world, hotkeys);
        check(&mut world, left_click);
        check(&mut world, right_click);
        check(&mut world, aim_cursor);
        check(&mut world, rest_cursor);
        check(&mut world, show_commands);
        check(&mut world, style_command_buttons);
        check(&mut world, update_texts);
        check(&mut world, draw_overlays);
        check(&mut world, draw_tasks);
    }

    #[test]
    fn the_exact_health_is_given_for_one_thing_with_health() {
        assert_eq!(
            health_line(Some(Health::full(200.0)), None, None),
            "HP 200/200"
        );
        let hit = Health {
            current: 182.5,
            max: 200.0,
        };
        assert_eq!(
            health_line(Some(hit), None, None),
            "HP 183/200",
            "rounded up while standing"
        );
        let gone = Health {
            current: -5.0,
            max: 20.0,
        };
        assert_eq!(health_line(Some(gone), None, None), "HP 0/20");
        assert_eq!(health_line(None, None, None), "");
    }

    #[test]
    fn a_tree_or_node_gives_what_it_still_holds_and_a_farm_how_far_it_is_built() {
        let tree = ResourceNode {
            kind: ResourceKind::Wood,
            remaining: 41,
        };
        assert_eq!(
            health_line(None, Some(tree), None),
            format!("WOOD 41/{}", ResourceKind::Wood.per_node())
        );
        assert_eq!(
            health_line(None, None, Some(Farm::default())),
            "HP 1/100",
            "a bare site"
        );
        assert_eq!(
            health_line(
                None,
                None,
                Some(Farm {
                    progress: 0.5,
                    reaped: 0
                })
            ),
            "HP 50/100"
        );
        assert_eq!(
            health_line(
                None,
                None,
                Some(Farm {
                    progress: 1.0,
                    reaped: 0
                })
            ),
            "HP 100/100"
        );
    }

    #[test]
    fn a_run_starts_able_to_train_and_to_farm() {
        let stock = Stock::default();
        for command in [Command::TrainVillager, Command::LayOut(Plan::Farm)] {
            assert!(command.ready(&stock, 0), "{command:?}");
        }
        assert!(!Command::TrainVillager.ready(&stock, MAX_TRAINING_QUEUE));
    }

    #[test]
    fn training_is_shown_for_what_has_something_queued_and_progress_for_a_site() {
        let mut training = Training::default();
        assert_eq!(progress_line(Some(&training), None), "");
        training.queued = 2;
        assert_eq!(progress_line(Some(&training), None), "TRAINING 2 0%");
        assert_eq!(progress_line(None, None), "");

        let mut camp = Building::site(Structure::MiningCamp);
        let stats = Structure::MiningCamp.stats();
        let mut health = Health::full(stats.health);
        camp.build(stats.build_secs / 2.0, &mut health);
        assert_eq!(progress_line(None, Some(camp)), "BUILDING 50%");
        camp.build(stats.build_secs, &mut health);
        assert_eq!(progress_line(None, Some(camp)), "");
    }

    #[test]
    fn every_size_is_whole_pixels_of_the_font() {
        for size in [
            PANEL_PADDING,
            PANEL_INSET,
            STOCK_TOP,
            STOCK_NAME_WIDTH,
            STOCK_ROW_GAP,
            COMMAND_WIDTH,
        ] {
            assert_eq!(size % UI_PX, 0.0, "{size} px is off the {UI_PX} px grid");
        }
    }
}
