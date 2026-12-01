//! Maps [`Theme`] onto `egui::Style`/`Visuals`. The only sanctioned way for an app to style
//! `egui` from this crate's tokens: nothing here invents an opinion `Theme` doesn't have —
//! every field `apply` touches comes from a token, and everything else is left at egui's own
//! default.

use egui::{
    Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily as EguiFontFamily,
    FontId, Style, Visuals,
};

use crate::color::ColorRole;
use crate::font::FontFamily;
use crate::radius::Radius;
use crate::spacing::SpacingStep;
use crate::theme::Theme;
use crate::type_scale::TypeStep;

const INTER_BYTES: &[u8] = include_bytes!("../assets/fonts/Inter.ttf");
const JETBRAINS_MONO_BYTES: &[u8] = include_bytes!("../assets/fonts/JetBrainsMono.ttf");

const INTER_KEY: &str = "design-system-inter";
const JETBRAINS_MONO_KEY: &str = "design-system-jetbrains-mono";

fn egui_family(family: FontFamily) -> EguiFontFamily {
    match family {
        FontFamily::Sans => EguiFontFamily::Name(INTER_KEY.into()),
        FontFamily::Mono => EguiFontFamily::Name(JETBRAINS_MONO_KEY.into()),
    }
}

fn font_definitions() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        INTER_KEY.to_owned(),
        FontData::from_static(INTER_BYTES).into(),
    );
    fonts.font_data.insert(
        JETBRAINS_MONO_KEY.to_owned(),
        FontData::from_static(JETBRAINS_MONO_BYTES).into(),
    );
    fonts.families.insert(
        EguiFontFamily::Name(INTER_KEY.into()),
        vec![INTER_KEY.to_owned()],
    );
    fonts.families.insert(
        EguiFontFamily::Name(JETBRAINS_MONO_KEY.into()),
        vec![JETBRAINS_MONO_KEY.to_owned()],
    );
    fonts
}

fn visuals(theme: &Theme) -> Visuals {
    let mut visuals = Visuals::dark();
    visuals.override_text_color = Some(theme.color32(ColorRole::TextPrimary));
    visuals.panel_fill = theme.color32(ColorRole::Background);
    visuals.window_fill = theme.color32(ColorRole::Surface);
    visuals.extreme_bg_color = theme.color32(ColorRole::SurfaceElevated);
    visuals.hyperlink_color = theme.color32(ColorRole::Accent);
    visuals.selection.bg_fill = theme.color32(ColorRole::Accent);
    visuals.warn_fg_color = theme.color32(ColorRole::Accent);
    visuals.error_fg_color = theme.color32(ColorRole::Danger);
    visuals.window_corner_radius = CornerRadius::same(theme.radius32(Radius::Lg));
    visuals.menu_corner_radius = CornerRadius::same(theme.radius32(Radius::Lg));
    for widgets in widget_visuals_mut(&mut visuals) {
        widgets.corner_radius = CornerRadius::same(theme.radius32(Radius::Sm));
    }
    visuals.widgets.inactive.bg_fill = theme.color32(ColorRole::Surface);
    visuals.widgets.hovered.bg_fill = theme.color32(ColorRole::SurfaceElevated);
    visuals.widgets.active.bg_fill = theme.color32(ColorRole::SurfaceElevated);
    visuals
}

fn widget_visuals_mut(visuals: &mut Visuals) -> [&mut egui::style::WidgetVisuals; 5] {
    [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ]
}

fn text_styles(theme: &Theme) -> Vec<(egui::TextStyle, FontId)> {
    vec![
        (egui::TextStyle::Body, theme.font_id(TypeStep::Body)),
        (egui::TextStyle::Button, theme.font_id(TypeStep::Body)),
        (egui::TextStyle::Small, theme.font_id(TypeStep::Body)),
        (egui::TextStyle::Heading, theme.font_id(TypeStep::Heading)),
        (egui::TextStyle::Monospace, theme.font_id(TypeStep::Heading)),
    ]
}

