//! Headless engine: rebuilds a [`Part`] from scratch and says what happened. Its clients (terminal, interface,
//! MCP server) only see [`build`], [`Build`], [`write_stl`] and [`write_3mf`].

mod names;
mod rebuild;
mod report;
mod sketch;
mod stl;
mod threemf;

pub use oxcad_occt::Shape;
pub use rebuild::{Build, BuiltBody, build};
pub use report::{FeatureReport, Report, SketchReport};
pub use sketch::BuiltSketch;
pub use stl::write_stl;
pub use threemf::write_3mf;
