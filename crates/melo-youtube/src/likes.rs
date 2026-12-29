//! Likes on their way to YouTube Music: what is waiting, and what a failed one means.

use std::collections::VecDeque;

use crate::{Auth, Result};

/// A song the listener liked, or stopped liking.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wish {
    pub video_id: String,
    pub liked: bool,
}

/// The likes waiting to be sent, one at a time and in the order they were made. Each belongs
/// to the account that was signed in when it was made.
#[derive(Default)]
pub struct Likes {
    waiting: VecDeque<(Auth, Wish)>,
}

impl Likes {
    /// Adds a wish. A song changed again before its turn is sent once, as it was last wanted.
    pub fn add(&mut self, auth: Auth, wish: Wish) {
        match self
            .waiting
            .iter_mut()
            .find(|(a, w)| w.video_id == wish.video_id && a.same_account(&auth))
        {
            Some(slot) => *slot = (auth, wish),
            None => self.waiting.push_back((auth, wish)),
        }
    }

    /// The next one to send for the account signed in now. Those made with another account
    /// are dropped: they must not land in this one.
    pub fn next(&mut self, now: Option<&Auth>) -> Option<Wish> {
        self.waiting
            .retain(|(a, _)| now.is_some_and(|n| n.same_account(a)));
        self.waiting.pop_front().map(|(_, w)| w)
    }

    /// Whether the song was changed again while an earlier change was being sent.
    pub fn waits(&self, video_id: &str) -> bool {
        self.waiting.iter().any(|(_, w)| w.video_id == video_id)
    }
}

/// Sends a change once. If that fails, reads how things are before calling it a failure.
pub(crate) fn settle(
    want: bool,
    send: impl FnOnce() -> Result<()>,
    read: impl FnOnce() -> Result<Option<bool>>,
) -> (Option<bool>, Result<()>) {
    let Err(e) = send() else {
        return (Some(want), Ok(()));
    };
    match read() {
        Ok(Some(now)) if now == want => (Some(now), Ok(())),
        Ok(now) => (now, Err(e)),
        Err(_) => (None, Err(e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Error;

    fn auth(user: u32, cookies: &str) -> Auth {
        Auth {
            cookies: cookies.into(),
            sapisid: "s".into(),
            auth_user: user,
            page_id: None,
        }
    }

    fn wish(id: &str, liked: bool) -> Wish {
        Wish {
            video_id: id.into(),
            liked,
        }
    }

    #[test]
    fn likes_go_out_in_order_and_a_change_of_mind_goes_once() {
        let me = auth(0, "a");
        let mut likes = Likes::default();
        likes.add(me.clone(), wish("one", true));
        likes.add(me.clone(), wish("two", true));
        likes.add(me.clone(), wish("one", false));
        assert_eq!(likes.next(Some(&me)), Some(wish("one", false)));
        assert!(!likes.waits("one"));
        assert!(likes.waits("two"));
        assert_eq!(likes.next(Some(&me)), Some(wish("two", true)));
        assert_eq!(likes.next(Some(&me)), None);
    }

    #[test]
    fn a_like_never_lands_in_another_account() {
        let mut likes = Likes::default();
        likes.add(auth(0, "a"), wish("one", true));
        assert_eq!(likes.next(Some(&auth(1, "a"))), None);
        likes.add(auth(0, "a"), wish("one", true));
        assert_eq!(likes.next(None), None);
        // Refreshed cookies are still the same account.
        likes.add(auth(0, "a"), wish("one", true));
        assert_eq!(likes.next(Some(&auth(0, "b"))), Some(wish("one", true)));
    }

    #[test]
    fn a_timeout_is_checked_by_reading_not_by_sending_again() {
        let fail = || Err(Error::Network("timeout".into()));
        // It arrived after all.
        let (now, result) = settle(true, fail, || Ok(Some(true)));
        assert_eq!(now, Some(true));
        assert!(result.is_ok());
        // It didn't.
        let (now, result) = settle(true, fail, || Ok(Some(false)));
        assert_eq!(now, Some(false));
        assert!(matches!(result, Err(Error::Network(_))));
        // Nobody can say.
        let (now, result) = settle(true, fail, || Err(Error::Status(500)));
        assert_eq!(now, None);
        assert!(matches!(result, Err(Error::Network(_))));
        // A like that went through isn't looked up.
        let (now, result) = settle(false, || Ok(()), || panic!("read without need"));
        assert_eq!(now, Some(false));
        assert!(result.is_ok());
    }
}
