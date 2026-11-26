//! # toile-core
//!
//! Pattern drafting, garment cloth simulation, import/export and software rendering for the
//! Toile studio. Pure `std` Rust with no dependencies. Units are centimetres, grams, seconds.

pub mod body;
pub mod catwalk;
pub mod draft;
pub mod expr;
pub mod fabric;
pub mod garments;
pub mod geom;
pub mod hats;
pub mod history;
pub mod io;
pub mod json;
pub mod mesh;
pub mod pattern;
pub mod png;
pub mod print;
pub mod refimage;
pub mod render;
pub mod runner;
pub mod scene;
pub mod sim;
pub mod sketch;
pub mod studio;
pub mod table;
pub mod units;

pub use body::{Body, Measurements};
pub use draft::{DraftParams, Garment};
pub use fabric::{Fabric, Print};
pub use pattern::{Pattern, Piece, Seam, Side};
pub use sim::Cloth;
