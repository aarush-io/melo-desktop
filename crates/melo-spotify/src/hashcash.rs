//! Spotify's Hashcash proof of work, asked for by ClientToken and Login5: find 16 bytes that,
//! after `prefix`, give a SHA-1 hash ending in enough zero bits. Same layout as the Android
//! app's `Hashcash.kt`.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use sha1::{Digest, Sha1};

use crate::{Error, Result};

/// Give up rather than spin for ever on a challenge too hard for this computer.
const LIMIT: Duration = Duration::from_secs(30);

pub fn solve(context: &[u8], prefix: &[u8], bits: u32) -> Result<[u8; 16]> {
    if bits > 64 || prefix.is_empty() || prefix.len() > 256 {
        return Err(Error::Protocol("invalid Hashcash challenge".into()));
    }
    let digest = Sha1::digest(context);
    let seed = u64::from_be_bytes(digest[12..20].try_into().expect("8 bytes"));
    let workers = std::thread::available_parallelism().map_or(1, |n| n.get().clamp(1, 4)) as u64;
    let found = Arc::new(AtomicBool::new(false));
    let started = Instant::now();
    let handles: Vec<_> = (0..workers)
        .map(|worker| {
            let prefix = prefix.to_vec();
            let found = found.clone();
            std::thread::spawn(move || -> Option<[u8; 16]> {
                let mut input = prefix.clone();
                input.extend_from_slice(&[0u8; 16]);
                let at = prefix.len();
                let mut counter = worker;
                let mut tries = 0u32;
                loop {
                    tries = tries.wrapping_add(1);
                    if tries.is_multiple_of(1024)
                        && (found.load(Ordering::Relaxed) || started.elapsed() > LIMIT)
                    {
                        return None;
                    }
                    input[at..at + 8].copy_from_slice(&seed.wrapping_add(counter).to_be_bytes());
                    input[at + 8..at + 16].copy_from_slice(&counter.to_be_bytes());
                    let hash = Sha1::digest(&input);
                    let tail = u64::from_be_bytes(hash[12..20].try_into().expect("8 bytes"));
                    if tail.trailing_zeros() >= bits {
                        found.store(true, Ordering::Relaxed);
                        let mut out = [0u8; 16];
                        out.copy_from_slice(&input[at..]);
                        return Some(out);
                    }
                    counter += workers;
                }
            })
        })
        .collect();
    let mut answer = None;
    for h in handles {
        if let Ok(Some(a)) = h.join()
            && answer.is_none()
        {
            answer = Some(a);
        }
    }
    answer.ok_or_else(|| {
        Error::Protocol("solving Spotify's sign-in check took too long; try again".into())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_a_suffix_with_enough_zero_bits() {
        let prefix = b"melo-test-prefix";
        let suffix = solve(b"context", prefix, 12).unwrap();
        let mut input = prefix.to_vec();
        input.extend_from_slice(&suffix);
        let hash = Sha1::digest(&input);
        let tail = u64::from_be_bytes(hash[12..20].try_into().unwrap());
        assert!(tail.trailing_zeros() >= 12);
    }

    #[test]
    fn refuses_impossible_challenges() {
        assert!(solve(b"", b"", 10).is_err());
        assert!(solve(b"", b"x", 65).is_err());
    }
}
