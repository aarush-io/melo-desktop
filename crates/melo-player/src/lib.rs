//! Melo's player: keeps the queue and tells the audio engine what to play.
//!
//! The engine plays files and reports what it hears. The player decides what comes next,
//! hands it to the engine early so albums run on without a gap, and sends a [`PlayerEvent`]
//! whenever something the UI or the OS media controls show has changed.

mod keeper;
mod player;
mod queue;
mod similar;

pub use keeper::{Keeper, Save};
pub use player::{Player, PlayerEvent, PrepareError, Prepared, Preparer, SleepRequest};
pub use queue::{Entry, Queue};
pub use similar::{Ask, Ending, Rules, Similar, Step};
