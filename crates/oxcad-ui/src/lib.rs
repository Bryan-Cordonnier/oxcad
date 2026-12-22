//! The Oxcad window. Logic without a screen: [`document`], [`session`], [`scene`], [`camera`], [`words`].
//! On the screen: [`app`] places the panels, each in its own file of `panels/`.

pub mod app;
pub mod camera;
pub mod document;
mod panels;
mod render;
pub mod scene;
pub mod session;
pub mod words;
mod worker;
