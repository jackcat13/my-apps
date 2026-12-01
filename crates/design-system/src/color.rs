//! Semantic color roles and the concrete color value backing them.

/// A semantic color name apps ask for, never a raw hex value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ColorRole {
    /// The app's outermost background, behind every surface.
    Background,
    /// A primary content surface (cards, panels, the main window fill).
    Surface,
    /// A surface raised one step above [`ColorRole::Surface`] (dividers, subtle elevation).
    SurfaceElevated,
    /// Default readable text.
    TextPrimary,
    /// De-emphasized text (captions, placeholders, secondary labels).
    TextMuted,
    /// The sparse signal color: links, selection, primary actions.
    Accent,
    /// A positive/confirming status.
    Success,
    /// A negative/error status.
    Danger,
}

/// An 8-bit RGBA color value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgba {
    /// Red channel.
    pub r: u8,
    /// Green channel.
    pub g: u8,
    /// Blue channel.
    pub b: u8,
    /// Alpha channel (255 = fully opaque).
    pub a: u8,
}

impl Rgba {
    /// Builds a color from its channels.
    #[must_use]
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// Builds a fully opaque color from its red/green/blue channels.
    #[must_use]
    pub const fn opaque(r: u8, g: u8, b: u8) -> Self {
        Self::new(r, g, b, 255)
    }
}
