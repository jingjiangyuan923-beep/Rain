//! Integrated hybrid terminal subsystem: shell discovery, ConPTY/Job Object session, and grid view.

pub mod env;
pub mod preview;
pub mod session;
#[cfg(feature = "ui")]
pub mod view;
