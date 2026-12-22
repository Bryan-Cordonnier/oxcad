//! Headless engine: rebuilds a [`Part`] from scratch and says what happened. Its clients (terminal, interface,
//! MCP server) only see [`build`], [`Build`] and [`write_stl`].

mod names;
mod rebuild;
mod report;
mod sketch;
mod stl;

pub use oxcad_occt::Shape;
pub use rebuild::{Build, BuiltBody, build};
pub use report::{FeatureReport, Report};
pub use stl::write_stl;
