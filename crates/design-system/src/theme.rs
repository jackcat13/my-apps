//! The single dark `Theme` and the values it resolves tokens to.

use crate::color::{ColorRole, Rgba};
use crate::font::FontFamily;
use crate::radius::Radius;
use crate::spacing::SpacingStep;
use crate::type_scale::TypeStep;

#[derive(Debug, Clone, Copy)]
struct ColorPalette {
    background: Rgba,
    surface: Rgba,
    surface_elevated: Rgba,
    text_primary: Rgba,
    text_muted: Rgba,
    accent: Rgba,
    success: Rgba,
    danger: Rgba,
}

#[derive(Debug, Clone, Copy)]
struct SpacingScale {
    xs: f32,
    sm: f32,
    md: f32,
    lg: f32,
    xl: f32,
}

#[derive(Debug, Clone, Copy)]
struct TypeScaleEntry {
    size: f32,
    family: FontFamily,
}

#[derive(Debug, Clone, Copy)]
struct TypeScale {
    body: TypeScaleEntry,
    heading: TypeScaleEntry,
    title: TypeScaleEntry,
}

#[derive(Debug, Clone, Copy)]
struct RadiusScale {
    sm: f32,
    lg: f32,
}

/// The single dark theme: one concrete value per [`ColorRole`] / [`SpacingStep`] /
/// [`TypeStep`] / [`Radius`], plus the pinned font family for each [`TypeStep`].
///
/// There is exactly one theme. Build it with [`Theme::signal_dark`] (also available as
/// [`Theme::default`]) — there is no builder, because there is nothing to choose between.
#[derive(Debug, Clone, Copy)]
pub struct Theme {
    colors: ColorPalette,
    spacing: SpacingScale,
    type_scale: TypeScale,
    radii: RadiusScale,
}

impl Theme {
    /// The settled "Signal Dark" theme (Wayfinder `design-system` ticket 01): near-black
    /// palette, sparse orange accent, Inter body text, `JetBrains` Mono headings, sharp radii,
    /// no borders.
    #[must_use]
    pub const fn signal_dark() -> Self {
        Self {
            colors: ColorPalette {
                background: Rgba::opaque(0x0c, 0x0c, 0x0d),
                surface: Rgba::opaque(0x15, 0x15, 0x16),
                surface_elevated: Rgba::opaque(0x1e, 0x1e, 0x1f),
                text_primary: Rgba::opaque(0xf2, 0xed, 0xe4),
                text_muted: Rgba::opaque(0x87, 0x86, 0x7f),
                accent: Rgba::opaque(0xff, 0x6a, 0x1a),
                success: Rgba::opaque(0x49, 0xb3, 0x7e),
                danger: Rgba::opaque(0xe5, 0x48, 0x4d),
            },
            spacing: SpacingScale {
                xs: 4.0,
                sm: 10.0,
                md: 18.0,
                lg: 32.0,
                xl: 52.0,
            },
            type_scale: TypeScale {
                body: TypeScaleEntry {
                    size: 13.5,
                    family: FontFamily::Sans,
                },
                heading: TypeScaleEntry {
                    size: 15.0,
                    family: FontFamily::Mono,
                },
                title: TypeScaleEntry {
                    size: 30.0,
                    family: FontFamily::Mono,
                },
            },
            radii: RadiusScale { sm: 3.0, lg: 6.0 },
        }
    }

    /// Resolves a [`ColorRole`] to its concrete color.
    #[must_use]
    pub const fn color(&self, role: ColorRole) -> Rgba {
        match role {
            ColorRole::Background => self.colors.background,
            ColorRole::Surface => self.colors.surface,
            ColorRole::SurfaceElevated => self.colors.surface_elevated,
            ColorRole::TextPrimary => self.colors.text_primary,
            ColorRole::TextMuted => self.colors.text_muted,
            ColorRole::Accent => self.colors.accent,
            ColorRole::Success => self.colors.success,
            ColorRole::Danger => self.colors.danger,
        }
    }

    /// Resolves a [`SpacingStep`] to its concrete size, in points.
    #[must_use]
    pub const fn spacing(&self, step: SpacingStep) -> f32 {
        match step {
            SpacingStep::Xs => self.spacing.xs,
            SpacingStep::Sm => self.spacing.sm,
            SpacingStep::Md => self.spacing.md,
            SpacingStep::Lg => self.spacing.lg,
            SpacingStep::Xl => self.spacing.xl,
        }
    }

    /// Resolves a [`TypeStep`] to its concrete font size, in points.
    #[must_use]
    pub const fn font_size(&self, step: TypeStep) -> f32 {
        self.type_scale_entry(step).size
    }

    /// Resolves a [`TypeStep`] to its pinned font family.
    #[must_use]
    pub const fn font_family(&self, step: TypeStep) -> FontFamily {
        self.type_scale_entry(step).family
    }

    const fn type_scale_entry(&self, step: TypeStep) -> TypeScaleEntry {
        match step {
            TypeStep::Body => self.type_scale.body,
            TypeStep::Heading => self.type_scale.heading,
            TypeStep::Title => self.type_scale.title,
        }
    }

    /// Resolves a [`Radius`] to its concrete corner-rounding value, in points.
    #[must_use]
    pub const fn radius(&self, radius: Radius) -> f32 {
        match radius {
            Radius::Sm => self.radii.sm,
            Radius::Lg => self.radii.lg,
        }
    }
}

impl Default for Theme {
    fn default() -> Self {
        Self::signal_dark()
    }
}

#[cfg(test)]
mod tests {
    use super::Theme;
    use crate::color::ColorRole;
    use crate::font::FontFamily;
    use crate::radius::Radius;
    use crate::spacing::SpacingStep;
    use crate::type_scale::TypeStep;

    #[test]
    fn resolves_every_color_role() {
        let theme = Theme::signal_dark();
        assert_eq!(theme.color(ColorRole::Background).r, 0x0c);
        assert_eq!(theme.color(ColorRole::Accent).r, 0xff);
        assert_eq!(theme.color(ColorRole::Accent).a, 255);
    }

    #[test]
    fn resolves_every_spacing_step_in_increasing_order() {
        let theme = Theme::signal_dark();
        let xs = theme.spacing(SpacingStep::Xs);
        let sm = theme.spacing(SpacingStep::Sm);
        let md = theme.spacing(SpacingStep::Md);
        let lg = theme.spacing(SpacingStep::Lg);
        let xl = theme.spacing(SpacingStep::Xl);
        assert!(xs < sm && sm < md && md < lg && lg < xl);
    }

    #[test]
    fn pins_heading_and_title_to_jetbrains_mono_and_body_to_inter() {
        let theme = Theme::signal_dark();
        assert_eq!(theme.font_family(TypeStep::Body), FontFamily::Sans);
        assert_eq!(theme.font_family(TypeStep::Heading), FontFamily::Mono);
        assert_eq!(theme.font_family(TypeStep::Title), FontFamily::Mono);
    }

    #[test]
    fn resolves_both_radii() {
        let theme = Theme::signal_dark();
        assert!(theme.radius(Radius::Sm) < theme.radius(Radius::Lg));
    }

    #[test]
    fn default_matches_signal_dark() {
        assert_eq!(
            Theme::default().color(ColorRole::Background),
            Theme::signal_dark().color(ColorRole::Background)
        );
    }
}
