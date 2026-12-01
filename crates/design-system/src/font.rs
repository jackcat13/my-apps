//! The two pinned font families, kind-agnostic (no embedded bytes, no UI-framework types).

/// A pinned font family. An adapter module resolves this to its embedded font data.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum FontFamily {
    /// Inter — body/UI text.
    Sans,
    /// `JetBrains` Mono — headings and meta labels.
    Mono,
}
