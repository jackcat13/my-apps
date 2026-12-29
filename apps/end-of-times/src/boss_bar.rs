//! The boss bar: while a boss stands on the map, its name, its health in points and a wide bar
//! hold the top centre of the screen, wherever the camera looks. For the first seconds a line
//! under them announces it. Whatever [`MonsterKind::is_boss`] says is a boss gets one.
//!
//! What to show is worked out by [`watch_boss`], which runs headless in tests; the plugin itself is
//! kept out of `configure` for the same reason as `hud.rs`: it loads the pixel font.

use core::time::Duration;

use bevy::prelude::*;

use crate::menu::{PIXEL_FONT, UI_PX, font_at, text};
use crate::monsters::{Enemy, MonsterKind};
use crate::palette::{EMBER4, EMBER5, ESSENCE3, PURPLE1, VOID};
use crate::run::{AppState, Health};

/// How long the arrival line stays up.
const ANNOUNCEMENT: Duration = Duration::from_secs(5);
/// The fill's full length, in font pixels ([`UI_PX`]).
const BAR_UNITS: f32 = 240.0;
const BAR_HEIGHT: f32 = 8.0 * UI_PX;
const BORDER: f32 = UI_PX;
const TOP: f32 = 6.0 * UI_PX;
const GAP: f32 = 4.0 * UI_PX;
const ANNOUNCEMENT_SIZE: f32 = 12.0 * UI_PX;

/// The boss on the map, if there is one.
#[derive(Resource, Debug, Default, PartialEq)]
struct BossWatch(Option<Boss>);

#[derive(Debug, Clone, Copy, PartialEq)]
struct Boss {
    entity: Entity,
    kind: MonsterKind,
    health: Health,
    /// How long it has been on the map.
    here_for: Duration,
}

impl Boss {
    fn title(&self) -> String {
        self.kind.name().to_uppercase()
    }

    /// Its health in whole points, rounded up so a boss still standing never reads as 0.
    fn points(&self) -> String {
        format!(
            "{:.0}/{:.0}",
            self.health.current.max(0.0).ceil(),
            self.health.max
        )
    }

    /// The fill's length in whole font pixels: full only when unhurt, never empty while it stands.
    fn fill_units(&self) -> f32 {
        let share = self.health.current / self.health.max;
        if share >= 1.0 {
            BAR_UNITS
        } else {
            (share * BAR_UNITS).round().clamp(1.0, BAR_UNITS - 1.0)
        }
    }

    fn announcement(&self) -> Option<String> {
        (self.here_for < ANNOUNCEMENT).then(|| format!("{} HAS COME", self.title()))
    }
}

/// Everything the bar draws, hidden as one while no boss stands.
#[derive(Component, Debug)]
struct BossBar;

#[derive(Component, Debug)]
struct BossFill;

#[derive(Component, Debug, Clone, Copy)]
enum BossText {
    Name,
    Points,
    Announcement,
}

impl BossText {
    fn of(self, boss: &Boss) -> String {
        match self {
            Self::Name => boss.title(),
            Self::Points => boss.points(),
            Self::Announcement => boss.announcement().unwrap_or_default(),
        }
    }
}

#[derive(Debug, Default)]
pub struct BossBarPlugin;

impl Plugin for BossBarPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BossWatch>()
            .add_systems(OnEnter(AppState::InRun), spawn_boss_bar)
            .add_systems(
                Update,
                (watch_boss, show_boss)
                    .chain()
                    .run_if(in_state(AppState::InRun)),
            );
    }
}

