//! DU1-B ownership boundary for synthetic refresh only. No runtime, I/O or Manager.
//! The host must poll on its UI thread and finish closing before dropping the owner.
use std::thread::{self, JoinHandle};

use crate::client::{
    ClientBackend, ClientError, ClientState, DemoScenario, MockBackend, RefreshTicket, Snapshot,
    local_load_time,
};

type ResultData = Result<Snapshot, ClientError>;

struct Active {
    ticket: RefreshTicket,
    handle: JoinHandle<ResultData>,
}

/// Owns at most one running thread and one latest pending ticket.
/// A superseded ticket may finish, but cannot publish a stale snapshot.
#[derive(Default)]
pub struct RefreshOwner {
    active: Option<Active>,
    pending: Option<RefreshTicket>,
    closing: bool,
}

impl RefreshOwner {
    /// Returns false after close begins, or if the client exhausted generations.
    pub fn request(&mut self, client: &mut ClientState, scenario: DemoScenario) -> bool {
        if self.closing {
            return false;
        }
        self.pending = client.begin_refresh(scenario);
        if self.pending.is_none() {
            return false;
        }
        self.start_pending(client);
        true
    }

    fn start_pending(&mut self, client: &mut ClientState) -> bool {
        if self.closing || self.active.is_some() {
            return false;
        }
        let Some(ticket) = self.pending.take() else {
            return false;
        };
        match thread::Builder::new()
            .name("pap-synthetic-refresh".into())
            .spawn(move || MockBackend::new(ticket.scenario()).load())
        {
            Ok(handle) => {
                self.active = Some(Active { ticket, handle });
                false
            }
            Err(_) => client.complete_refresh(ticket, Err(ClientError::DemoWorkerFailed), None),
        }
    }

    /// Never waits on an unfinished worker. Its slot is freed only after joining.
    /// Returns true if the current generation accepted a result.
    pub fn poll(&mut self, client: &mut ClientState) -> bool {
        if !self.active.as_ref().is_some_and(|a| a.handle.is_finished()) {
            return false;
        }
        let active = self.active.take().expect("finished active worker");
        let result = active
            .handle
            .join()
            .unwrap_or(Err(ClientError::DemoWorkerFailed));
        if self.closing {
            return false;
        }
        let published = client.complete_refresh(active.ticket, result, local_load_time());
        self.start_pending(client) || published
    }

    /// Prevents further refresh, discards only not-yet-started work, and suppresses late results.
    /// The host must keep polling until `is_closed`; this is not a claim of cancellation.
    pub fn begin_close(&mut self) {
        self.closing = true;
        self.pending = None;
    }

    pub fn is_idle(&self) -> bool {
        self.active.is_none() && self.pending.is_none()
    }

    pub fn is_closed(&self) -> bool {
        self.closing && self.active.is_none()
    }
}

impl Drop for RefreshOwner {
    fn drop(&mut self) {
        // The synthetic backend is finite pure CPU work. Never detach an owned worker.
        // The host must finish the explicit nonblocking close handshake before dropping
        // on the UI thread; this fallback is only for final owner destruction.
        if let Some(active) = self.active.take() {
            let _ = active.handle.join();
        }
    }
}

#[cfg(test)]
#[path = "refresh_tests.rs"]
mod tests;
