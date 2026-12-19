//! Main menu: a live night scene built from the game's own baked art (the keep with its torches
//! burning, grunts idling at the edge of the firelight), framed at a whole-number zoom, with the
//! menu column standing in the darkness on its left.
//!
//! The scene is the run's world, not a picture of it: this module spawns the same markers the run
//! does ([`main_building`], and [`Lurker`]s for the grunts) and `world.rs` dresses them in their
//! sprites. Only where they stand and how the camera frames them is decided here.
//!
//! Pixel grid: the scene is drawn at [`MenuView::zoom`] screen pixels per art pixel. The column is
//! laid out on a grid of [`UI_PX`] logical pixels, one pixel of Press Start 2P at [`TEXT_SIZE`], and
//! from 3× zoom up [`UiScale`] stretches that grid to the scene's pixel size. Every size here is a
//! whole number of `UI_PX`, and every colour is one of the art's (`tools/art-rig/palette.hex`):
//! tests check both.

use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::text::{FontSize, FontSmoothing, LineHeight};
use bevy::ui::widget::TextShadow;
use bevy::ui::{InteractionDisabled, Pressed};
use bevy::ui_widgets::{Activate, Button};
use bevy::window::PrimaryWindow;

use crate::iso::{GroundPosition, screen_translation};
use crate::run::{AppState, GameSave, main_building};

const PIXEL_FONT: &str = "fonts/PressStart2P-Regular.ttf";
const VERSION: &str = concat!("v", env!("CARGO_PKG_VERSION"));

// The art's palette (`tools/art-rig/palette.hex`), by the names `tools/art-rig/eot/palette.py`
// gives them.
const VOID: Color = Color::srgb_u8(0x06, 0x05, 0x0a);
const VOID2: Color = Color::srgb_u8(0x0e, 0x0b, 0x16);
const PURPLE0: Color = Color::srgb_u8(0x16, 0x12, 0x24);
const PURPLE1: Color = Color::srgb_u8(0x20, 0x1b, 0x33);
const PURPLE2: Color = Color::srgb_u8(0x2c, 0x26, 0x45);
const PURPLE3: Color = Color::srgb_u8(0x3b, 0x34, 0x59);
const PURPLE5: Color = Color::srgb_u8(0x65, 0x5c, 0x8a);
const PURPLE6: Color = Color::srgb_u8(0x84, 0x7a, 0xa8);
const EARTH0: Color = Color::srgb_u8(0x1c, 0x17, 0x18);
const EARTH1: Color = Color::srgb_u8(0x2b, 0x22, 0x20);
const EMBER0: Color = Color::srgb_u8(0x4a, 0x15, 0x10);
const EMBER1: Color = Color::srgb_u8(0x7d, 0x23, 0x16);
const EMBER2: Color = Color::srgb_u8(0xb8, 0x3d, 0x1b);
const EMBER4: Color = Color::srgb_u8(0xff, 0xaa, 0x3b);
const ESSENCE3: Color = Color::srgb_u8(0xeb, 0x94, 0xff);

/// One pixel of the menu column at `UiScale(1.0)`, in logical pixels: Press Start 2P draws its
/// glyphs on an 8-pixel grid, so at [`TEXT_SIZE`] each of the font's pixels is two wide.
const UI_PX: f32 = 2.0;
const TEXT_SIZE: f32 = 8.0 * UI_PX;
/// Three of the text's pixels to each of the title's, so they still land on the grid.
const TITLE_SIZE: f32 = 3.0 * TEXT_SIZE;
const TITLE_LINE_HEIGHT: f32 = 30.0 * UI_PX;
/// The title's extrusion: one of its own pixels down and to the right.
const TITLE_SHADOW: f32 = 3.0 * UI_PX;

/// The darkness the column stands in, then the hard steps that fade it into the scene, each
/// [`PANEL_FADE_DROP`] lighter than the last.
const PANEL_WIDTH: f32 = 224.0 * UI_PX;
const PANEL_ALPHA: f32 = 0.82;
const PANEL_FADE_STEPS: u8 = 3;
const PANEL_FADE_STEP: f32 = 4.0 * UI_PX;
const PANEL_FADE_DROP: f32 = 0.2;
/// The column's left margin.
const PANEL_INSET: f32 = 32.0 * UI_PX;
/// The version's distance from the bottom of the window.
const FOOTER_INSET: f32 = 16.0 * UI_PX;
const TITLE_GAP: f32 = 16.0 * UI_PX;
const ESSENCE_GAP: f32 = 22.0 * UI_PX;

