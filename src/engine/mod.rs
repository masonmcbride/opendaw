//! Musical values, reversible edits and rendering. Hosts supply I/O.
pub mod manifold;
mod plan;
pub mod processor;
pub mod score;
mod song;
mod wav;

pub type Result<T> = core::result::Result<T, &'static str>;
pub use plan::Plan;
pub use song::*;

#[cfg(any(desktop, test))]
mod edit;
#[cfg(any(desktop, test))]
pub use edit::{CHORDS, Edit, History, Op, voicing};
#[cfg(any(desktop, test))]
pub use plan::Transport;

#[cfg(test)]
mod tests;
