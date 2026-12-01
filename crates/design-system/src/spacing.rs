//! The spacing scale.

/// A named step on the 5-step spacing scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SpacingStep {
    /// Tightest spacing (hairline gaps, icon padding).
    Xs,
    /// Small spacing (compact padding).
    Sm,
    /// Default spacing (most padding and gaps).
    Md,
    /// Large spacing (section gaps).
    Lg,
    /// Largest spacing (page-level margins).
    Xl,
}