/// A button inside its outline, which Bevy draws outside the node: 320×48 with it.
const BUTTON_SIZE: Vec2 = Vec2::new(158.0 * UI_PX, 22.0 * UI_PX);
const BUTTON_OUTLINE: f32 = UI_PX;
const BUTTON_BEVEL: f32 = UI_PX;
/// Between one button's outline and the next one's.
const BUTTON_GAP: f32 = 6.0 * UI_PX;
/// Inside the bevel, on either side, and between the torch's slot and the label.
const BUTTON_PADDING: f32 = 6.0 * UI_PX;
/// The flame on the hovered button: its 6×14 frame (`torch_flame.atlas.ron`) at two screen
/// pixels per art pixel, like the text. `pub(crate)` so a `world.rs` test can hold it to the
/// sheet.
pub(crate) const TORCH_ICON_SIZE: Vec2 = Vec2::new(6.0 * UI_PX, 14.0 * UI_PX);

/// How much of the scene, in art pixels, the zoom keeps on screen at least: the keep, its
/// torchlight and the grunts around it.
const SCENE_HEIGHT_PX: f32 = 360.0;
/// How far below the middle of the screen the keep stands, in art pixels, so its roof clears the
/// top of the window and its light pool sits in the middle.
const KEEP_DROP_PX: f32 = 50.0;
/// Where the menu's grunts wait, in metres from the keep's centre (`x` = `u`, `y` = `v`): just
/// past the torches' light, spread round the keep so some stand on either side and in front, and
/// clear of the column at any landscape window size (a test checks the common ones).
const LURKERS: [Vec2; 6] = [
    Vec2::new(-4.8, 4.6),
    Vec2::new(-5.2, 0.6),
    Vec2::new(1.8, 6.4),
    Vec2::new(5.0, 3.0),
    Vec2::new(4.6, -4.0),
    Vec2::new(-4.4, -4.6),
];

/// A grunt waiting at the edge of the menu scene's firelight, watching the keep. Not an
/// [`crate::run::Enemy`]: nothing moves it, and `world.rs` dresses it in the idle clip.
#[derive(Component, Debug)]
pub(crate) struct Lurker;

/// A torch flame in the UI: `world.rs` gives it the flame's sheet and keeps it burning.
#[derive(Component, Debug)]
pub(crate) struct TorchIcon;

/// A menu button's label, recoloured with the button's state.
#[derive(Component, Debug)]
struct ButtonLabel;

/// Which menu entry a button activates.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
enum MenuAction {
    NewRun,
    SkillsTree,
    Settings,
}

impl MenuAction {
    const ALL: [Self; 3] = [Self::NewRun, Self::SkillsTree, Self::Settings];

    fn label(self) -> &'static str {
        match self {
            Self::NewRun => "NEW RUN",
            Self::SkillsTree => "SKILLS TREE",
            Self::Settings => "SETTINGS",
        }
    }

    /// Whether the screen behind it exists yet. The others show as disabled, marked "SOON".
    fn is_available(self) -> bool {
        matches!(self, Self::NewRun)
    }
}

/// How a menu button is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ButtonState {
    Idle,
    Hovered,
    Pressed,
    Disabled,
}

impl ButtonState {
    fn of(disabled: bool, hovered: bool, pressed: bool) -> Self {
        if disabled {
            Self::Disabled
        } else if pressed {
            Self::Pressed
        } else if hovered {
            Self::Hovered
        } else {
            Self::Idle
        }
    }

    /// Cool stone at rest, firelit under the cursor, sunk in while pressed, and darker still
    /// while there is nothing behind it.
    fn look(self) -> ButtonLook {
        match self {
            Self::Idle => ButtonLook {
                fill: PURPLE1,
                lit: PURPLE3,
                shade: PURPLE0,
                label: PURPLE6,
                torch: false,
            },
            Self::Hovered => ButtonLook {
                fill: EARTH1,
                lit: EMBER2,
                shade: EMBER0,
                label: EMBER4,
                torch: true,
            },
            Self::Pressed => ButtonLook {
                fill: EARTH0,
                lit: EMBER0,
                shade: EMBER2,
                label: EMBER4,
                torch: true,
            },
            Self::Disabled => ButtonLook {
                fill: PURPLE0,
                lit: PURPLE1,
                shade: VOID2,
                label: PURPLE3,
                torch: false,
            },
        }
    }
}

