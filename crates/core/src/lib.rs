//! EvoBrain core: brains that are not trained, but evolve.
//!
//! * [`genome`]: developmental rules (neuron types, counts, wiring rules,
//!   plasticity parameters) that mutate from parent to child.
//! * [`brain`]: the sparse spiking network grown from a genome, with
//!   dopamine-gated STDP and synapse growth/pruning during life.
//! * [`world`]: the 2D environment, bodies, energy, death and reproduction.
//! * [`config`]: the environmental levers (the only thing we design).
//! * [`stats`]: read-only measurements.
//! * [`camera`]: a brain from the arena watching real images.
//! * [`report`]: experiment reports to share a run (summary, stats, save).
//! * [`auto`]: raises the level by itself once the population settles.
//! * [`photo`]: photos as items and panorama backgrounds.
//! * [`motion`]: the retina's motion cells (brightening / darkening).
//! * [`ego`]: undoes the phone's own turn (gyroscope) before the motion
//!   cells, calibrated from the camera itself.

pub mod auto;
pub mod brain;
pub mod camera;
pub mod config;
pub mod ego;
pub mod genome;
pub mod motion;
pub mod photo;
pub mod report;
pub mod rng;
pub mod stats;
pub mod world;

pub use config::Config;
pub use world::{SaveFile, World};