/// Converts a theme points value (always a small positive design value, never user input) to
/// `egui`'s own `i8` margin unit.
#[expect(
    clippy::cast_possible_truncation,
    reason = "theme spacing values are small fixed design constants, clamped below i8::MAX"
)]
fn margin_i8(points: f32) -> i8 {
    points.round().clamp(0.0, f32::from(i8::MAX)) as i8
}

fn spacing(theme: &Theme) -> egui::style::Spacing {
    let mut spacing = egui::style::Spacing::default();
    let item = theme.points(SpacingStep::Sm);
    let margin = margin_i8(theme.points(SpacingStep::Md));
    spacing.item_spacing = egui::vec2(item, item);
    spacing.button_padding =
        egui::vec2(theme.points(SpacingStep::Md), theme.points(SpacingStep::Xs));
    spacing.window_margin = egui::Margin::same(margin);
    spacing.menu_margin = egui::Margin::same(margin);
    spacing
}

/// Extension trait resolving [`Theme`] tokens to `egui` types, and applying the whole theme to
/// an `egui::Context` at once.
pub trait EguiTheme {
    /// Resolves a [`ColorRole`] to an `egui::Color32`.
    fn color32(&self, role: ColorRole) -> Color32;

    /// Resolves a [`TypeStep`] to an `egui::FontId` (size and pinned font family).
    fn font_id(&self, step: TypeStep) -> FontId;

    /// Resolves a [`SpacingStep`] to `egui` points.
    fn points(&self, step: SpacingStep) -> f32;

    /// Resolves a [`Radius`] to an `egui` corner-radius value (clamped to `u8`, `egui`'s own
    /// corner-radius unit).
    fn radius32(&self, radius: Radius) -> u8;

    /// Embeds Inter and `JetBrains` Mono, then builds and installs an `egui::Style` whose
    /// colors, spacing, corner radii and text styles come from this theme. Every other
    /// `Style`/`Visuals` field is left at `egui`'s own default.
    fn apply(&self, ctx: &Context);
}

impl EguiTheme for Theme {
    fn color32(&self, role: ColorRole) -> Color32 {
        let c = self.color(role);
        Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a)
    }

    fn font_id(&self, step: TypeStep) -> FontId {
        FontId::new(self.font_size(step), egui_family(self.font_family(step)))
    }

    fn points(&self, step: SpacingStep) -> f32 {
        self.spacing(step)
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "theme radius values are small fixed design constants, clamped to [0, u8::MAX]"
    )]
    fn radius32(&self, radius: Radius) -> u8 {
        self.radius(radius).round().clamp(0.0, f32::from(u8::MAX)) as u8
    }

    fn apply(&self, ctx: &Context) {
        ctx.set_fonts(font_definitions());
        let style = Style {
            visuals: visuals(self),
            spacing: spacing(self),
            text_styles: text_styles(self).into_iter().collect(),
            ..Style::default()
        };
        // Dark-only theme: pin egui's own light/dark preference so this is the only style
        // that ever applies, regardless of the OS theme.
        ctx.set_theme(egui::ThemePreference::Dark);
        ctx.set_style_of(egui::Theme::Dark, style);
    }
}

#[cfg(test)]
mod tests {
    use super::{
        EguiTheme, egui_family, font_definitions, margin_i8, spacing, text_styles,
        widget_visuals_mut,
    };
    use crate::color::ColorRole;
    use crate::font::FontFamily;
    use crate::radius::Radius;
    use crate::spacing::SpacingStep;
    use crate::theme::Theme;
    use crate::type_scale::TypeStep;
    use egui::{Context, FontFamily as EguiFontFamily, Visuals};

    fn theme() -> Theme {
        Theme::signal_dark()
    }