/// A button's colours in one state: its fill, its bevel's lit (top, left) and shaded (bottom,
/// right) sides, its label, and whether a torch burns beside the label.
#[derive(Debug, Clone, Copy, PartialEq)]
struct ButtonLook {
    fill: Color,
    lit: Color,
    shade: Color,
    label: Color,
    torch: bool,
}

impl ButtonLook {
    fn bevel(self) -> BorderColor {
        BorderColor {
            top: self.lit,
            right: self.shade,
            bottom: self.shade,
            left: self.lit,
        }
    }

    fn torch_visibility(self) -> Visibility {
        if self.torch {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        }
    }
}

/// How the camera frames the menu's scene in a window of a given logical size.
#[derive(Debug, Clone, Copy, PartialEq)]
struct MenuView {
    /// Screen pixels per art pixel: a whole number, so every art pixel is drawn the same size.
    zoom: f32,
    /// The column's [`UiScale`]: it matches its pixels to the scene's from 3× zoom up, and never
    /// shrinks the column below the size it is laid out at.
    ui_scale: f32,
    /// Where the camera looks, in whole art pixels: the keep in the middle of the room the
    /// column leaves, [`KEEP_DROP_PX`] below the middle of the window.
    camera: Vec2,
}

impl MenuView {
    fn for_window(window: Vec2) -> Self {
        let zoom = (window.y / SCENE_HEIGHT_PX).floor().max(1.0);
        let ui_scale = (zoom / UI_PX).max(1.0);
        let column = column_width() * ui_scale;
        Self {
            zoom,
            ui_scale,
            camera: Vec2::new(-(column / 2.0 / zoom).round(), KEEP_DROP_PX),
        }
    }
}

/// The darkness and its fade steps, in logical pixels at `UiScale(1.0)`.
fn column_width() -> f32 {
    PANEL_WIDTH + PANEL_FADE_STEP * f32::from(PANEL_FADE_STEPS)
}

/// Owns the main menu: its scene, its column, and routing button clicks.
#[derive(Debug, Default)]
pub struct MenuPlugin;

impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppState::Menu), (spawn_scene, spawn_menu))
            .add_systems(OnExit(AppState::Menu), reset_ui_scale)
            .add_systems(
                Update,
                (frame_scene, style_menu_buttons).run_if(in_state(AppState::Menu)),
            )
            .add_observer(on_menu_action_activated);
    }
}

/// The keep and the grunts round it. The ground is always there (`world.rs`).
fn spawn_scene(mut commands: Commands) {
    commands.spawn((main_building(), DespawnOnExit(AppState::Menu)));
    for ground in LURKERS {
        commands.spawn((
            Lurker,
            GroundPosition(ground),
            Transform::from_translation(screen_translation(ground)),
            DespawnOnExit(AppState::Menu),
        ));
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn spawn_menu(mut commands: Commands, asset_server: Res<AssetServer>, save: Res<GameSave>) {
    let font = asset_server.load(PIXEL_FONT);

    commands
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                ..default()
            },
            DespawnOnExit(AppState::Menu),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    width: Val::Px(PANEL_WIDTH),
                    height: Val::Percent(100.0),
                    flex_direction: FlexDirection::Column,
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::FlexStart,
                    padding: UiRect::left(Val::Px(PANEL_INSET)),
                    ..default()
                },
                BackgroundColor(VOID.with_alpha(PANEL_ALPHA)),
            ))
            .with_children(|panel| {
                spawn_title(panel, &font);
                spawn_essence(panel, &font, save.0.dark_essence);
                spawn_buttons(panel, &font);
                panel.spawn((
                    text(&font, VERSION, PURPLE3),
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(PANEL_INSET),
                        bottom: Val::Px(FOOTER_INSET),
                        ..default()
                    },
                ));
            });
            for step in 1..=PANEL_FADE_STEPS {
                let alpha = PANEL_ALPHA - PANEL_FADE_DROP * f32::from(step);
                root.spawn((
                    Node {
                        width: Val::Px(PANEL_FADE_STEP),
                        height: Val::Percent(100.0),
                        ..default()
                    },
                    BackgroundColor(VOID.with_alpha(alpha)),
                ));
            }
        });
}

fn font_at(font: &Handle<Font>, size: f32) -> TextFont {
    TextFont {
        font: font.clone().into(),
        font_size: FontSize::Px(size),
        font_smoothing: FontSmoothing::None,
        ..default()
    }
}

