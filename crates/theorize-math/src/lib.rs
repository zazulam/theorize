//! Native maths for Theorize: no I/O, no threads required; builds for native and wasm32.
//!
//! Modules are ports of the v1 prototype (`../math-visualizer/js`), each with tests
//! built from known mathematical facts.

pub mod complex;
pub mod groups;
pub mod linalg;
pub mod ode;
pub mod rings;
