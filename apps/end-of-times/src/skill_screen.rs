//! The skill tree screen, between runs: the tree as it is laid out in `assets/skill_tree.json`,
//! and a panel on the skill picked, where Dark essence buys its next rank. A purchase is written
//! to disk at once.
//!
//! One of the file's units is one UI pixel at `UiScale(1.0)`. The whole screen is scaled to the
//! window ([`screen_scale`]), so a tree that grows still fits.

use bevy::ecs::system::SystemParam;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::text::LineHeight;
use bevy::ui::InteractionDisabled;
use bevy::ui_widgets::{Activate, Button};
use bevy::window::PrimaryWindow;

use crate::menu::{
    BUTTON_GAP, BUTTON_OUTLINE, ButtonLabel, PIXEL_FONT, TEXT_SIZE, UI_PX, font_at, reset_ui_scale,
    spawn_button, text,
};
use crate::palette::{
    EARTH1, EMBER2, EMBER4, EMBER5, ESSENCE3, PURPLE0, PURPLE1, PURPLE3, PURPLE5, PURPLE6, VOID,
    VOID2,
};
use crate::run::{AppState, GameSave};
use crate::save::SaveData;
use crate::skills::{Branch, BuyError, Skill, SkillTree};

/// A skill's card, as the editor draws it.
const CARD: Vec2 = Vec2::new(168.0, 72.0);
const CARD_PADDING: f32 = 6.0 * UI_PX;
const CARD_BORDER: f32 = UI_PX;
/// The stripe down a card's left side, in its branch's colour.
const STRIPE: f32 = 2.0 * UI_PX;
/// The font at its own size: a skill's name has to fit the card.
const CARD_TEXT: f32 = 8.0;
const CARD_LINE: f32 = 12.0;
/// How far before a card the last bend of a link into it is.
const LINK_LEAD: f32 = 24.0;
const LINK_WIDTH: f32 = UI_PX;
/// Round the tree, and between it and the panel.
const MARGIN: f32 = 8.0 * UI_PX;
const HEADER: f32 = 24.0 * UI_PX;
/// Wide enough for a button inside its padding.
const PANEL_WIDTH: f32 = 180.0 * UI_PX;
const PANEL_PADDING: f32 = 10.0 * UI_PX;
const PANEL_GAP: f32 = 10.0 * UI_PX;

/// The card of the skill with this index in [`SkillTree::skills`].
#[derive(Component, Debug, Clone, Copy)]
struct Card(usize);

/// The line of a card that says its rank and what the next one costs.
#[derive(Component, Debug, Clone, Copy)]
struct CardStatus;

/// A piece of the link from a requirement to the skill that asks for it, by their indices.
#[derive(Component, Debug, Clone, Copy)]
struct Link {
    skill: usize,
    requirement: usize,
}

/// The Dark essence left to spend.
#[derive(Component, Debug)]
struct Balance;

/// Where the panel describes the picked skill.
#[derive(Component, Debug)]
struct Details;

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum ScreenAction {
    Buy,
    Back,
}

/// The skill the panel is about.
#[derive(Resource, Debug, Default)]
struct Picked(usize);

/// How a card is drawn: what stands between the player and the skill's next rank.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Standing {
    Bought,
    ForSale,
    TooExpensive,
    Locked,
}

impl Standing {
    fn of(tree: &SkillTree, skill: &Skill, save: &SaveData) -> Self {
        match tree.price(&skill.id, save) {
            Ok(_) => Self::ForSale,
            Err(BuyError::Maxed) => Self::Bought,
            Err(BuyError::TooExpensive) => Self::TooExpensive,
            Err(BuyError::Locked | BuyError::Unknown) => Self::Locked,
        }
    }

    fn fill(self) -> Color {
        match self {
            Self::Bought => EARTH1,
            Self::ForSale => PURPLE1,
            Self::TooExpensive | Self::Locked => PURPLE0,
        }
    }

    fn ink(self) -> Color {
        match self {
            Self::Bought => EMBER4,
            Self::ForSale => PURPLE6,
            Self::TooExpensive => PURPLE5,
            Self::Locked => PURPLE3,
        }
    }

