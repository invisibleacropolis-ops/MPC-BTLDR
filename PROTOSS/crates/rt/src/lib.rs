//! The real-time plane.
//!
//! All modules with a real-time part share one block of memory, the **arena**. In every period the **host** (the module
//! that keeps the time) works through the graph: it wakes the modules of a stage, waits until they are done, and goes
//! on to the next. Each module reads what others have written and writes only into its own slot.
//!
//! What this gives:
//! * A module is a process. If it dies or hangs, it is silent. The host waits for nobody beyond their share of the period,
//!   and stops waiting at all for one that is late [`STRIKES`] times running.
//! * The graph is changed between two periods, in one step: a new version of a module takes over from one sample to the next.
//! * Nothing here locks or allocates. The core writes a new graph beside the old one and points to it.
//!
//! `unsafe` is confined to [`sys`] and [`arena::Map`]: system calls, and atomics at checked places in shared memory.

#![warn(missing_docs)]
#![deny(unsafe_op_in_unsafe_fn)]

pub mod arena;
pub mod beat;
pub mod driver;
pub mod event;
pub mod graph;
pub mod post;
pub mod run;
pub mod sys;

pub use arena::{Arena, Block, SlotStats, SLOTS};
pub use beat::Beat;
pub use driver::{Driver, Tick};
pub use event::{Event, What};
pub use post::Post;
pub use graph::{Edge, Graph, GraphError};
pub use run::{Host, Io, Node, Seat};

/// Longest period, in frames.
pub const FRAMES: usize = 1024;
/// Audio channels of a module in each direction.
pub const CHANNELS: usize = 8;
/// Events a module can send in one period.
pub const EVENTS: usize = 512;
/// Events of the last periods that are kept for a listener who missed them.
pub const KEPT: usize = 256;
/// So many periods late in a row, and the host no longer waits for a module.
pub const STRIKES: u32 = 3;
/// So many periods on time in a row, and it waits for it again.
pub const PARDON: u32 = 32;
