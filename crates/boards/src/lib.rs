//! Mind maps, connections and relation maps, and the board they lie on.

mod board;
pub mod connections;
mod forces;
mod host;
pub mod map;
pub mod mindmap;
#[cfg(test)]
mod testing;

pub use host::{Host, Where};
