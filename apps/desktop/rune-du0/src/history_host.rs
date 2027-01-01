//! The UI owns only bounded mailboxes. The coordinator owns and drains HistoryReader.
use super::{REFRESH_POLL, State, style};
use pap_rune_du0::{
    historical::{HistoryError, HistoryLoadState as Load, HistoryQuery},
    history_reader::{Completion, HistoryReader, Request},
    launch::{Launch, parse_launch},
};
use rune::{El, ScrollSpec, Tx, col, row};
use std::{
    sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender},
    thread,
};

struct Read {
    request: Request,
    invalidate: bool,
}

fn coordinate(
    query: HistoryQuery,
    commands: Receiver<Read>,
    results: SyncSender<Load>,
) -> Result<(), HistoryError> {
    let mut outcome = Ok(());
    let mut reader = HistoryReader::new(Some(query));
    'commands: while let Ok(read) = commands.recv() {
        // The view drops stale replies immediately. Forget the previous page
        // before admitting the first request after switching back.
        if read.invalidate {
            reader.invalidate();
        }
        // Spawn errors are published through the session as SnapshotUnavailable.
        // Rejected requests leave its state intact.
        let _ = reader.request(read.request);
        while reader.poll() == Completion::Pending {
            match commands.recv_timeout(REFRESH_POLL) {
                Err(RecvTimeoutError::Timeout) => continue,
                // No follow-up request can be admitted before publication.
                Ok(_) => {
                    outcome = Err(HistoryError::SnapshotUnavailable);
                    break;
                }
                Err(RecvTimeoutError::Disconnected) => {
                    break 'commands;
                }
            }
        }
        if outcome.is_err() {
            break;
        }
        if results.try_send(reader.state().clone()).is_err() {
            outcome = Err(HistoryError::SnapshotUnavailable);
            break;
        }
    }
    reader.begin_close();
    while !reader.is_closed() {
        match reader.poll() {
            Completion::Pending => thread::park_timeout(REFRESH_POLL),
            Completion::WorkerFailed => outcome = Err(HistoryError::SnapshotUnavailable),
            _ => {}
        }
    }
    outcome
}

struct Owner {
    commands: Option<SyncSender<Read>>,
    results: Receiver<Load>,
    handle: thread::JoinHandle<Result<(), HistoryError>>,
}

pub(super) struct History {
    pub visible: bool,
    owner: Option<Owner>,
    load: Load,
    pending: bool,
    discard: bool,
    show_until: Option<f64>,
}

impl History {
    fn new(query: Option<HistoryQuery>) -> Result<Self, &'static str> {
        let mut history = Self {
            visible: true,
            load: Load::Unconfigured,
            pending: false,
            discard: false,
            show_until: None,
            owner: None,
        };
        if let Some(query) = query {
            let (send, commands) = mpsc::sync_channel(1);
            let (results, recv) = mpsc::sync_channel(1);
            let handle = thread::Builder::new()
                .name("pap-history-owner".into())
                .spawn(move || coordinate(query, commands, results))
                .map_err(|_| "Cannot start the snapshot reader.")?;
            history.owner = Some(Owner {
                commands: Some(send),
                results: recv,
                handle,
            });
            history.load = Load::Idle;
        }
        Ok(history)
    }

    fn enabled(&self) -> bool {
        self.visible
            && !self.pending
            && self
                .owner
                .as_ref()
                .is_some_and(|o| o.commands.is_some() && !o.handle.is_finished())
    }

    fn request(&mut self, request: Request) {
        if !self.enabled() {
            return;
        }
        let Some(tx) = self.owner.as_ref().and_then(|o| o.commands.as_ref()) else {
            return;
        };
        if tx
            .try_send(Read {
                request,
                invalidate: self.discard,
            })
            .is_ok()
        {
            self.discard = false;
            self.pending = true;
            self.show_until = None;
            self.load = Load::Loading;
        } else {
            self.load = Load::Failed(HistoryError::SnapshotUnavailable);
        }
    }

    fn leave(&mut self) {
        self.visible = false;
        self.discard = true;
        if self.owner.is_some() {
            self.load = Load::Idle;
        }
    }

    pub fn close(&mut self) {
        self.discard = true;
        self.reap_finished();
        if let Some(owner) = &mut self.owner {
            owner.commands.take();
        }
        self.reap_finished();
    }

    pub fn closed(&self) -> bool {
        self.owner.is_none()
    }

    fn reap_finished(&mut self) -> bool {
        if !self
            .owner
            .as_ref()
            .is_some_and(|owner| owner.handle.is_finished())
        {
            return false;
        }
        let owner = self.owner.take().expect("finished coordinator exists");
        let expected = owner.commands.is_none();
        self.pending = false;
        self.show_until = None;
        // Never join a running coordinator. Its HistoryReader is already
        // drained, including any blocking filesystem read.
        match (expected, owner.handle.join()) {
            (true, Ok(Ok(()))) => {}
            (_, result) => {
                eprintln!(
                    "PAP history coordinator terminated abnormally: {}",
                    match result {
                        Err(_) => "thread panic",
                        Ok(Err(_)) => "worker failure",
                        Ok(Ok(())) => "unexpected exit",
                    }
                );
                self.load = Load::Failed(HistoryError::SnapshotUnavailable);
            }
        }
        true
    }

    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        if self.reap_finished() {
            return true;
        }
        let Some(owner) = &self.owner else {
            return false;
        };
        if owner.commands.is_none() {
            tx.wake_after(REFRESH_POLL);
            return false;
        }
        if !self.pending {
            return false;
        }
        if !self.discard {
            let until = *self
                .show_until
                .get_or_insert(now + REFRESH_POLL.as_secs_f64());
            if now < until {
                tx.wake_at(until);
                return false;
            }
        }
        let result = match owner.results.try_recv() {
            Ok(value) => value,
            Err(mpsc::TryRecvError::Disconnected) => {
                // The sender may be dropped just before the thread finishes.
                // Keep polling to obtain the actual join result.
                tx.wake_after(REFRESH_POLL);
                return false;
            }
            Err(mpsc::TryRecvError::Empty) => {
                tx.wake_after(REFRESH_POLL);
                return false;
            }
        };
        self.pending = false;
        if !self.discard {
            self.load = result;
        }
        true
    }
}

