//! Main menu: background, three entries (new run / skills tree / settings), and purely
//! procedural ambient effects (twinkling stars, floating embers) layered over the generated
//! background image. The title and buttons themselves are static — animation is confined to
//! the background layer, never to the UI chrome.
//!
//! True hand-drawn animated sprite sheets were considered and deferred for the background
//! effects: these cheap, code-driven ones give the scene life without the frame-to-frame
//! consistency problems the asset pipeline already fights for static art (see this app's
//! `AGENTS.md`, "Notes and pitfalls").

use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::text::{FontSize, FontSmoothing};
use bevy::ui::Pressed;
use bevy::ui_widgets::{Activate, Button};
use core::f32::consts::TAU;

use crate::run::AppState;

const BACKGROUND_IMAGE: &str = "images/generated/main_menu_background.png";
const PIXEL_FONT: &str = "fonts/PressStart2P-Regular.ttf";

const TEXT_PRIMARY: Color = Color::srgb(0.93, 0.89, 0.95);
const ACCENT_WARM: Color = Color::srgb(0.95, 0.56, 0.28);
const PANEL_BG: Color = Color::srgba(0.09, 0.07, 0.16, 0.6);
const PANEL_BORDER: Color = Color::srgba(0.95, 0.56, 0.28, 0.55);
const STAR_COLOR: Color = Color::srgb(0.95, 0.95, 1.0);
const EMBER_COLOR: Color = Color::srgb(0.98, 0.62, 0.32);

const STAR_COUNT: u32 = 28;
const EMBER_COUNT: u32 = 10;
/// Irrational step used to scatter procedural ambient effects without a real RNG dependency.
const SCATTER_STEP: f32 = 0.618_034;

/// Which menu entry a button activates.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
enum MenuAction {
    NewRun,
    SkillsTree,
    Settings,
}

/// Oscillates a dot's alpha, read as a twinkling star.
#[derive(Component)]
struct Star {
    phase: f32,
    speed: f32,
}

/// Drifts a dot upward from the bottom of the screen, fading in then out, looping once it
/// reaches the top.
#[derive(Component)]
struct Ember {
    phase: f32,
    rise_speed: f32,
    span_px: f32,
}

/// Owns the main menu: its scene, its ambient effects, and routing button clicks.
#[derive(Debug, Default)]
pub struct MenuPlugin;

impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppState::Menu), spawn_menu)
            .add_systems(
                Update,
                (twinkle_stars, drift_embers, style_menu_buttons).run_if(in_state(AppState::Menu)),
            )
            .add_observer(on_menu_action_activated);
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn spawn_menu(mut commands: Commands, asset_server: Res<AssetServer>) {
    let background = asset_server.load(BACKGROUND_IMAGE);
    let pixel_font = asset_server.load(PIXEL_FONT);

    commands
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                ..default()
            },
            ImageNode {
                image: background,
                image_mode: NodeImageMode::Stretch,
                ..default()
            },
            DespawnOnExit(AppState::Menu),
        ))
        .with_children(|root| {
            spawn_stars(root);
            spawn_embers(root);
            spawn_foreground(root, &pixel_font);
        });
}

#[expect(
    clippy::cast_precision_loss,
    reason = "STAR_COUNT is small (28); every index converts to f32 exactly"
)]
fn spawn_stars(root: &mut ChildSpawnerCommands) {
    for index in 0..STAR_COUNT {
        let scatter = (index as f32 * SCATTER_STEP).fract();
        let left = Val::Percent((scatter * 97.0).min(97.0));
        let top = Val::Percent(((index as f32 * SCATTER_STEP * 1.37).fract() * 45.0).min(45.0));
        root.spawn((
            Node {
                position_type: PositionType::Absolute,
                left,
                top,
                width: Val::Px(3.0),
                height: Val::Px(3.0),
                border_radius: BorderRadius::MAX,
                ..default()
            },
            BackgroundColor(STAR_COLOR.with_alpha(0.0)),
            Star {
                phase: index as f32 * SCATTER_STEP * TAU,
                speed: 0.6 + (index as f32 * SCATTER_STEP).fract() * 0.8,
            },
        ));
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "EMBER_COUNT is small (10); every index converts to f32 exactly"
)]
fn spawn_embers(root: &mut ChildSpawnerCommands) {
    for index in 0..EMBER_COUNT {
        let scatter = (index as f32 * SCATTER_STEP * 2.19).fract();
        let left = Val::Percent((scatter * 94.0).min(94.0));
        root.spawn((
            Node {
                position_type: PositionType::Absolute,
                left,
                bottom: Val::Px(0.0),
                width: Val::Px(4.0),
                height: Val::Px(4.0),
                border_radius: BorderRadius::MAX,
                ..default()
            },
            BackgroundColor(EMBER_COLOR.with_alpha(0.0)),
            Ember {
                phase: index as f32 * SCATTER_STEP * TAU,
                rise_speed: 24.0 + (index as f32 * SCATTER_STEP).fract() * 18.0,
                span_px: 420.0,
            },
        ));
    }
}

