//! Corner-rounding values.

/// A named corner-rounding value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Radius {
    /// Sharp, small rounding (buttons, inputs, small controls).
    Sm,
    /// Larger rounding (cards, windows).
    Lg,
}