pub(super) fn launch(
    args: impl Iterator<Item = std::ffi::OsString>,
) -> Result<State, &'static str> {
    let mut state = State::default();
    if let Launch::History(query) = parse_launch(args)
        .map_err(|_| "pap-rune-du0 [--history | --snapshot PATH [--task ID] [--limit 1..128]]")?
    {
        state.history = Some(History::new(query)?);
    }
    Ok(state)
}

pub(super) fn switch(visible: bool) -> El {
    let label = if visible {
        "Use synthetic demo"
    } else {
        "Read-only history"
    };
    style::action_row("switch-source".into(), label, false, move |state, _| {
        if state.closing.is_some() || !state.refresh.is_idle() {
            return;
        }
        if let Some(history) = &mut state.history {
            if visible {
                history.leave();
            } else {
                history.visible = true;
            }
        }
    })
    .child(style::label(label, style::accent(), 13.0))
}

fn button(key: &str, title: &str, enabled: bool, request: fn() -> Request) -> El {
    style::action_row(key.into(), title, true, move |state, _| {
        if let Some(history) = &mut state.history {
            history.request(request());
        }
    })
    .disabled(!enabled)
    .w(130.0)
    .child(style::label(
        title,
        if enabled {
            style::bright()
        } else {
            style::muted()
        },
        14.0,
    ))
}

pub(super) fn view(history: &History) -> El {
    if history.owner.as_ref().is_some_and(|o| o.commands.is_none()) {
        return style::label("Closing read-only history", style::bright(), 16.0)
            .key("history-closing");
    }
    let enabled = history.enabled();
    let more = matches!(&history.load, Load::Ready(page) if page.next_cursor.is_some());
    let mut body = col()
        .key("history")
        .w_full()
        .h_full()
        .fill(style::canvas())
        .px(30.0)
        .pt(28.0)
        .gap(14.0)
        .child(style::label("Read-only history", style::bright(), 28.0))
        .child(style::label(
            "Standalone snapshot · Manager not connected · Real operations unavailable",
            style::muted(),
            14.0,
        ))
        .child(
            row()
                .gap(12.0)
                .child(button("history-refresh", "Refresh", enabled, || {
                    Request::Refresh
                }))
                .child(button("history-reset", "Reset", enabled, || Request::Reset))
                .child(button("history-next", "Next page", enabled && more, || {
                    Request::Next
                })),
        )
        .child(switch(true));
    let message = match &history.load {
        Load::Unconfigured => "No snapshot configured. Restart with --snapshot PATH.",
        Load::Idle if history.pending => "Waiting for the previous read to finish.",
        Load::Idle => "Select Refresh to read the configured snapshot.",
        Load::Loading => "Loading snapshot",
        Load::Failed(error) => error.label(),
        Load::Ready(page) => {
            if let Some(task) = &page.task {
                body = body.child(
                    style::label(
                        format!(
                            "Task {} · Revision {} · {:?}",
                            task.id.as_str(),
                            task.revision,
                            task.state
                        ),
                        style::bright(),
                        16.0,
                    )
                    .key("history-task"),
                );
            }
            let mut events = col()
                .key(format!("global-events-{}", page.cursor))
                .gap(6.0)
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                });
            for event in &page.events {
                let id = event.task_id.clone();
                let title = format!(
                    "#{} · {} · {:?} → {:?}",
                    event.id,
                    id.as_str(),
                    event.from,
                    event.to
                );
                events = events.child(
                    style::action_row(
                        format!("event-{}", event.id),
                        &title,
                        false,
                        move |state, _| {
                            if let Some(history) = &mut state.history {
                                history.request(Request::Task(id.clone()));
                            }
                        },
                    )
                    .child(style::label(&title, style::bright(), 14.0)),
                );
            }
            let count = page.events.len();
            let unit = if count == 1 { "record" } else { "records" };
            let summary = format!("Global events · after {} · {count} {unit}", page.cursor);
            let heading = style::label(&summary, style::accent(), 15.0);
            if page.events.is_empty() {
                body = body.child(heading);
                "No global events."
            } else {
                body = body.child(heading.key("history-status").role("status").label(summary));
                return body.child(events);
            }
        }
    };
    body.child(
        style::label(message, style::bright(), 15.0)
            .key("history-status")
            .role("status")
            .label(message),
    )
}

#[cfg(test)]
#[path = "history_host_tests.rs"]
mod tests;
