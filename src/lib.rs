//! A falling-sand cellular automaton: every cell is one material, and all
//! motion comes from local rules. See [`World`] for the simulation, [`scene`]
//! for the built-in set-ups and [`wasm`] for the browser interface.

mod light;
mod material;
mod render;
mod rng;
mod rules;
pub mod scene;
mod toy;
pub mod wasm;
mod world;

pub use material::Material;
pub use render::Renderer;
pub use toy::{Toy, FRAME_H, FRAME_W, WORLD_H, WORLD_W};
pub use world::{Cell, World, CHUNK};
