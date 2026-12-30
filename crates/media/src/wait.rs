//! Waiting for Windows' slow answers, but never forever.
use std::{
    sync::mpsc::{SyncSender, sync_channel},
    time::Duration,
};
use windows::{Win32::Foundation::E_ABORT, core::*};

/// `start` hands the answer to the channel when it's there. After `most` it's an error, and a late answer goes nowhere.
///
/// `within(SECOND, |tx| op.when(move |r| drop(tx.send(r))))`
pub fn within<T: Send + 'static>(most: Duration, start: impl FnOnce(SyncSender<Result<T>>) -> Result<()>) -> Result<T> {
    let (tx, rx) = sync_channel(1);
    start(tx)?;
    rx.recv_timeout(most).unwrap_or_else(|_| Err(Error::from_hresult(E_ABORT)))
}