/// Follows one boss until it falls, then the next one if several stand.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn watch_boss(
    time: Res<Time>,
    mut watch: ResMut<BossWatch>,
    enemies: Query<(Entity, &Enemy, &Health)>,
) {
    let standing = |(entity, enemy, health): (Entity, &Enemy, &Health)| {
        (enemy.kind.is_boss() && health.current > 0.0).then_some(Boss {
            entity,
            kind: enemy.kind,
            health: *health,
            here_for: Duration::ZERO,
        })
    };
    let followed = watch.0.and_then(|before| {
        let now = enemies.get(before.entity).ok().and_then(standing)?;
        Some(Boss {
            here_for: before.here_for.saturating_add(time.delta()),
            ..now
        })
    });
    let boss = followed.or_else(|| enemies.iter().find_map(standing));
    watch.set_if_neq(BossWatch(boss));
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn spawn_boss_bar(mut commands: Commands, asset_server: Res<AssetServer>) {
    let font = asset_server.load(PIXEL_FONT);
    commands
        .spawn((
            BossBar,
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(TOP),
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: Val::Px(GAP),
                ..default()
            },
            Visibility::Hidden,
            DespawnOnExit(AppState::InRun),
        ))
        .with_children(|root| {
            root.spawn(Node {
                width: Val::Px(BAR_UNITS * UI_PX),
                justify_content: JustifyContent::SpaceBetween,
                ..default()
            })
            .with_children(|row| {
                row.spawn((BossText::Name, text(&font, "", ESSENCE3)));
                row.spawn((BossText::Points, text(&font, "", EMBER5)));
            });
            root.spawn((
                Node {
                    border: UiRect::all(Val::Px(BORDER)),
                    box_sizing: BoxSizing::ContentBox,
                    width: Val::Px(BAR_UNITS * UI_PX),
                    height: Val::Px(BAR_HEIGHT),
                    ..default()
                },
                BorderColor::all(VOID),
                BackgroundColor(PURPLE1),
            ))
            .with_child((
                BossFill,
                Node {
                    height: Val::Percent(100.0),
                    ..default()
                },
                BackgroundColor(ESSENCE3),
            ));
            root.spawn((
                BossText::Announcement,
                Text::default(),
                font_at(&font, ANNOUNCEMENT_SIZE),
                TextColor(EMBER4),
            ));
        });
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Res<T> is a Bevy SystemParam; systems take it by value, not by reference"
)]
fn show_boss(
    watch: Res<BossWatch>,
    mut bars: Query<&mut Visibility, With<BossBar>>,
    mut fills: Query<&mut Node, With<BossFill>>,
    mut texts: Query<(&BossText, &mut Text)>,
) {
    let shown = if watch.0.is_some() {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for mut visibility in &mut bars {
        visibility.set_if_neq(shown);
    }
    let Some(boss) = &watch.0 else {
        return;
    };
    for mut node in &mut fills {
        let width = Val::Px(boss.fill_units() * UI_PX);
        if node.width != width {
            node.width = width;
        }
    }
    for (kind, mut text) in &mut texts {
        text.set_if_neq(Text(kind.of(boss)));
    }
}

#[cfg(test)]
mod tests {
    use core::time::Duration;

    use bevy::prelude::*;
    use bevy::time::TimeUpdateStrategy;

    use super::{
        ANNOUNCEMENT, BAR_UNITS, Boss, BossBar, BossFill, BossText, BossWatch, UI_PX, show_boss,
        watch_boss,
    };
    use crate::monsters::{MonsterKind, fresh};
    use crate::run::{Fallen, Health};

    /// A frame: the longest Bevy's virtual clock takes in one go.
    const STEP: Duration = Duration::from_millis(250);

    /// The bar's parts without their looks.
    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(STEP))
            .init_resource::<BossWatch>()
            .add_systems(Update, (watch_boss, show_boss).chain());
        app.world_mut().spawn((BossBar, Visibility::Hidden));
        app.world_mut().spawn((BossFill, Node::default()));
        for part in [BossText::Name, BossText::Points, BossText::Announcement] {
            app.world_mut().spawn((part, Text::default()));
        }
        app.update();
        app
    }

    fn monster(app: &mut App, kind: MonsterKind) -> Entity {
        app.world_mut().spawn(fresh(kind, Vec2::X * 40.0)).id()
    }

    fn shown(app: &mut App) -> bool {
        let mut bars = app
            .world_mut()
            .query_filtered::<&Visibility, With<BossBar>>();
        bars.single(app.world()).expect("one bar") != Visibility::Hidden
    }

    /// The name, the points and the arrival line, in that order.
    fn lines(app: &mut App) -> Vec<String> {
        let mut texts = app.world_mut().query::<(&BossText, &Text)>();
        let mut lines: Vec<(u8, String)> = texts
            .iter(app.world())
            .map(|(part, text)| (*part as u8, text.0.clone()))
            .collect();
        lines.sort();
        lines.into_iter().map(|(_, line)| line).collect()
    }

    fn set_health(app: &mut App, entity: Entity, current: f32) {
        app.world_mut()
            .get_mut::<Health>(entity)
            .expect("has health")
            .current = current;
    }

    #[test]
    fn ordinary_monsters_bring_up_no_boss_bar() {
        let mut app = app();
        monster(&mut app, MonsterKind::Grunt);
        monster(&mut app, MonsterKind::Brute);
        app.update();
        assert!(!shown(&mut app));
    }

    #[test]
    fn every_boss_brings_up_its_name_and_health_until_it_falls() {
        for kind in MonsterKind::ALL.into_iter().filter(|kind| kind.is_boss()) {
            let mut app = app();
            let boss = monster(&mut app, kind);
            let full = kind.stats().health;
            app.update();
            assert!(shown(&mut app));
            let name = kind.name().to_uppercase();
            assert_eq!(lines(&mut app)[..2], [name, format!("{full}/{full}")]);

            set_health(&mut app, boss, full / 2.0);
            app.update();
            assert_eq!(lines(&mut app)[1], format!("{}/{full}", full / 2.0));
            let mut fills = app.world_mut().query_filtered::<&Node, With<BossFill>>();
            let width = fills.single(app.world()).expect("one fill").width;
            assert_eq!(width, Val::Px(BAR_UNITS / 2.0 * UI_PX));

            app.world_mut()
                .entity_mut(boss)
                .remove::<crate::monsters::Enemy>()
                .insert(Fallen::new());
            app.update();
            assert!(!shown(&mut app));
        }
    }

    #[test]
    fn a_boss_is_announced_for_its_first_seconds_only() {
        let mut app = app();
        monster(&mut app, MonsterKind::Scavenger);
        app.update();
        assert_eq!(lines(&mut app)[2], "THE SCAVENGER HAS COME");
        let mut waited = Duration::ZERO;
        while waited < ANNOUNCEMENT {
            app.update();
            waited += STEP;
        }
        assert_eq!(lines(&mut app)[2], "");
        assert!(shown(&mut app), "the bar outlives the announcement");
    }

    #[test]
    fn a_second_boss_takes_over_the_bar_when_the_first_falls() {
        let mut app = app();
        let first = monster(&mut app, MonsterKind::Scavenger);
        app.update();
        let second = monster(&mut app, MonsterKind::Scavenger);
        set_health(&mut app, second, 700.0);
        app.update();
        assert_eq!(lines(&mut app)[1], "1500/1500");
        set_health(&mut app, first, 0.0);
        app.update();
        assert_eq!(lines(&mut app)[1], "700/1500");
        assert_eq!(lines(&mut app)[2], "THE SCAVENGER HAS COME");
    }

    #[test]
    fn a_boss_barely_alive_never_reads_as_dead_nor_a_scratched_one_as_whole() {
        let at = |current| Boss {
            entity: Entity::PLACEHOLDER,
            kind: MonsterKind::Scavenger,
            health: Health {
                current,
                ..Health::full(1500.0)
            },
            here_for: Duration::ZERO,
        };
        assert_eq!(at(0.2).points(), "1/1500");
        assert!((at(0.2).fill_units() - 1.0).abs() < f32::EPSILON);
        assert!((at(1499.0).fill_units() - (BAR_UNITS - 1.0)).abs() < f32::EPSILON);
        assert!((at(1500.0).fill_units() - BAR_UNITS).abs() < f32::EPSILON);
    }
}
