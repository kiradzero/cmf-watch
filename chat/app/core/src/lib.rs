//! The chat with Claude without the watch: what goes over the link, how an answer is laid out, and a keyboard of nine
//! buttons with and without a dictionary.
#![cfg_attr(not(test), no_std)]

pub mod dictionary;
pub mod keys;
pub mod learned;
pub mod line;
pub mod page;
pub mod scroll;
pub mod wire;
