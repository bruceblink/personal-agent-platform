//! Bounded control-plane entrypoint.
//!
//! The application layer owns command parsing and output. Durable state,
//! lifecycle rules, authorization checks, and event persistence remain in the
//! pap-storage infrastructure crate. This boundary follows the CompanyOS
//! distinction between apps and reusable packages without adding a service
//! runtime or external side effects.

use pap_domain::TaskId;
use pap_storage::SqliteStore;
use std::{env, process};

fn usage() -> ! {
    eprintln!("usage: pap-control-plane <events|ack|get> <db-path> [arguments]");
    process::exit(2);
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let command = args.next().unwrap_or_else(|| usage());
    let path = args.next().unwrap_or_else(|| usage());
    let mut store = SqliteStore::open_persisted(&path).map_err(|error| {
        eprintln!("open failed: {error}");
        error
    })?;

    match command.as_str() {
        "events" => {
            let cursor = args
                .next()
                .map(|value| value.parse::<u64>())
                .transpose()?
                .unwrap_or(0);
            let limit = args
                .next()
                .map(|value| value.parse::<usize>())
                .transpose()?
                .unwrap_or(100);
            if args.next().is_some() || limit == 0 {
                usage();
            }
            for event in store.events_after(cursor, limit)? {
                println!(
                    "id={} task={:?} subject={:?} transition={:?}",
                    event.id, event.task_id, event.subject, event.transition
                );
            }
        }
        "ack" => {
            let event_id = args
                .next()
                .unwrap_or_else(|| usage())
                .parse::<u64>()?;
            if args.next().is_some() || event_id == 0 {
                usage();
            }
            store.acknowledge(event_id)?;
        }
        "get" => {
            let id = TaskId::new(args.next().unwrap_or_else(|| usage()))?;
            if args.next().is_some() {
                usage();
            }
            println!("{:?}", store.get(&id)?);
        }
        _ => usage(),
    }

    Ok(())
}