    /// What the buy button says.
    fn offer(self) -> &'static str {
        match self {
            Self::Bought => "ALL BOUGHT",
            Self::ForSale => "BUY",
            Self::TooExpensive => "TOO EXPENSIVE",
            Self::Locked => "LOCKED",
        }
    }
}

fn branch_colour(branch: Branch) -> Color {
    match branch {
        Branch::Economy => EMBER4,
        Branch::Combat => EMBER2,
        Branch::TownCenter => PURPLE6,
    }
}

/// Owns the skill tree screen.
#[derive(Debug, Default)]
pub struct SkillScreenPlugin;

impl Plugin for SkillScreenPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Picked>()
            .add_systems(OnEnter(AppState::SkillTree), spawn_screen)
            .add_systems(OnExit(AppState::SkillTree), reset_ui_scale)
            .add_systems(
                Update,
                (
                    fit_window,
                    leave_on_escape,
                    show_cards,
                    show_links,
                    show_panel,
                )
                    .run_if(in_state(AppState::SkillTree)),
            )
            .add_observer(on_activate);
    }
}

/// The rectangle every card fits in, in the file's units.
fn bounds(tree: &SkillTree) -> Rect {
    tree.skills
        .iter()
        .map(card_rect)
        .reduce(|all, card| all.union(card))
        .unwrap_or_default()
}

fn card_rect(skill: &Skill) -> Rect {
    Rect::from_center_size(Vec2::new(skill.x, skill.y), CARD)
}

/// The size the screen is laid out at, before scaling.
fn layout_size(tree: Vec2) -> Vec2 {
    Vec2::new(
        tree.x + 2.0 * MARGIN + PANEL_WIDTH,
        tree.y + 2.0 * MARGIN + HEADER,
    )
}

/// The largest scale the layout fits the window at. A whole number once there is room for one,
/// so the pixel font stays crisp; below that, showing everything matters more.
fn screen_scale(window: Vec2, layout: Vec2) -> f32 {
    let fits = (window / layout).min_element();
    if fits >= 1.0 {
        fits.floor()
    } else {
        // A minimised window has no size, and a UI scaled by zero no layout.
        fits.max(0.1)
    }
}

/// The straight pieces of the link from one card to another: out of the side facing the target,
/// and into it [`LINK_LEAD`] after the last bend.
fn link_pieces(from: Rect, to: Rect) -> Vec<Rect> {
    let line = |a: Vec2, b: Vec2| Rect::from_corners(a, b).inflate(LINK_WIDTH / 2.0);
    let (start, end) = (from.center(), to.center());
    let away = end - start;
    if away.x.abs() >= CARD.x {
        let side = away.x.signum() * CARD.x / 2.0;
        let start = start + Vec2::X * side;
        let end = end - Vec2::X * side;
        let bend = end.x - away.x.signum() * LINK_LEAD;
        let corners = [start, Vec2::new(bend, start.y), Vec2::new(bend, end.y), end];
        corners
            .windows(2)
            .filter(|ends| ends[0] != ends[1])
            .map(|ends| line(ends[0], ends[1]))
            .collect()
    } else {
        // Nearly above one another: straight down from the target's middle.
        let side = away.y.signum() * CARD.y / 2.0;
        vec![line(
            Vec2::new(end.x, start.y + side),
            Vec2::new(end.x, end.y - side),
        )]
    }
}

fn placed(rect: Rect) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px(rect.min.x),
        top: Val::Px(rect.min.y),
        width: Val::Px(rect.width()),
        height: Val::Px(rect.height()),
        ..default()
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn spawn_screen(mut commands: Commands, asset_server: Res<AssetServer>, tree: Res<SkillTree>) {
    let font = asset_server.load(PIXEL_FONT);
    commands
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                ..default()
            },
            BackgroundColor(VOID2),
            DespawnOnExit(AppState::SkillTree),
        ))
        .with_children(|root| {
            root.spawn(Node {
                flex_grow: 1.0,
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(MARGIN)),
                ..default()
            })
            .with_children(|side| {
                side.spawn((
                    text(&font, "SKILLS TREE", EMBER4),
                    Node {
                        height: Val::Px(HEADER),
                        ..default()
                    },
                ));
                side.spawn(Node {
                    flex_grow: 1.0,
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|room| spawn_tree(room, &font, &tree));
            });
            spawn_panel(root, &font);
        });
}

