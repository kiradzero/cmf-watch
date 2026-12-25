//! What the terminal does without a watch: commands, the messages they travel in, and the text on the screen.
#![cfg_attr(not(test), no_std)]

pub mod command;
pub mod log;
pub mod page;
pub mod wire;
