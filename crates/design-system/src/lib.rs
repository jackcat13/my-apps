//! Kind-agnostic GUI design tokens and the single dark `Theme`, with an `egui` adapter.
//!
//! The core of this crate (`ColorRole`, `SpacingStep`, `TypeStep`, `Radius`, `FontFamily`,
//! `Theme`) is plain data with no UI-framework types. Apps call into a UI-framework adapter
//! module, gated behind a Cargo feature, to resolve tokens to that framework's own types —
//! the adapter is the only sanctioned styling API for apps that depend on this crate.
#![deny(missing_docs)]

mod color;
#[cfg(feature = "egui")]
pub mod egui;
mod font;
mod radius;
mod spacing;
mod theme;
mod type_scale;

pub use color::{ColorRole, Rgba};
pub use font::FontFamily;
pub use radius::Radius;
pub use spacing::SpacingStep;
pub use theme::Theme;
pub use type_scale::TypeStep;
