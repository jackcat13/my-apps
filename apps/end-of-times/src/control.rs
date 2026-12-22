//! Commanding the village with the mouse, the way real-time strategy games do: left-click a
//! villager (or drag a box round several) to select them, right-click a tree, an ore node or a
//! farm to set them gathering there, or the ground to send them there. Select the Town center
//! to train villagers; with villagers selected, the farm button lays out a farm for them to build.
//! A grunt, a tree, an ore node or a farm can be clicked too, to look at it. Whatever single thing
//! is selected, the panel gives its exact health: a tree's or ore node's is what it still holds, a
//! farm's grows as it is built (`health_bar.rs` draws the rough share over anything worn down).
//! Also the stock readout down the left of the screen.
//!
//! Gameplay stays in `economy.rs`: this module only turns clicks into its messages ([`Order`],
//! [`TrainVillager`], [`PlaceFarm`]). It reads the cursor through a real `Window` and `Camera`
//! and loads the pixel font, so like `hud.rs` it is never added under `MinimalPlugins`; what it
//! decides is in plain functions the tests call directly.
//!
//! Hotkeys: `H` selects the Town center, `V` trains a villager there, `F` starts laying out a
//! farm, `Esc` cancels the farm or clears the selection, and `Shift` adds to the selection or keeps
//! laying out farms.

use bevy::ecs::system::SystemParam;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui::{InteractionDisabled, Pressed};
use bevy::ui_widgets::{Activate, Button};
use bevy::window::PrimaryWindow;

use crate::economy::{
    FARM_CELLS, FARM_COST, Farm, MAX_TRAINING_QUEUE, Order, PlaceFarm, ResourceKind, ResourceNode,
    Route, Stock, Target, Task, TrainVillager, Training, VILLAGER_COST, Villager, farm_fits,
};
use crate::iso::{GroundPosition, Silhouette, to_ground, to_screen};
use crate::menu::{
    BUTTON_BEVEL, BUTTON_GAP, BUTTON_OUTLINE, BUTTON_PADDING, BUTTON_SIZE, ButtonState, PIXEL_FONT,
    UI_PX, text,
};
use crate::nav::{Footprint, NavGrid, building_footprint, cell_of};
use crate::palette::{EMBER2, EMBER5, ESSENCE3, MOSS2, PURPLE5, PURPLE6, VOID};
use crate::run::{
    AppState, BUILDING_FOOTPRINT_HALF_M, Enemy, Fallen, Health, Simulation, TownCenter,
};

/// How far, in screen pixels, the cursor may move between pressing and releasing the left button
/// and still count as a click rather than a box drag.
const CLICK_SLOP_PX: f32 = 6.0;

/// A villager as drawn (`tools/art-rig/eot/assets/villager.py`): a body about 0.7 m across and
/// 1.8 m tall.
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

/// Marks what the player has selected: villagers, or one other thing on its own.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Selected;

/// Where the left button went down, on the world, while it is held to drag a box.
#[derive(Resource, Debug, Default)]
struct Drag(Option<Vec2>);

/// Whether the cursor is laying out a farm.
#[derive(Resource, Debug, Default)]
struct PlacingFarm(bool);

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
    BuildFarm,
}

impl Command {
    const ALL: [Self; 2] = [Self::TrainVillager, Self::BuildFarm];

    fn label(self) -> &'static str {
        match self {
            Self::TrainVillager => "VILLAGER 50 FOOD",
            Self::BuildFarm => "FARM 60 WOOD",
        }
    }

    /// Whether it applies to what is selected.
    fn shown(self, selection: Selection) -> bool {
        match self {
            Self::TrainVillager => selection.building,
            Self::BuildFarm => selection.villagers > 0,
        }
    }

    /// Whether the stock (and the training queue) let it go ahead.
    fn ready(self, stock: &Stock, training: &Training) -> bool {
        match self {
            Self::TrainVillager => {
                stock.can_afford(&VILLAGER_COST) && training.queued < MAX_TRAINING_QUEUE
            }
            Self::BuildFarm => stock.can_afford(&FARM_COST),
        }
    }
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

