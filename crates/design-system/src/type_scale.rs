//! The type scale.

/// A named text size on the type scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum TypeStep {
    /// Default body/UI text.
    Body,
    /// Section headings and meta labels.
    Heading,
    /// Page/screen titles.
    Title,
}