/// One line of text at [`TEXT_SIZE`], its line exactly as tall as the glyphs so it sits on the
/// grid.
fn text(font: &Handle<Font>, content: &str, color: Color) -> impl Bundle {
    (
        Text::new(content),
        font_at(font, TEXT_SIZE),
        LineHeight::RelativeToFont(1.0),
        TextColor(color),
    )
}

fn spawn_title(panel: &mut ChildSpawnerCommands, font: &Handle<Font>) {
    panel.spawn((
        Text::new("END OF\nTIMES"),
        font_at(font, TITLE_SIZE),
        LineHeight::Px(TITLE_LINE_HEIGHT),
        TextColor(EMBER4),
        TextShadow {
            offset: Vec2::splat(TITLE_SHADOW),
            color: EMBER1,
        },
        Node {
            margin: UiRect::bottom(Val::Px(TITLE_GAP)),
            ..default()
        },
    ));
}

/// The dark essence banked across runs, behind an essence-coloured gem.
fn spawn_essence(panel: &mut ChildSpawnerCommands, font: &Handle<Font>, essence: u32) {
    panel
        .spawn((
            text(font, "♦ ", ESSENCE3),
            Node {
                margin: UiRect::bottom(Val::Px(ESSENCE_GAP)),
                ..default()
            },
        ))
        .with_child((
            TextSpan::new(format!("{essence} DARK ESSENCE")),
            font_at(font, TEXT_SIZE),
            TextColor(PURPLE5),
        ));
}

fn spawn_buttons(panel: &mut ChildSpawnerCommands, font: &Handle<Font>) {
    panel
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(BUTTON_GAP + 2.0 * BUTTON_OUTLINE),
            // The outlines draw outside the buttons: step in so they line up with the title.
            margin: UiRect::left(Val::Px(BUTTON_OUTLINE)),
            ..default()
        })
        .with_children(|column| {
            for action in MenuAction::ALL {
                spawn_button(column, font, action);
            }
        });
}

fn spawn_button(column: &mut ChildSpawnerCommands, font: &Handle<Font>, action: MenuAction) {
    let available = action.is_available();
    let look = ButtonState::of(!available, false, false).look();
    let mut button = column.spawn((
        Button,
        action,
        Hovered::default(),
        Node {
            width: Val::Px(BUTTON_SIZE.x),
            height: Val::Px(BUTTON_SIZE.y),
            align_items: AlignItems::Center,
            column_gap: Val::Px(BUTTON_PADDING),
            border: UiRect::all(Val::Px(BUTTON_BEVEL)),
            padding: UiRect::horizontal(Val::Px(BUTTON_PADDING)),
            ..default()
        },
        Outline::new(Val::Px(BUTTON_OUTLINE), Val::ZERO, VOID),
        BackgroundColor(look.fill),
        look.bevel(),
    ));
    if !available {
        button.insert(InteractionDisabled);
    }
    button.with_children(|button| {
        button.spawn((
            TorchIcon,
            Node {
                width: Val::Px(TORCH_ICON_SIZE.x),
                height: Val::Px(TORCH_ICON_SIZE.y),
                ..default()
            },
            look.torch_visibility(),
        ));
        button.spawn((text(font, action.label(), look.label), ButtonLabel));
        if !available {
            button.spawn((
                text(font, "SOON", PURPLE2),
                Node {
                    margin: UiRect::left(Val::Auto),
                    ..default()
                },
            ));
        }
    });
}

/// Keeps the scene framed as the window is resized. Writes only what changed: a new [`UiScale`]
/// lays the whole UI out again.
fn frame_scene(
    windows: Query<&Window, With<PrimaryWindow>>,
    mut cameras: Query<(&mut Transform, &mut Projection), With<Camera2d>>,
    mut ui_scale: ResMut<UiScale>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let view = MenuView::for_window(window.size());
    if (ui_scale.0 - view.ui_scale).abs() > f32::EPSILON {
        ui_scale.0 = view.ui_scale;
    }
    for (mut transform, projection) in &mut cameras {
        if transform.translation.truncate() != view.camera {
            transform.translation.x = view.camera.x;
            transform.translation.y = view.camera.y;
        }
        set_projection_scale(projection, view.zoom.recip());
    }
}

fn set_projection_scale(mut projection: Mut<Projection>, scale: f32) {
    let Projection::Orthographic(orthographic) = projection.bypass_change_detection() else {
        return;
    };
    if (orthographic.scale - scale).abs() > f32::EPSILON {
        orthographic.scale = scale;
        projection.set_changed();
    }
}

/// The menu is the only screen that scales the UI.
fn reset_ui_scale(mut ui_scale: ResMut<UiScale>) {
    *ui_scale = UiScale::default();
}