/// Says how training is going, when the Town center is selected.
#[derive(Component, Debug)]
struct TrainingText;

/// The amount of one resource in the stock readout.
#[derive(Component, Debug)]
struct StockAmount(ResourceKind);

/// The villager count in the stock readout.
#[derive(Component, Debug)]
struct PopulationAmount;

/// Something selected on its own only to look at: nothing in the panel applies to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lone {
    Grunt,
    Node(ResourceKind),
    Farm,
}

impl Lone {
    /// Which of these an entity is (a grunt, a tree or ore node, a farm), if any.
    fn of(enemy: bool, node: Option<&ResourceNode>, farm: bool) -> Option<Self> {
        if enemy {
            Some(Self::Grunt)
        } else if let Some(node) = node {
            Some(Self::Node(node.kind))
        } else {
            farm.then_some(Self::Farm)
        }
    }

    fn describe(self) -> String {
        match self {
            Self::Grunt => "GRUNT".to_owned(),
            Self::Node(ResourceKind::Wood) => "TREE".to_owned(),
            Self::Node(kind) => format!("{} NODE", kind.name().to_uppercase()),
            Self::Farm => "FARM".to_owned(),
        }
    }
}

/// What is selected, in short.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Selection {
    villagers: usize,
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
        match self.villagers {
            1 => "1 VILLAGER".to_owned(),
            count => format!("{count} VILLAGERS"),
        }
    }

    fn is_empty(self) -> bool {
        !self.building && self.lone.is_none() && self.villagers == 0
    }
}

/// What each selected entity is, for [`selection`], and what its health is read from
/// ([`health_line`]).
type SelectedKinds<'w, 's> = Query<
    'w,
    's,
    (
        Has<Villager>,
        Has<TownCenter>,
        Has<Enemy>,
        Option<&'static ResourceNode>,
        Option<&'static Farm>,
        Option<&'static Health>,
    ),
    With<Selected>,
>;

/// Owns selecting and commanding villagers, the command panel and the stock readout. Added by
/// `lib::run` only: see the module doc comment.
#[derive(Debug, Default)]
pub struct ControlPlugin;

