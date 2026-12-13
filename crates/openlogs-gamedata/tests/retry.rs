use std::sync::Mutex;
use std::time::Duration;

use openlogs_gamedata::{Fetch, FetchError, Retry, Retrying};

const URL: &str = "https://wago.tools/db2/SpellMisc/csv";

/// Turns the first `refusals` requests away with HTTP 400, as wago.tools now and then does.
struct Refusing {
    refusals: Mutex<u32>,
    asked: Mutex<u32>,
}

impl Refusing {
    fn new(refusals: u32) -> Retrying<Self> {
        Retrying {
            inner: Self {
                refusals: Mutex::new(refusals),
                asked: Mutex::new(0),
            },
            retry: Retry {
                attempts: 3,
                first_wait: Duration::ZERO,
            },
        }
    }
}

impl Fetch for Refusing {
    fn get(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        *self.asked.lock().unwrap() += 1;
        let mut refusals = self.refusals.lock().unwrap();
        if *refusals > 0 {
            *refusals -= 1;
            return Err(FetchError::Status {
                url: url.to_string(),
                code: 400,
            });
        }
        Ok(b"ID\n".to_vec())
    }
}

#[test]
fn a_turned_away_download_is_asked_again() {
    let fetch = Refusing::new(2);

    assert_eq!(fetch.get(URL).unwrap(), b"ID\n");
    assert_eq!(*fetch.inner.asked.lock().unwrap(), 3);
}

#[test]
fn a_download_turned_away_on_every_try_names_its_url() {
    let fetch = Refusing::new(u32::MAX);

    let err = fetch.get(URL).unwrap_err();

    assert_eq!(
        err,
        FetchError::Status {
            url: URL.to_string(),
            code: 400
        }
    );
    assert_eq!(*fetch.inner.asked.lock().unwrap(), 3);
}