#[expect(
    clippy::type_complexity,
    reason = "a Bevy query tuple reads clearly as-is; a type alias would just hide the With \
               filter at the call site"
)]
fn style_menu_buttons(
    mut buttons: Query<
        (
            &Hovered,
            Has<Pressed>,
            Has<InteractionDisabled>,
            &mut BackgroundColor,
            &mut BorderColor,
            &Children,
        ),
        With<MenuAction>,
    >,
    mut labels: Query<&mut TextColor, With<ButtonLabel>>,
    mut torches: Query<&mut Visibility, With<TorchIcon>>,
) {
    for (hovered, pressed, disabled, mut fill, mut bevel, children) in &mut buttons {
        let look = ButtonState::of(disabled, hovered.get(), pressed).look();
        fill.set_if_neq(BackgroundColor(look.fill));
        bevel.set_if_neq(look.bevel());
        for child in children.iter() {
            if let Ok(mut label) = labels.get_mut(child) {
                label.set_if_neq(TextColor(look.label));
            }
            if let Ok(mut torch) = torches.get_mut(child) {
                torch.set_if_neq(look.torch_visibility());
            }
        }
    }
}

/// Routes a menu button activation: "New run" starts a run. The others are disabled
/// ([`MenuAction::is_available`]) until the skills-tree and settings screens exist, so they
/// never get here.
#[expect(
    clippy::needless_pass_by_value,
    reason = "On<E> and ResMut<T> are Bevy SystemParams (observer trigger, state handle); \
               taken by value, not by reference"
)]
fn on_menu_action_activated(
    event: On<Activate>,
    actions: Query<&MenuAction>,
    mut next_state: ResMut<NextState<AppState>>,
) {
    let Ok(action) = actions.get(event.entity) else {
        return;
    };
    match action {
        MenuAction::NewRun => {
            tracing::info!("menu: new run selected");
            next_state.set(AppState::InRun);
        }
        MenuAction::SkillsTree => {
            tracing::info!("menu: skills tree selected (not yet implemented)");
        }
        MenuAction::Settings => tracing::info!("menu: settings selected (not yet implemented)"),
    }
}

#[cfg(test)]
mod tests {
    use bevy::prelude::*;

    use super::{
        BUTTON_BEVEL, BUTTON_GAP, BUTTON_OUTLINE, BUTTON_PADDING, BUTTON_SIZE, ButtonState, EARTH0,
        EARTH1, EMBER0, EMBER1, EMBER2, EMBER4, ESSENCE_GAP, ESSENCE3, FOOTER_INSET, KEEP_DROP_PX,
        LURKERS, MenuAction, MenuView, PANEL_FADE_STEP, PANEL_INSET, PANEL_WIDTH, PURPLE0, PURPLE1,
        PURPLE2, PURPLE3, PURPLE5, PURPLE6, TEXT_SIZE, TITLE_GAP, TITLE_LINE_HEIGHT, TITLE_SHADOW,
        TITLE_SIZE, TORCH_ICON_SIZE, UI_PX, VOID, VOID2, column_width,
    };
    use crate::iso::{square_distance, to_screen};
    use crate::run::BUILDING_FOOTPRINT_HALF_M;

    /// Logical window sizes the menu is framed for: 16:9 and 16:10, from a small laptop window
    /// up to 4K at 1:1.
    const WINDOWS: [Vec2; 6] = [
        Vec2::new(1280.0, 720.0),
        Vec2::new(1440.0, 900.0),
        Vec2::new(1680.0, 1050.0),
        Vec2::new(1920.0, 1080.0),
        Vec2::new(2560.0, 1440.0),
        Vec2::new(3840.0, 2160.0),
    ];

    #[test]
    fn every_colour_is_one_of_the_arts() {
        let palette: Vec<Color> = include_str!("../tools/art-rig/palette.hex")
            .lines()
            .filter_map(|line| Srgba::hex(line.trim()).ok())
            .map(Color::from)
            .collect();
        assert_eq!(palette.len(), 28, "palette.hex lists 28 colours");
        let used = [
            VOID, VOID2, PURPLE0, PURPLE1, PURPLE2, PURPLE3, PURPLE5, PURPLE6, EARTH0, EARTH1,
            EMBER0, EMBER1, EMBER2, EMBER4, ESSENCE3,
        ];
        for colour in used {
            assert!(palette.contains(&colour), "{colour:?} is off the palette");
        }
    }