fn spawn_foreground(root: &mut ChildSpawnerCommands, pixel_font: &Handle<Font>) {
    root.spawn((Node {
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        row_gap: Val::Px(18.0),
        ..default()
    },))
        .with_children(|column| {
            column.spawn((
                Text::new("End of Times"),
                TextFont {
                    font: pixel_font.clone().into(),
                    font_size: FontSize::Px(32.0),
                    font_smoothing: FontSmoothing::None,
                    ..default()
                },
                TextColor(ACCENT_WARM),
                Node {
                    margin: UiRect::bottom(Val::Px(36.0)),
                    ..default()
                },
            ));

            spawn_menu_button(column, pixel_font, "New run", MenuAction::NewRun);
            spawn_menu_button(column, pixel_font, "Skills tree", MenuAction::SkillsTree);
            spawn_menu_button(column, pixel_font, "Settings", MenuAction::Settings);
        });
}

fn spawn_menu_button(
    column: &mut ChildSpawnerCommands,
    pixel_font: &Handle<Font>,
    label: &str,
    action: MenuAction,
) {
    column
        .spawn((
            Button,
            action,
            Hovered::default(),
            Node {
                width: Val::Px(280.0),
                height: Val::Px(64.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border: UiRect::all(Val::Px(4.0)),
                ..default()
            },
            BackgroundColor(PANEL_BG),
            BorderColor::all(PANEL_BORDER),
        ))
        .with_children(|button| {
            button.spawn((
                Text::new(label),
                TextFont {
                    font: pixel_font.clone().into(),
                    font_size: FontSize::Px(14.0),
                    font_smoothing: FontSmoothing::None,
                    ..default()
                },
                TextColor(TEXT_PRIMARY),
            ));
        });
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn twinkle_stars(time: Res<Time>, mut stars: Query<(&Star, &mut BackgroundColor)>) {
    for (star, mut color) in &mut stars {
        let wave = (star.phase + time.elapsed_secs() * star.speed * TAU).sin();
        let alpha = f32::midpoint(wave, 1.0).powf(2.0);
        color.0 = STAR_COLOR.with_alpha(alpha);
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn drift_embers(time: Res<Time>, mut embers: Query<(&mut Node, &Ember, &mut BackgroundColor)>) {
    for (mut node, ember, mut color) in &mut embers {
        let elapsed = time.elapsed_secs() * ember.rise_speed + ember.phase * 60.0;
        let unit = (elapsed % ember.span_px) / ember.span_px;
        node.bottom = Val::Px(unit * ember.span_px);
        let fade = (unit * core::f32::consts::PI).sin();
        color.0 = EMBER_COLOR.with_alpha(fade * 0.85);
    }
}

fn style_menu_buttons(
    mut buttons: Query<(&Hovered, Has<Pressed>, &mut BackgroundColor), With<MenuAction>>,
) {
    for (hovered, pressed, mut background) in &mut buttons {
        let base_alpha = PANEL_BG.alpha();
        let boost = if pressed {
            0.25
        } else if hovered.get() {
            0.12
        } else {
            0.0
        };
        background.0 = PANEL_BG.with_alpha((base_alpha + boost).min(1.0));
    }
}

/// Routes a menu button activation: "New run" starts a run, the rest are placeholders until
/// the skills-tree and settings screens exist.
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