fn spawn_tree(room: &mut ChildSpawnerCommands, font: &Handle<Font>, tree: &SkillTree) {
    let bounds = bounds(tree);
    let rect_of = |skill: &Skill| {
        let card = card_rect(skill);
        Rect::from_corners(card.min - bounds.min, card.max - bounds.min)
    };
    room.spawn(Node {
        width: Val::Px(bounds.width()),
        height: Val::Px(bounds.height()),
        flex_shrink: 0.0,
        ..default()
    })
    .with_children(|canvas| {
        // Links first, so that cards cover them.
        for (index, skill) in tree.skills.iter().enumerate() {
            for (requirement, needed) in skill.requires.iter().enumerate() {
                let Some(from) = tree.skill(&needed.skill) else {
                    continue;
                };
                for piece in link_pieces(rect_of(from), rect_of(skill)) {
                    canvas.spawn((
                        Link {
                            skill: index,
                            requirement,
                        },
                        placed(piece),
                        BackgroundColor(PURPLE3),
                    ));
                }
            }
        }
        for (index, skill) in tree.skills.iter().enumerate() {
            spawn_card(canvas, font, index, skill, rect_of(skill));
        }
    });
}

fn spawn_card(
    canvas: &mut ChildSpawnerCommands,
    font: &Handle<Font>,
    index: usize,
    skill: &Skill,
    rect: Rect,
) {
    let line = |content: String| {
        (
            Text::new(content),
            font_at(font, CARD_TEXT),
            LineHeight::Px(CARD_LINE),
            TextColor(PURPLE6),
        )
    };
    canvas
        .spawn((
            Button,
            Card(index),
            Hovered::default(),
            Node {
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                border: UiRect::all(Val::Px(CARD_BORDER)),
                padding: UiRect {
                    left: Val::Px(CARD_PADDING + STRIPE),
                    ..UiRect::all(Val::Px(CARD_PADDING))
                },
                ..placed(rect)
            },
            BackgroundColor(PURPLE0),
            BorderColor::all(PURPLE3),
        ))
        .with_children(|card| {
            card.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::ZERO,
                    top: Val::ZERO,
                    bottom: Val::ZERO,
                    width: Val::Px(STRIPE),
                    ..default()
                },
                BackgroundColor(branch_colour(skill.branch)),
            ));
            card.spawn(line(skill.name.to_uppercase()));
            card.spawn((line(String::new()), CardStatus));
        });
}

