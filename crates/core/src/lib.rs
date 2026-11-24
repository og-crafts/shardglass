//! Shardglass without the window: everything the app does goes through [`App::call`].
pub mod ai;
pub mod app;
pub mod diagnose;
pub mod gate;
pub mod mcp;
pub mod privacy;
pub mod store;
pub mod tools;
pub mod transport;
pub use app::App;
