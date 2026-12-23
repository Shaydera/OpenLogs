use std::thread;
use std::time::Duration;

use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FetchError {
    #[error("{url} answered HTTP status {code}")]
    Status { url: String, code: u16 },
    #[error("{url} could not be read: {message}")]
    Transport { url: String, message: String },
}

/// Downloads a URL into memory. Abstracted so tests run offline.
pub trait Fetch: Send + Sync {
    fn get(&self, url: &str) -> Result<Vec<u8>, FetchError>;
}

/// How often a failing request is tried, and the wait before its first retry, doubled for each
/// later one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Retry {
    pub attempts: u32,
    pub first_wait: Duration,
}

impl Retry {
    /// wago.tools now and then turns a request away, even with HTTP 400, or lets it time out,
    /// and answers it on a later try. Waits 5, 10, 20 and 40 s.
    pub const DOWNLOADS: Retry = Retry {
        attempts: 5,
        first_wait: Duration::from_secs(5),
    };

    /// Tries `attempt` until it succeeds or the tries run out, and then returns its last error.
    /// `stop_before` is asked before each try; an error from it ends the tries at once.
    pub fn run<T, E>(
        &self,
        mut stop_before: impl FnMut() -> Option<E>,
        mut attempt: impl FnMut() -> Result<T, E>,
    ) -> Result<T, E> {
        let mut tried = 0;
        let mut wait = self.first_wait;
        loop {
            if let Some(error) = stop_before() {
                return Err(error);
            }
            tried += 1;
            match attempt() {
                Ok(value) => return Ok(value),
                Err(error) if tried >= self.attempts => return Err(error),
                Err(_) => {
                    thread::sleep(wait);
                    wait *= 2;
                }
            }
        }
    }
}

/// A [`Fetch`] that asks a failed download again as its [`Retry`] says.
pub struct Retrying<F> {
    pub inner: F,
    pub retry: Retry,
}

impl<F: Fetch> Fetch for Retrying<F> {
    fn get(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        self.retry.run(|| None, || self.inner.get(url))
    }
}

/// A [`Fetch`] that waits before each request, for a site that turns quick ones away.
pub struct Paced<F> {
    pub inner: F,
    pub gap: Duration,
}

impl<F: Fetch> Fetch for Paced<F> {
    fn get(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        thread::sleep(self.gap);
        self.inner.get(url)
    }
}
