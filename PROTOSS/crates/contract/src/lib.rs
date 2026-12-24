//! Contracts between modules, and everything that follows from them.
//!
//! A module never names another module it needs. It names a **contract** and the version it was written for (`voice@1.2`).
//! Whoever provides that is as good as any other. So a module can be replaced by anything that keeps its contracts, and
//! before a change is made it can be proved that everyone still finds what they need ([`plan()`]).
//!
//! * [`manifest`]: what a module says about itself.
//! * [`define`]: what a contract promises, and whether a newer version keeps the promise.
//! * [`plan()`]: who gets what from whom, which adapters are needed, or why it does not fit.
//! * [`store`]: packages on the card, never changed once they are there; and generations, the sets that ran.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod define;
pub mod manifest;
mod plan;
pub mod store;

pub use define::Definition;
pub use manifest::{Dir, Kind, Manifest, Port, Sort, Version};
pub use plan::{plan, Plan, Problem};
pub use store::{Gen, Pack, Store};