    #[test]
    fn color32_matches_theme_color_channels() {
        let t = theme();
        let resolved = t.color32(ColorRole::Accent).to_array();
        let expected = t.color(ColorRole::Accent);
        assert_eq!(resolved, [expected.r, expected.g, expected.b, expected.a]);
    }

    #[test]
    fn font_id_pins_body_to_sans_and_heading_to_mono() {
        let t = theme();
        let body = t.font_id(TypeStep::Body);
        assert_eq!(body.size, t.font_size(TypeStep::Body));
        assert_eq!(
            body.family,
            EguiFontFamily::Name("design-system-inter".into())
        );

        let heading = t.font_id(TypeStep::Heading);
        assert_eq!(
            heading.family,
            EguiFontFamily::Name("design-system-jetbrains-mono".into())
        );
    }

    #[test]
    fn points_matches_theme_spacing() {
        let t = theme();
        assert_eq!(t.points(SpacingStep::Lg), t.spacing(SpacingStep::Lg));
    }

    #[test]
    fn radius32_rounds_and_matches_theme_radius() {
        let t = theme();
        let expected = f32::from(t.radius32(Radius::Sm));
        assert_eq!(t.radius(Radius::Sm).round(), expected);
    }

    #[test]
    fn margin_i8_clamps_to_non_negative_i8_range() {
        assert_eq!(margin_i8(-5.0), 0);
        assert_eq!(margin_i8(12.4), 12);
        assert_eq!(margin_i8(1000.0), i8::MAX);
    }

    #[test]
    fn egui_family_maps_sans_and_mono_to_distinct_named_families() {
        assert_eq!(
            egui_family(FontFamily::Sans),
            EguiFontFamily::Name("design-system-inter".into())
        );
        assert_eq!(
            egui_family(FontFamily::Mono),
            EguiFontFamily::Name("design-system-jetbrains-mono".into())
        );
    }

    #[test]
    fn font_definitions_registers_both_embedded_fonts() {
        let fonts = font_definitions();
        assert!(fonts.font_data.contains_key("design-system-inter"));
        assert!(fonts.font_data.contains_key("design-system-jetbrains-mono"));
        assert!(
            fonts
                .families
                .contains_key(&EguiFontFamily::Name("design-system-inter".into()))
        );
        assert!(
            fonts
                .families
                .contains_key(&EguiFontFamily::Name("design-system-jetbrains-mono".into()))
        );
    }

    #[test]
    fn widget_visuals_mut_returns_all_five_widget_states() {
        let mut visuals = Visuals::dark();
        let widgets = widget_visuals_mut(&mut visuals);
        assert_eq!(widgets.len(), 5);
    }

    #[test]
    fn text_styles_pins_body_and_heading_font_sizes() {
        let t = theme();
        let styles = text_styles(&t);
        let body_style = styles
            .iter()
            .find(|(style, _)| *style == egui::TextStyle::Body)
            .expect("body text style is always present");
        assert_eq!(body_style.1.size, t.font_size(TypeStep::Body));

        let heading_style = styles
            .iter()
            .find(|(style, _)| *style == egui::TextStyle::Heading)
            .expect("heading text style is always present");
        assert_eq!(heading_style.1.size, t.font_size(TypeStep::Heading));
    }

    #[test]
    fn spacing_uses_theme_spacing_values() {
        let t = theme();
        let s = spacing(&t);
        let sm = t.spacing(SpacingStep::Sm);
        assert_eq!(s.item_spacing, egui::vec2(sm, sm));
    }

    #[test]
    fn apply_installs_a_dark_style_on_the_context() {
        let t = theme();
        let ctx = Context::default();
        t.apply(&ctx);

        let style = ctx.style_of(egui::Theme::Dark);
        assert_eq!(style.visuals.panel_fill, t.color32(ColorRole::Background));
        assert_eq!(
            ctx.options(|opts| opts.theme_preference),
            egui::ThemePreference::Dark
        );
    }
}
