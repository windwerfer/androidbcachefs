// SPDX-License-Identifier: GPL-2.0-only
//! The word that something is to be told outside the app, for the one thread of Java that waits for it: that a
//! disk is known to be worse than was told (`UsbVolumes.worse`), so that other apps read the roots and the open
//! folders again, or that a notification may have to change (`DiskService.notice`). Rust does not call Java.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// Whether there is news that no wait has given out yet: what comes in between is one.
pub(crate) struct News {
    new: Mutex<bool>,
    came: Condvar,
}

impl News {
    pub(crate) const fn new() -> News {
        News {
            new: Mutex::new(false),
            came: Condvar::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, bool> {
        self.new.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn tell(&self) {
        *self.lock() = true;
        self.came.notify_one();
    }

    /// Whether there is news, which is then given out: waits for it, at most for @limit if there is one.
    pub(crate) fn wait(&self, limit: Option<Duration>) -> bool {
        let new = self.lock();
        let none = |new: &mut bool| !*new;
        let mut new = match limit {
            None => self
                .came
                .wait_while(new, none)
                .unwrap_or_else(PoisonError::into_inner),
            Some(limit) => {
                let waited = self.came.wait_timeout_while(new, limit, none);
                waited.unwrap_or_else(PoisonError::into_inner).0
            }
        };
        std::mem::take(&mut *new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn news_is_given_out_once_however_often_it_came() {
        let news = News::new();
        assert!(!news.wait(Some(Duration::ZERO)));
        news.tell();
        news.tell();
        assert!(news.wait(None), "there before the wait");
        assert!(!news.wait(Some(Duration::from_millis(1))));
    }

    #[test]
    fn a_thread_that_waits_is_woken() {
        static NEWS: News = News::new();
        let waits = std::thread::spawn(|| NEWS.wait(None));
        NEWS.tell();
        assert!(waits.join().expect("the thread that waits"));
    }
}