fn spawn_panel(root: &mut ChildSpawnerCommands, font: &Handle<Font>) {
    root.spawn((
        Node {
            width: Val::Px(PANEL_WIDTH),
            flex_shrink: 0.0,
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(PANEL_GAP),
            padding: UiRect::all(Val::Px(PANEL_PADDING)),
            ..default()
        },
        BackgroundColor(VOID),
    ))
    .with_children(|panel| {
        panel.spawn((text(font, "", ESSENCE3), Balance));
        panel.spawn((
            Node {
                flex_direction: FlexDirection::Column,
                flex_grow: 1.0,
                row_gap: Val::Px(PANEL_GAP),
                ..default()
            },
            Details,
        ));
        panel
            .spawn(Node {
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(BUTTON_GAP + 2.0 * BUTTON_OUTLINE),
                ..default()
            })
            .with_children(|column| {
                for (action, label) in [(ScreenAction::Buy, "BUY"), (ScreenAction::Back, "BACK")] {
                    spawn_button(column, font, label, true).insert(action);
                }
            });
    });
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn fit_window(
    windows: Query<&Window, With<PrimaryWindow>>,
    tree: Res<SkillTree>,
    mut ui_scale: ResMut<UiScale>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let scale = screen_scale(window.size(), layout_size(bounds(&tree).size()));
    if (ui_scale.0 - scale).abs() > f32::EPSILON {
        ui_scale.0 = scale;
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn leave_on_escape(keys: Res<ButtonInput<KeyCode>>, mut next_state: ResMut<NextState<AppState>>) {
    if keys.just_pressed(KeyCode::Escape) {
        next_state.set(AppState::Menu);
    }
}

/// What a card says under its name: the rank bought, and what the next one costs.
fn card_status(skill: &Skill, rank: u32) -> String {
    let max = skill.max_rank;
    skill.next_cost(rank).map_or_else(
        || format!("{rank}/{max}"),
        |cost| format!("{rank}/{max}  ♦ {cost}"),
    )
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn show_cards(
    tree: Res<SkillTree>,
    save: Res<GameSave>,
    picked: Res<Picked>,
    mut cards: Query<(
        &Card,
        &Hovered,
        &mut BackgroundColor,
        &mut BorderColor,
        &Children,
    )>,
    mut texts: Query<(&mut Text, &mut TextColor, Option<&CardStatus>)>,
) {
    for (card, hovered, mut fill, mut border, children) in &mut cards {
        let Some(skill) = tree.skills.get(card.0) else {
            continue;
        };
        let standing = Standing::of(&tree, skill, &save.data);
        fill.set_if_neq(BackgroundColor(standing.fill()));
        let edge = if card.0 == picked.0 {
            EMBER5
        } else if hovered.get() {
            PURPLE6
        } else {
            standing.ink()
        };
        border.set_if_neq(BorderColor::all(edge));
        for child in children.iter() {
            let Ok((mut text, mut colour, status)) = texts.get_mut(child) else {
                continue;
            };
            colour.set_if_neq(TextColor(standing.ink()));
            if status.is_some() {
                let rank = SkillTree::rank(skill, &save.data);
                text.set_if_neq(Text(card_status(skill, rank)));
            }
        }
    }
}

/// Lights the links whose requirement is met.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn show_links(
    tree: Res<SkillTree>,
    save: Res<GameSave>,
    mut links: Query<(&Link, &mut BackgroundColor)>,
) {
    for (link, mut fill) in &mut links {
        let met = tree
            .skills
            .get(link.skill)
            .and_then(|skill| skill.requires.get(link.requirement))
            .is_some_and(|requirement| tree.meets(requirement, &save.data));
        fill.set_if_neq(BackgroundColor(if met { EMBER4 } else { PURPLE3 }));
    }
}

/// The panel's lines on a skill, each with its colour.
fn details(tree: &SkillTree, skill: &Skill, save: &SaveData) -> Vec<(String, Color)> {
    let rank = SkillTree::rank(skill, save);
    let mut lines = vec![(skill.name.to_uppercase(), EMBER4)];
    // Most skills are described by their name; saying it twice helps no one.
    if skill.description != skill.name {
        lines.push((skill.description.clone(), PURPLE6));
    }
    lines.push((format!("RANK {rank}/{}", skill.max_rank), PURPLE6));
    if let Some(cost) = skill.next_cost(rank) {
        lines.push((format!("COST ♦ {cost}"), ESSENCE3));
    }
    for requirement in &skill.requires {
        let Some(needed) = tree.skill(&requirement.skill) else {
            continue;
        };
        let met = tree.meets(requirement, save);
        let rank = if needed.max_rank > 1 {
            format!(" RANK {}", requirement.rank)
        } else {
            String::new()
        };
        lines.push((
            format!("NEEDS {}{rank}", needed.name.to_uppercase()),
            if met { PURPLE5 } else { EMBER2 },
        ));
    }
    lines
}

/// The parts of the panel that change with the skill picked and the Dark essence held.
#[derive(SystemParam)]
struct Panel<'w, 's> {
    details: Query<'w, 's, (Entity, Ref<'static, Details>)>,
    balances: Query<'w, 's, &'static mut Text, (With<Balance>, Without<ButtonLabel>)>,
    buttons: Query<'w, 's, (Entity, &'static ScreenAction, &'static Children)>,
    labels: Query<'w, 's, &'static mut Text, With<ButtonLabel>>,
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn show_panel(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    tree: Res<SkillTree>,
    save: Res<GameSave>,
    picked: Res<Picked>,
    mut panel: Panel,
) {
    let Ok((details_box, marker)) = panel.details.single() else {
        return;
    };
    if !(marker.is_added() || save.is_changed() || picked.is_changed()) {
        return;
    }
    for mut balance in &mut panel.balances {
        balance.set_if_neq(Text(format!("♦ {}", save.data.dark_essence)));
    }
    let Some(skill) = tree.skills.get(picked.0) else {
        return;
    };
    let font = asset_server.load(PIXEL_FONT);
    commands
        .entity(details_box)
        .despawn_children()
        .with_children(|panel| {
            for (line, colour) in details(&tree, skill, &save.data) {
                panel.spawn((
                    // Not `text`: these lines wrap, so they need air between them.
                    Text::new(line),
                    font_at(&font, TEXT_SIZE),
                    LineHeight::RelativeToFont(1.5),
                    TextColor(colour),
                ));
            }
        });
    let standing = Standing::of(&tree, skill, &save.data);
    for (button, action, children) in &panel.buttons {
        if *action != ScreenAction::Buy {
            continue;
        }
        if standing == Standing::ForSale {
            commands.entity(button).remove::<InteractionDisabled>();
        } else {
            commands.entity(button).insert(InteractionDisabled);
        }
        for child in children.iter() {
            if let Ok(mut label) = panel.labels.get_mut(child) {
                label.set_if_neq(Text(standing.offer().to_owned()));
            }
        }
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "On<E> and Res<T> are Bevy SystemParams; taken by value, not by reference"
)]
fn on_activate(
    event: On<Activate>,
    cards: Query<&Card>,
    actions: Query<&ScreenAction>,
    tree: Res<SkillTree>,
    mut save: ResMut<GameSave>,
    mut picked: ResMut<Picked>,
    mut next_state: ResMut<NextState<AppState>>,
) -> Result {
    if let Ok(card) = cards.get(event.entity) {
        picked.0 = card.0;
        return Ok(());
    }
    match actions.get(event.entity) {
        Ok(ScreenAction::Back) => next_state.set(AppState::Menu),
        Ok(ScreenAction::Buy) => {
            let Some(skill) = tree.skills.get(picked.0) else {
                return Ok(());
            };
            match tree.buy(&skill.id, &mut save.data) {
                Ok(()) => {
                    save.persist()?;
                    tracing::info!(skill = skill.id, "skill bought");
                }
                // Two clicks can land before the button greys out.
                Err(reason) => tracing::debug!(skill = skill.id, %reason, "skill not bought"),
            }
        }
        // Another screen's button.
        Err(_) => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use bevy::prelude::*;
    use bevy::ui_widgets::Activate;

    use super::{
        CARD, Card, Picked, ScreenAction, Standing, bounds, card_rect, card_status, details,
        layout_size, link_pieces, on_activate, screen_scale,
    };
    use crate::run::{AppState, GameSave};
    use crate::save::SaveData;
    use crate::skills::SkillTree;
    use crate::testing::{go_to, whole_game};

    fn tree() -> SkillTree {
        SkillTree::load().expect("the shipped tree is valid")
    }

    fn holding(dark_essence: u32) -> SaveData {
        SaveData {
            dark_essence,
            ..SaveData::default()
        }
    }

    #[test]
    fn the_whole_tree_and_its_panel_fit_the_default_window_unscaled() {
        let layout = layout_size(bounds(&tree()).size());

        assert_eq!(screen_scale(Vec2::new(1280.0, 720.0), layout), 1.0);
        assert_eq!(screen_scale(Vec2::new(2560.0, 1440.0), layout), 2.0);
        assert!(screen_scale(Vec2::new(800.0, 600.0), layout) < 1.0);
    }

    #[test]
    fn links_never_cross_a_card_they_do_not_belong_to() {
        let tree = tree();
        for skill in &tree.skills {
            for requirement in &skill.requires {
                let from = tree.skill(&requirement.skill).expect("a valid tree");
                for piece in link_pieces(card_rect(from), card_rect(skill)) {
                    for other in &tree.skills {
                        if other.id == skill.id || other.id == from.id {
                            continue;
                        }
                        let overlap = piece.intersect(card_rect(other));
                        assert!(
                            overlap.is_empty(),
                            "{} to {} crosses {}",
                            from.id,
                            skill.id,
                            other.id
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_link_ends_on_both_cards() {
        let from = Rect::from_center_size(Vec2::ZERO, CARD);
        for at in [
            Vec2::new(240.0, 96.0),
            Vec2::new(-240.0, 0.0),
            Vec2::new(0.0, 120.0),
        ] {
            let to = Rect::from_center_size(at, CARD);
            let pieces = link_pieces(from, to);
            let touches = |card: Rect| {
                pieces
                    .iter()
                    .any(|piece| !piece.intersect(card.inflate(0.5)).is_empty())
            };
            assert!(touches(from) && touches(to), "{at}");
        }
    }

    #[test]
    fn a_card_says_its_rank_and_the_next_price() {
        let tree = tree();
        let skill = tree.skill("villager_attack_1").expect("in the tree");

        assert_eq!(card_status(skill, 1), "1/4  ♦ 50");
        assert_eq!(card_status(skill, 4), "4/4");
    }

    #[test]
    fn the_panel_says_what_a_locked_skill_is_missing() {
        let tree = tree();
        let skill = tree.skill("all_units_speed_5").expect("in the tree");

        let lines = details(&tree, skill, &holding(1000));

        assert!(
            lines
                .iter()
                .any(|(line, _)| line == "NEEDS VILLAGER ATTACK +1 RANK 4")
        );
        assert_eq!(Standing::of(&tree, skill, &holding(1000)), Standing::Locked);
    }

    #[test]
    fn the_screen_opens_and_every_skill_can_be_bought_from_its_card() {
        let mut app = whole_game(100_000);
        go_to(&mut app, AppState::SkillTree);
        let mut cards = app.world_mut().query::<(Entity, &Card)>();
        let mut cards: Vec<(usize, Entity)> = cards
            .iter(app.world())
            .map(|(entity, card)| (card.0, entity))
            .collect();
        cards.sort_unstable();
        assert_eq!(
            cards.len(),
            app.world().resource::<SkillTree>().skills.len()
        );
        let mut buttons = app.world_mut().query::<(Entity, &ScreenAction)>();
        let buy = buttons
            .iter(app.world())
            .find_map(|(entity, action)| (*action == ScreenAction::Buy).then_some(entity))
            .expect("a buy button");

        // Several rounds: what is locked in one opens up in the next.
        for _ in 0..8 {
            for (_, card) in &cards {
                for entity in [*card, buy] {
                    app.world_mut().trigger(Activate { entity });
                    app.update();
                }
            }
        }
        let save = &app.world().resource::<GameSave>().data;
        for skill in &app.world().resource::<SkillTree>().skills {
            assert_eq!(SkillTree::rank(skill, save), skill.max_rank, "{}", skill.id);
        }
    }

    #[test]
    fn picking_a_card_and_buying_spends_essence_once_per_rank() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin));
        app.init_state::<AppState>()
            .init_resource::<Picked>()
            .insert_resource(tree())
            .insert_resource(GameSave::holding(holding(60)))
            .add_observer(on_activate);
        let index = tree()
            .skills
            .iter()
            .position(|skill| skill.id == "unlock_mining_camps")
            .expect("in the tree");
        let card = app.world_mut().spawn(super::Card(index)).id();
        let buy = app.world_mut().spawn(ScreenAction::Buy).id();

        app.world_mut().trigger(Activate { entity: card });
        app.world_mut().trigger(Activate { entity: buy });
        app.world_mut().trigger(Activate { entity: buy });

        let save = &app.world().resource::<GameSave>().data;
        assert_eq!(save.dark_essence, 30);
        assert_eq!(save.skills["unlock_mining_camps"], 1);
    }
}
