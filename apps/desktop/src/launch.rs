//! Explicit host input only. No filesystem discovery or I/O during parsing.
use crate::historical::{HistoryQuery, MAX_HISTORY_PAGE};
use pap_domain::TaskId;
use std::{ffi::OsString, path::PathBuf};

pub const USAGE: &str =
    "pap-desktop [--history | --snapshot <stable-snapshot-path> [--task <id>] [--limit <1..128>]]";
pub const DEFAULT_HISTORY_LIMIT: usize = 20;

#[derive(Debug, Eq, PartialEq)]
pub enum Launch {
    Demo,
    History(Option<HistoryQuery>),
}

pub fn parse_launch(mut args: impl Iterator<Item = OsString>) -> Result<Launch, &'static str> {
    let Some(first) = args.next() else {
        return Ok(Launch::Demo);
    };
    if first == "--history" {
        return if args.next().is_none() {
            Ok(Launch::History(None))
        } else {
            Err(USAGE)
        };
    }
    if first != "--snapshot" {
        return Err(USAGE);
    }
    let path = PathBuf::from(args.next().ok_or(USAGE)?);
    // A missing path must not accidentally interpret the next option as a filename.
    if path.as_os_str().as_encoded_bytes().starts_with(b"--") {
        return Err(USAGE);
    }
    let mut task = None;
    let mut limit = None;
    while let Some(flag) = args.next() {
        let value = args.next().ok_or(USAGE)?.into_string().map_err(|_| USAGE)?;
        match flag.to_str() {
            Some("--task") if task.is_none() => task = Some(TaskId::new(value).map_err(|_| USAGE)?),
            Some("--limit") if limit.is_none() => {
                if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(USAGE);
                }
                limit = Some(
                    value
                        .parse::<usize>()
                        .ok()
                        .filter(|x| (1..=MAX_HISTORY_PAGE).contains(x))
                        .ok_or(USAGE)?,
                );
            }
            _ => return Err(USAGE),
        }
    }
    let query = HistoryQuery::new(path, task, 0, limit.unwrap_or(DEFAULT_HISTORY_LIMIT))
        .map_err(|_| USAGE)?;
    Ok(Launch::History(Some(query)))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn parse(args: &[&str]) -> Result<Launch, &'static str> {
        parse_launch(args.iter().map(OsString::from))
    }

    #[test]
    fn explicit_sources_and_query_limits() {
        assert_eq!(parse(&[]), Ok(Launch::Demo));
        assert_eq!(parse(&["--history"]), Ok(Launch::History(None)));
        let Launch::History(Some(query)) = parse(&[
            "--snapshot",
            "absent file.sqlite3",
            "--limit",
            "2",
            "--task",
            "task-1",
        ])
        .unwrap() else {
            panic!("historical query expected")
        };
        assert_eq!(query.path(), std::path::Path::new("absent file.sqlite3"));
        assert_eq!(query.limit(), 2);
        assert_eq!(query.task_id().unwrap().as_str(), "task-1");
        assert_eq!(query.cursor(), 0);
        let Launch::History(Some(default)) = parse(&["--snapshot", "missing"]).unwrap() else {
            panic!("historical query expected")
        };
        assert_eq!(default.limit(), DEFAULT_HISTORY_LIMIT);
    }

    #[test]
    fn malformed_invocations_do_not_open_any_path() {
        for args in [
            vec!["--task", "task-1"],
            vec!["--snapshot"],
            vec!["--snapshot", "--task", "task-1"],
            vec!["--snapshot", ":memory:"],
            vec!["--snapshot", "file:test"],
            vec!["--snapshot", ""],
            vec!["--snapshot", "path", "--limit", "0"],
            vec!["--snapshot", "path", "--limit", "129"],
            vec!["--snapshot", "path", "--limit", "+1"],
            vec!["--snapshot", "path", "--limit", "1", "--limit", "2"],
            vec!["--snapshot", "path", "--task", "bad\nname"],
            vec!["--snapshot", "path", "--other", "x"],
            vec!["--history", "path"],
        ] {
            assert!(parse(&args).is_err(), "{args:?}");
        }
    }
}
