//! Song lyrics: reading LRC text and looking songs up on LRCLIB.
//!
//! YouTube Music's own lyrics come from `melo-youtube`; the shell tries LRCLIB first because
//! it has timings, and falls back to YouTube Music's plain text.

mod clean;
pub mod lrc;
pub mod lrclib;
pub mod netease;
pub mod rank;

pub use clean::{clean_artist, clean_title};
pub use lrc::{parse_lrc, to_lrc};
pub use lrclib::{Lrclib, Query};
pub use netease::NetEase;
pub use rank::{drop_copies, rank_candidates};
