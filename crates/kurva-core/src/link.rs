//! The connection a protocol session talks through. WebHID, the Android bridge and the demo simulator each
//! provide one in the browser crate; [`crate::sim::SimLink`] provides one for tests.

use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// The DAC did not answer in time (retryable).
    Timeout,
    Msg(String),
}

impl Error {
    pub fn is_timeout(&self) -> bool {
        matches!(self, Error::Timeout)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Error::Timeout => f.write_str("Request timeout: the DAC did not answer"),
            Error::Msg(m) => f.write_str(m),
        }
    }
}

impl From<String> for Error {
    fn from(s: String) -> Self {
        Error::Msg(s)
    }
}
impl From<&str> for Error {
    fn from(s: &str) -> Self {
        Error::Msg(s.into())
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// Matches an input report (report ID, data without the ID).
pub type Matcher = Box<dyn Fn(u8, &[u8]) -> bool>;

/// Serialised request/reply access to one DAC. Requests never overlap: a session awaits each one.
#[allow(async_fn_in_trait)]
pub trait Link {
    /// Send an output report (padded to the report size by the link).
    async fn send(&self, report_id: u8, data: &[u8]) -> Result<()>;
    /// Send, then wait for the first input report that `matcher` accepts.
    async fn request(&self, report_id: u8, data: &[u8], matcher: Matcher, timeout_ms: u32) -> Result<Vec<u8>>;
    async fn sleep(&self, ms: u32);
    /// Wait until no input arrived for `quiet_ms` (at most 1 s).
    async fn drain(&self, report_id: u8, quiet_ms: u32);
}

impl<T: Link> Link for std::rc::Rc<T> {
    async fn send(&self, report_id: u8, data: &[u8]) -> Result<()> {
        (**self).send(report_id, data).await
    }
    async fn request(&self, report_id: u8, data: &[u8], matcher: Matcher, timeout_ms: u32) -> Result<Vec<u8>> {
        (**self).request(report_id, data, matcher, timeout_ms).await
    }
    async fn sleep(&self, ms: u32) {
        (**self).sleep(ms).await
    }
    async fn drain(&self, report_id: u8, quiet_ms: u32) {
        (**self).drain(report_id, quiet_ms).await
    }
}

/// Progress callback: (step done, steps total, what).
pub type Progress<'a> = &'a dyn Fn(usize, usize, &str);

impl<T: Link> Link for &T {
    async fn send(&self, report_id: u8, data: &[u8]) -> Result<()> {
        (**self).send(report_id, data).await
    }
    async fn request(&self, report_id: u8, data: &[u8], matcher: Matcher, timeout_ms: u32) -> Result<Vec<u8>> {
        (**self).request(report_id, data, matcher, timeout_ms).await
    }
    async fn sleep(&self, ms: u32) {
        (**self).sleep(ms).await
    }
    async fn drain(&self, report_id: u8, quiet_ms: u32) {
        (**self).drain(report_id, quiet_ms).await
    }
}