    #[test]
    fn every_size_is_whole_pixels_of_the_font() {
        assert_eq!(TEXT_SIZE % 8.0, 0.0, "Press Start 2P draws on an 8 px grid");
        assert_eq!(TITLE_SIZE % TEXT_SIZE, 0.0);
        let sizes = [
            TEXT_SIZE,
            TITLE_SIZE,
            TITLE_LINE_HEIGHT,
            TITLE_SHADOW,
            PANEL_WIDTH,
            PANEL_FADE_STEP,
            PANEL_INSET,
            FOOTER_INSET,
            TITLE_GAP,
            ESSENCE_GAP,
            BUTTON_SIZE.x,
            BUTTON_SIZE.y,
            BUTTON_OUTLINE,
            BUTTON_BEVEL,
            BUTTON_GAP,
            BUTTON_PADDING,
            TORCH_ICON_SIZE.x,
            TORCH_ICON_SIZE.y,
        ];
        for size in sizes {
            assert_eq!(size % UI_PX, 0.0, "{size} px is off the {UI_PX} px grid");
        }
    }

    #[test]
    fn the_scene_is_drawn_at_a_whole_zoom_with_the_column_on_its_pixels() {
        for window in WINDOWS {
            let view = MenuView::for_window(window);
            assert_eq!(view.zoom.fract(), 0.0, "{window}: {view:?}");
            assert!(view.zoom >= 1.0, "{window}: {view:?}");
            assert!(window.y / view.zoom >= 360.0, "{window}: {view:?}");
            assert_eq!(view.camera.fract(), Vec2::ZERO, "{window}: {view:?}");
            if view.zoom >= 2.0 {
                assert_eq!(view.ui_scale * UI_PX, view.zoom, "{window}: {view:?}");
            }
        }
    }

    #[test]
    fn a_small_window_keeps_the_column_at_full_size() {
        let view = MenuView::for_window(Vec2::new(800.0, 500.0));
        assert_eq!(view.zoom, 1.0);
        assert_eq!(view.ui_scale, 1.0);
    }

    /// Where a ground point lands in a window framed by `view`, in logical pixels from its
    /// top-left corner.
    fn on_window(view: MenuView, window: Vec2, ground: Vec2) -> Vec2 {
        let offset = (to_screen(ground) - view.camera) * view.zoom;
        Vec2::new(window.x / 2.0 + offset.x, window.y / 2.0 - offset.y)
    }

    #[test]
    fn the_keep_stands_in_the_middle_of_the_room_the_column_leaves() {
        for window in WINDOWS {
            let view = MenuView::for_window(window);
            let column = column_width() * view.ui_scale;
            let keep = on_window(view, window, Vec2::ZERO);
            let room_middle = f32::midpoint(column, window.x);
            assert!(
                (keep.x - room_middle).abs() <= view.zoom,
                "{window}: keep at {keep}, room's middle at {room_middle}"
            );
            assert_eq!(keep.y, window.y / 2.0 + KEEP_DROP_PX * view.zoom);
        }
    }

    #[test]
    fn every_lurker_waits_outside_the_keep_in_view_and_clear_of_the_column() {
        for ground in LURKERS {
            assert!(
                square_distance(ground) > BUILDING_FOOTPRINT_HALF_M + 1.0,
                "{ground} is against the keep"
            );
        }
        for window in WINDOWS {
            let view = MenuView::for_window(window);
            let column = column_width() * view.ui_scale;
            for ground in LURKERS {
                let feet = on_window(view, window, ground);
                assert!(
                    feet.x > column && feet.x < window.x && feet.y > 0.0 && feet.y < window.y,
                    "{window}: the grunt at {ground} stands at {feet}"
                );
            }
        }
    }

    #[test]
    fn only_a_button_with_a_screen_behind_it_lights_up() {
        assert_eq!(ButtonState::of(true, true, true), ButtonState::Disabled);
        assert_eq!(ButtonState::of(false, true, true), ButtonState::Pressed);
        assert_eq!(ButtonState::of(false, true, false), ButtonState::Hovered);
        assert_eq!(ButtonState::of(false, false, false), ButtonState::Idle);

        assert!(ButtonState::Hovered.look().torch);
        assert!(ButtonState::Pressed.look().torch);
        assert!(!ButtonState::Idle.look().torch);
        assert!(!ButtonState::Disabled.look().torch);

        let available: Vec<_> = MenuAction::ALL
            .into_iter()
            .filter(|action| action.is_available())
            .collect();
        assert_eq!(available, [MenuAction::NewRun]);
    }
}
