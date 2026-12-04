//! Minimal control-plane CLI for durable event recovery and task control.
//!
//! Event inspection and Outbox ACK are read-only with respect to task state.
//! The explicit `cancel` command mutates durable task state through the
//! authoritative store and requires the caller's expected revision.
//! This binary does not submit tasks, execute Mock work, or invoke capabilities.
use pap_domain::TaskId;
use pap_storage::SqliteStore;
use std::{env, process};

fn usage() -> ! {
    eprintln!("usage: pap-storage <events|ack|get|cancel> <db-path> [cursor] [limit|event-id|task-id] [expected-revision]");
    process::exit(2);
}

fn main() {
    let mut args = env::args().skip(1);
    let command = args.next().unwrap_or_else(|| usage());
    let path = args.next().unwrap_or_else(|| usage());
    let mut store = match SqliteStore::open_persisted(&path) {
        Ok(store) => store,
        Err(error) => {
            eprintln!("open failed: {error}");
            process::exit(1);
        }
    };
    let result = match command.as_str() {
        "events" => {
            let cursor = args
                .next()
                .map(|value| value.parse::<u64>())
                .transpose()
                .unwrap_or_else(|_| usage())
                .unwrap_or(0);
            let limit = args
                .next()
                .map(|value| value.parse::<usize>())
                .transpose()
                .unwrap_or_else(|_| usage())
                .unwrap_or(100);
            if args.next().is_some() || limit == 0 {
                usage();
            }
            match store.events_after(cursor, limit) {
                Ok(events) => {
                    for event in events {
                        println!(
                            "id={} task={:?} subject={:?} transition={:?}",
                            event.id, event.task_id, event.subject, event.transition
                        );
                    }
                    Ok(())
                }
                Err(error) => Err(error),
            }
        }
        "ack" => {
            let event_id = args
                .next()
                .unwrap_or_else(|| usage())
                .parse::<u64>()
                .unwrap_or_else(|_| usage());
            if args.next().is_some() || event_id == 0 {
                usage();
            }
            store.acknowledge(event_id)
        }
        "get" => {
            let id =
                TaskId::new(args.next().unwrap_or_else(|| usage())).unwrap_or_else(|_| usage());
            if args.next().is_some() {
                usage();
            }
            match store.get(&id) {
                Ok(record) => {
                    println!("{record:?}");
                    Ok(())
                }
                Err(error) => Err(error),
            }
        }
        "cancel" => {
            let id =
                TaskId::new(args.next().unwrap_or_else(|| usage())).unwrap_or_else(|_| usage());
            let revision = args
                .next()
                .unwrap_or_else(|| usage())
                .parse::<u64>()
                .unwrap_or_else(|_| usage());
            if args.next().is_some() {
                usage();
            }
            match store.cancel(&id, revision) {
                Ok(record) => {
                    println!("{record:?}");
                    Ok(())
                }
                Err(error) => Err(error),
            }
        }
        _ => usage(),
    };
    if let Err(error) = result {
        eprintln!("{command} failed: {error}");
        process::exit(1);
    }
}
