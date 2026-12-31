//! DU2: one owner per desktop session, with no queue or implicit snapshot reads.
//! Keep this owner off the UI thread: even a finished thread may have thread-local
//! destructors to join. The host must drain it before shutting down its executor.
use crate::historical::{
    HistoricalBackend, HistoricalPage, HistoryError, HistoryLoadState, HistoryQuery,
    HistorySession, HistoryTicket,
};
use pap_domain::TaskId;
use std::{io, thread};

pub enum Request {
    Refresh,
    Next,
    Reset,
    Task(TaskId),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Completion {
    Idle,
    Pending,
    /// The session accepted an outcome. Inspect state() for Ready versus Failed.
    Published,
    Discarded,
    WorkerFailed,
}

type Outcome = Result<HistoricalPage, HistoryError>;

struct Active {
    ticket: HistoryTicket,
    handle: thread::JoinHandle<Outcome>,
    discard: bool,
}

pub struct HistoryReader {
    session: HistorySession,
    active: Option<Active>,
    closing: bool,
}

impl HistoryReader {
    pub fn new(query: Option<HistoryQuery>) -> Self {
        Self {
            session: HistorySession::new(query),
            active: None,
            closing: false,
        }
    }

    pub fn state(&self) -> &HistoryLoadState {
        self.session.state()
    }

    /// False means no work was admitted. Never queue a retry or change the path.
    pub fn request(&mut self, request: Request) -> io::Result<bool> {
        self.start(request, |query| HistoricalBackend::new(query).load())
    }

    fn start(
        &mut self,
        request: Request,
        load: impl FnOnce(HistoryQuery) -> Outcome + Send + 'static,
    ) -> io::Result<bool> {
        if self.closing || self.active.is_some() {
            return Ok(false);
        }
        let ticket = match request {
            Request::Refresh => self.session.begin_refresh(),
            Request::Next => self.session.begin_next(),
            Request::Reset => self.session.begin_reset(),
            Request::Task(task) => self.session.begin_task(task),
        };
        let Some(ticket) = ticket else {
            return Ok(false);
        };
        let query = ticket.query().clone();
        let handle = thread::Builder::new()
            .name("pap-history-read".into())
            .spawn(move || load(query))
            .inspect_err(|_| {
                self.session
                    .complete(&ticket, Err(HistoryError::SnapshotUnavailable));
            })?;
        self.active = Some(Active {
            ticket,
            handle,
            discard: false,
        });
        Ok(true)
    }

    /// Forget the view, not the handle. Even switching back before completion
    /// must not re-enable an old result. No source change can replace the path.
    pub fn invalidate(&mut self) {
        if let Some(active) = &mut self.active {
            active.discard = true;
        }
        self.session = HistorySession::new(self.session.query().cloned());
    }

    pub fn poll(&mut self) -> Completion {
        let Some(active) = &self.active else {
            return Completion::Idle;
        };
        if !active.handle.is_finished() {
            return Completion::Pending;
        }
        // Exclusive access prevents admission throughout join and publication.
        let active = self.active.take().expect("checked active read");
        let result = active.handle.join();
        if active.discard {
            return if result.is_err() {
                Completion::WorkerFailed
            } else {
                Completion::Discarded
            };
        }
        let Ok(outcome) = result else {
            self.session
                .complete(&active.ticket, Err(HistoryError::SnapshotUnavailable));
            return Completion::WorkerFailed;
        };
        if self.session.complete(&active.ticket, outcome) {
            Completion::Published
        } else {
            Completion::Discarded
        }
    }

    /// A blocking filesystem read has no cancellation guarantee. A host timeout
    /// is not closure: retain ownership and keep polling until is_closed().
    pub fn begin_close(&mut self) {
        self.closing = true;
        self.invalidate();
    }

    pub fn is_closed(&self) -> bool {
        self.closing && self.active.is_none()
    }
}

impl Drop for HistoryReader {
    fn drop(&mut self) {
        // Last resort for an abandoned owner, never a UI shutdown strategy.
        if let Some(active) = self.active.take() {
            let _ = active.handle.join();
        }
    }
}

#[cfg(test)]
#[path = "history_reader_tests.rs"]
mod tests;