impl Plugin for ControlPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Drag>()
            .init_resource::<PlacingFarm>()
            .add_systems(OnEnter(AppState::InRun), (reset_control, spawn_control_ui))
            .add_systems(
                Update,
                (
                    deselect_fallen,
                    hotkeys,
                    left_click,
                    right_click,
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
    Villager(Entity),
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

/// The farm laid out with the cursor over `ground`: centred on its cell.
fn farm_site(ground: Vec2) -> Footprint {
    Footprint::square(cell_of(ground) - IVec2::splat(FARM_CELLS / 2), FARM_CELLS)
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

fn reset_control(mut drag: ResMut<Drag>, mut placing: ResMut<PlacingFarm>) {
    *drag = Drag::default();
    *placing = PlacingFarm::default();
}

/// `H`, `V`, `F` and `Esc`: see the module doc comment.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn hotkeys(
    keys: Res<ButtonInput<KeyCode>>,
    mut commands: Commands,
    mut placing: ResMut<PlacingFarm>,
    selected: Query<(Entity, Has<Villager>, Has<TownCenter>), With<Selected>>,
    building: Query<Entity, With<TownCenter>>,
    stock: Res<Stock>,
    mut train: MessageWriter<TrainVillager>,
) {
    let building_selected = selected.iter().any(|(_, _, building)| building);
    let villagers_selected = selected.iter().any(|(_, villager, _)| villager);
    if keys.just_pressed(KeyCode::Escape) {
        if placing.0 {
            placing.0 = false;
        } else {
            for (entity, _, _) in &selected {
                commands.entity(entity).remove::<Selected>();
            }
        }
    }
    if keys.just_pressed(KeyCode::KeyH) {
        for (entity, _, _) in &selected {
            commands.entity(entity).remove::<Selected>();
        }
        for entity in &building {
            commands.entity(entity).insert(Selected);
        }
        placing.0 = false;
    }
    if keys.just_pressed(KeyCode::KeyV) && building_selected {
        train.write(TrainVillager);
    }
    if keys.just_pressed(KeyCode::KeyF) && villagers_selected && stock.can_afford(&FARM_COST) {
        placing.0 = true;
    }
}

/// A grunt that falls leaves the selection: there is nothing left of it to look at. (A spent tree
/// or node is despawned, which takes it out of the selection with it.)
fn deselect_fallen(mut commands: Commands, fallen: Query<Entity, (With<Fallen>, With<Selected>)>) {
    for entity in &fallen {
        commands.entity(entity).remove::<Selected>();
    }
}

/// What a left click can select, and what is selected.
/// What says whether a farm can be laid out under the cursor, while placing one.
#[derive(SystemParam)]
struct FarmSite<'w, 's> {
    placing: Res<'w, PlacingFarm>,
    grid: Res<'w, NavGrid>,
    stock: Res<'w, Stock>,
    farms: Query<'w, 's, &'static Footprint, With<Farm>>,
}

impl FarmSite<'_, '_> {
    /// Whether a farm fits on `footprint` and the stock can pay for it.
    fn can_build(&self, footprint: Footprint) -> bool {
        farm_fits(&self.grid, self.farms.iter().copied(), footprint)
            && self.stock.can_afford(&FARM_COST)
    }
}

#[derive(SystemParam)]
struct Clickable<'w, 's> {
    villagers: Query<'w, 's, (Entity, &'static GroundPosition, Has<Selected>), With<Villager>>,
    grunts: Query<'w, 's, (Entity, &'static GroundPosition), With<Enemy>>,
    nodes: Query<'w, 's, (Entity, &'static GroundPosition, &'static ResourceNode)>,
    farms: Query<'w, 's, (Entity, &'static GroundPosition), With<Farm>>,
    building: Query<'w, 's, Entity, With<TownCenter>>,
    /// The thing selected on its own, if it is not the Town center.
    selected_lone: Query<'w, 's, Entity, (With<Selected>, LoneKinds)>,
}

/// What is only ever selected on its own, besides the Town center: see [`Lone`].
type LoneKinds = Or<(With<Enemy>, With<ResourceNode>, With<Farm>)>;

impl Clickable<'_, '_> {
    /// What a click at `cursor` (a world point) lands on.
    fn pick(&self, cursor: Vec2) -> Option<Pick> {
        let villagers = self
            .villagers
            .iter()
            .map(|(entity, ground, _)| (Pick::Villager(entity), ground.0, VILLAGER_SILHOUETTE));
        let grunts = self
            .grunts
            .iter()
            .map(|(entity, ground)| (Pick::Lone(entity), ground.0, GRUNT_SILHOUETTE));
        let building = self
            .building
            .iter()
            .map(|_| (Pick::Building, Vec2::ZERO, BUILDING_SILHOUETTE));
        let nodes = self.nodes.iter().map(|(entity, ground, node)| {
            (Pick::Lone(entity), ground.0, node_silhouette(node.kind))
        });
        let farms = self
            .farms
            .iter()
            .map(|(entity, ground)| (Pick::Lone(entity), ground.0, FARM_SILHOUETTE));
        clicked(
            cursor,
            villagers.chain(grunts),
            building.chain(nodes),
            farms,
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

    fn selected_villagers(&self) -> Vec<Entity> {
        self.villagers
            .iter()
            .filter(|&(_, _, selected)| selected)
            .map(|(entity, _, _)| entity)
            .collect()
    }
}

/// Left button: lays the farm down while laying one out; otherwise selects what was clicked, or
/// every villager in the box dragged.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn left_click(
    pointer: Pointer,
    mut commands: Commands,
    mut drag: ResMut<Drag>,
    mut placing: ResMut<PlacingFarm>,
    things: Clickable,
    mut farms: MessageWriter<PlaceFarm>,
) {
    let Some(cursor) = pointer.world() else {
        return;
    };
    if pointer.mouse.just_pressed(MouseButton::Left) && !pointer.over_ui() {
        if placing.0 {
            farms.write(PlaceFarm {
                min: farm_site(to_ground(cursor)).min,
                builders: things.selected_villagers(),
            });
            placing.0 = pointer.shift();
        } else {
            drag.0 = Some(cursor);
        }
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
        for (entity, ground, selected) in &things.villagers {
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
        Some(Pick::Villager(clicked)) => {
            for (entity, _, selected) in &things.villagers {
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
            for (entity, _, _) in &things.villagers {
                select(entity, false);
            }
            for entity in &things.building {
                select(entity, target == Some(Pick::Building));
            }
        }
        None if !additive => {
            for (entity, _, _) in &things.villagers {
                select(entity, false);
            }
            for entity in &things.building {
                select(entity, false);
            }
        }
        None => {}
    }
}

/// Right button: cancels laying out a farm; otherwise sends the selected villagers to fight the
/// grunt clicked, to gather from (or build) what was clicked, or to the ground clicked. A grunt is
/// picked over what it stands by, the way [`clicked`] picks units first.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Pointer holds Res<T>s, Bevy SystemParams; systems take them by value"
)]
fn right_click(
    pointer: Pointer,
    mut placing: ResMut<PlacingFarm>,
    selected: Query<Entity, (With<Villager>, With<Selected>)>,
    grunts: Query<(Entity, &GroundPosition), With<Enemy>>,
    nodes: Query<(Entity, &GroundPosition, &ResourceNode)>,
    farms: Query<(Entity, &GroundPosition), With<Farm>>,
    mut orders: MessageWriter<Order>,
) {
    if !pointer.mouse.just_pressed(MouseButton::Right) {
        return;
    }
    if placing.0 {
        placing.0 = false;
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
    let thing = clicked(
        cursor,
        grunts
            .iter()
            .map(|(entity, ground)| (entity, ground.0, GRUNT_SILHOUETTE)),
        nodes
            .iter()
            .map(|(entity, ground, node)| (entity, ground.0, node_silhouette(node.kind))),
        farms
            .iter()
            .map(|(entity, ground)| (entity, ground.0, FARM_SILHOUETTE)),
    );
    let target = thing.map_or_else(|| Target::Ground(to_ground(cursor)), Target::Thing);
    orders.write(Order { villagers, target });
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "On<E> and ResMut<T> are Bevy SystemParams (observer trigger, resource handle); \
               taken by value, not by reference"
)]
fn on_command_activated(
    event: On<Activate>,
    buttons: Query<&Command>,
    mut placing: ResMut<PlacingFarm>,
    mut train: MessageWriter<TrainVillager>,
) {
    let Ok(command) = buttons.get(event.entity) else {
        return;
    };
    match command {
        Command::TrainVillager => {
            train.write(TrainVillager);
        }
        Command::BuildFarm => placing.0 = true,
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
                            width: Val::Px(BUTTON_SIZE.x),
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
                        button.spawn((text(&font, command.label(), look.label), CommandLabel));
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
    selected: SelectedKinds,
    stock: Res<Stock>,
    training: Res<Training>,
    mut panel: Query<&mut Node, (With<CommandPanel>, Without<Command>)>,
    mut buttons: Query<(Entity, &Command, &mut Node, Has<InteractionDisabled>)>,
) {
    let selection = selection(&selected);
    let display = |shown: bool| if shown { Display::Flex } else { Display::None };
    for mut node in &mut panel {
        let shown = display(!selection.is_empty());
        if node.display != shown {
            node.display = shown;
        }
    }
    for (entity, command, mut node, disabled) in &mut buttons {
        let shown = display(command.shown(selection));
        if node.display != shown {
            node.display = shown;
        }
        let ready = command.ready(&stock, &training);
        if ready && disabled {
            commands.entity(entity).remove::<InteractionDisabled>();
        } else if !ready && !disabled {
            commands.entity(entity).insert(InteractionDisabled);
        }
    }
}

fn selection(selected: &SelectedKinds) -> Selection {
    selected.iter().fold(
        Selection::default(),
        |sum, (villager, building, enemy, node, farm, _)| Selection {
            villagers: sum.villagers + usize::from(villager),
            building: sum.building || building,
            lone: sum.lone.or_else(|| Lone::of(enemy, node, farm.is_some())),
        },
    )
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
    stock: Res<Stock>,
    training: Res<Training>,
    villagers: Query<(), With<Villager>>,
    selected: SelectedKinds,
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
        set_text(&mut text, stock.get(amount.0).to_string());
    }
    for mut text in &mut population {
        set_text(&mut text, villagers.iter().count().to_string());
    }
    let selection = selection(&selected);
    let health = selected.single().map_or_else(
        |_| String::new(),
        |(.., node, farm, health)| health_line(health.copied(), node.copied(), farm.copied()),
    );
    for (mut text, is_selection, is_health) in &mut lines {
        let line = if is_selection {
            selection.describe()
        } else if is_health {
            health.clone()
        } else {
            training_line(selection, &training)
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

fn set_text(text: &mut Mut<Text>, line: String) {
    if text.0 != line {
        text.0 = line;
    }
}

/// How training is going, while the Town center is selected and something is queued.
fn training_line(selection: Selection, training: &Training) -> String {
    if !selection.building || training.queued == 0 {
        return String::new();
    }
    format!(
        "TRAINING {} {:.0}%",
        training.queued,
        training.progress() * 100.0
    )
}

/// Rings under the selected villagers (or grunt), the outline of the selected building, tree, ore
/// node or farm, the box being dragged and the farm being laid out.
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
    site: FarmSite,
    selected: Query<
        (
            Option<&GroundPosition>,
            Option<&Footprint>,
            Has<TownCenter>,
            Has<Enemy>,
        ),
        With<Selected>,
    >,
) {
    for (ground, footprint, building, grunt) in &selected {
        if building {
            outline(&mut gizmos, building_footprint(), EMBER5);
        } else if let Some(&footprint) = footprint {
            outline(&mut gizmos, footprint, EMBER5);
        } else if let Some(ground) = ground {
            // In the tint `xray.rs` gives monsters, so it reads as theirs, not the village's.
            let colour = if grunt { ESSENCE3 } else { EMBER5 };
            gizmos.ellipse_2d(to_screen(ground.0), RING_HALF_SIZE, colour);
        }
    }
    let Some(cursor) = pointer.world() else {
        return;
    };
    if let Some(start) = drag.0
        && start.distance(cursor) > CLICK_SLOP_PX
    {
        gizmos.rect_2d(start.midpoint(cursor), (cursor - start).abs(), PURPLE6);
    }
    if site.placing.0 {
        let footprint = farm_site(to_ground(cursor));
        let colour = if site.can_build(footprint) {
            MOSS2
        } else {
            EMBER2
        };
        outline(&mut gizmos, footprint, colour);
    }
}

/// For each selected villager that is busy, a faint dotted line from its ring to what it works on
/// (the tree, ore node or farm it gathers from, the farm it builds, the grunt it fights, or where it
/// is walking to), and a faint cross on that, so what it is doing reads at a glance.
fn draw_tasks(
    mut gizmos: Gizmos,
    selected: Query<(&Villager, &Route, &GroundPosition), With<Selected>>,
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
    use bevy::prelude::*;

    use core::f32::consts::SQRT_2;

    use super::{
        BUILDING_PICK_HEIGHT_M, BUILDING_SILHOUETTE, Command, FARM_SILHOUETTE, GRUNT_SILHOUETTE,
        Lone, ORE_SILHOUETTE, PANEL_INSET, PANEL_PADDING, RING_HALF_SIZE, STOCK_NAME_WIDTH,
        STOCK_ROW_GAP, STOCK_TOP, Selection, TASK_CROSS_ARM_M, TASK_DOT_PX, TASK_GAP_PX,
        TREE_SILHOUETTE, VILLAGER_SILHOUETTE, clicked, cross_arms, dots, farm_site, frontmost,
        health_line, in_box, ring_edge, task_target, training_line,
    };
    use crate::economy::{
        FARM_CELLS, Farm, Leg, ResourceKind, ResourceNode, Route, Stock, Task, Training,
    };
    use crate::iso::{PX_PER_M_UP, square_distance, to_screen};
    use crate::menu::UI_PX;
    use crate::nav::cell_centre;
    use crate::run::{BUILDING_FOOTPRINT_HALF_M, Health};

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
        let site = farm_site(cursor);
        assert_eq!(site.min, IVec2::new(199, 209));
        assert_eq!(site.max - site.min, IVec2::splat(FARM_CELLS - 1));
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
        let grunt = Selection {
            lone: Some(Lone::Grunt),
            ..Selection::default()
        };
        assert!(Command::TrainVillager.shown(building));
        assert!(!Command::BuildFarm.shown(building));
        assert!(Command::BuildFarm.shown(villagers));
        assert!(!Command::TrainVillager.shown(villagers));
        assert!(Selection::default().is_empty());
        assert_eq!(building.describe(), "TOWN CENTER");
        assert_eq!(villagers.describe(), "2 VILLAGERS");
        // A grunt is only looked at: the panel names it and offers nothing.
        assert!(!grunt.is_empty());
        assert_eq!(grunt.describe(), "GRUNT");
        for command in Command::ALL {
            assert!(!command.shown(grunt), "{command:?}");
        }
    }

    #[test]
    fn trees_ore_nodes_and_farms_are_looked_at_on_their_own() {
        let node = |kind| ResourceNode { kind, remaining: 1 };
        assert_eq!(Lone::of(true, None, false), Some(Lone::Grunt));
        let tree = node(ResourceKind::Wood);
        assert_eq!(
            Lone::of(false, Some(&tree), false),
            Some(Lone::Node(ResourceKind::Wood))
        );
        assert_eq!(Lone::of(false, None, true), Some(Lone::Farm));
        assert_eq!(
            Lone::of(false, None, false),
            None,
            "a villager or the building"
        );

        let describe = |lone| {
            Selection {
                lone: Some(lone),
                ..Selection::default()
            }
            .describe()
        };
        assert_eq!(describe(Lone::Node(ResourceKind::Wood)), "TREE");
        assert_eq!(describe(Lone::Node(ResourceKind::Copper)), "COPPER NODE");
        assert_eq!(describe(Lone::Farm), "FARM");
        for lone in [Lone::Node(ResourceKind::Gold), Lone::Farm] {
            let selection = Selection {
                lone: Some(lone),
                ..Selection::default()
            };
            assert!(!selection.is_empty());
            for command in Command::ALL {
                assert!(!command.shown(selection), "{command:?}");
            }
        }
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
            health_line(None, None, Some(Farm { progress: 0.5 })),
            "HP 50/100"
        );
        assert_eq!(
            health_line(None, None, Some(Farm { progress: 1.0 })),
            "HP 100/100"
        );
    }

    #[test]
    fn a_run_starts_able_to_train_and_to_farm() {
        let stock = Stock::default();
        let training = Training::default();
        for command in Command::ALL {
            assert!(command.ready(&stock, &training), "{command:?}");
        }
    }

    #[test]
    fn training_is_shown_only_for_the_building_with_something_queued() {
        let mut training = Training::default();
        let building = Selection {
            building: true,
            ..Selection::default()
        };
        assert_eq!(training_line(building, &training), "");
        training.queued = 2;
        assert_eq!(training_line(building, &training), "TRAINING 2 0%");
        assert_eq!(training_line(Selection::default(), &training), "");
    }

    #[test]
    fn every_size_is_whole_pixels_of_the_font() {
        for size in [
            PANEL_PADDING,
            PANEL_INSET,
            STOCK_TOP,
            STOCK_NAME_WIDTH,
            STOCK_ROW_GAP,
        ] {
            assert_eq!(size % UI_PX, 0.0, "{size} px is off the {UI_PX} px grid");
        }
    }
}
