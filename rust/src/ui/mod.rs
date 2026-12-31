pub mod access;
// The UI uses a native-resolution canvas. encode.rs packs it for the panel.

pub mod canvas;
pub mod encode;
pub mod fonts;
pub mod real;
pub mod refresh;
pub mod screens;
pub mod shape;
pub mod text;
pub mod waveform;

pub const WIDTH: usize = 1620;
pub const EDGE: i32 = 24;
pub const RIGHT: i32 = WIDTH as i32 - EDGE;
pub const INNER: i32 = WIDTH as i32 - 2 * EDGE;
pub const HEIGHT: usize = 2160;

mod marks;
mod solid;

pub mod brush;
pub mod desk;
mod dialog;
pub mod ink;
mod keyboard;
pub mod settings;
pub mod setup;
pub mod status;
pub mod wireless;

pub mod cloud;
mod cloud_rows;
pub mod library;

pub mod navigation;
pub mod touch;
pub mod workspace;

pub mod content;
pub mod layout;
pub mod paper;
