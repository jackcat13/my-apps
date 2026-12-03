//! Entry point: set up diagnostics, then hand over to the library. Keep this file thin.
//!
//! wasm32 has no native entry point (the browser loads the `cdylib` directly via
//! `german_teacher::web::WebHandle`, see `src/lib.rs`), so this binary is a no-op there; it
//! still has to compile, since CI's wasm32 clippy pass builds `--bins` too.

#[cfg(not(target_arch = "wasm32"))]
fn main() -> anyhow::Result<()> {
    use tracing_subscriber::EnvFilter;

    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .with_writer(std::io::stderr)
        .init();
    german_teacher::run()
}

#[cfg(target_arch = "wasm32")]
fn main() {}
