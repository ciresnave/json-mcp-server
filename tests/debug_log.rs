// SPDX-License-Identifier: MIT OR Apache-2.0
//! `MCP_DEBUG_LOG` lines start with a UTC timestamp `[YYYY-MM-DD HH:MM:SS.mmm]`.

use std::io::Write;
use std::process::{Command, Stdio};

#[test]
fn debug_log_lines_carry_millisecond_timestamps() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("mcp.log");
    // This format sorts as text in time order.
    let utc_now = || {
        jiff::Timestamp::now()
            .strftime("%Y-%m-%d %H:%M:%S%.3f")
            .to_string()
    };
    let before = utc_now();
    let mut child = Command::new(env!("CARGO_BIN_EXE_json-mcp-server"))
        .env("MCP_DEBUG_LOG", &log)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n")
        .unwrap();
    assert!(child.wait().unwrap().success());
    let after = utc_now();

    let text = std::fs::read_to_string(&log).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 2, "{text}");
    for (line, direction) in lines.iter().zip(["INCOMING", "OUTGOING"]) {
        // Every digit becomes 'd', so the whole prefix is compared at once.
        let shape: String = line
            .chars()
            .take(26)
            .map(|c| if c.is_ascii_digit() { 'd' } else { c })
            .collect();
        assert_eq!(shape, "[dddd-dd-dd dd:dd:dd.ddd] ", "{line}");
        assert!(line[26..].starts_with(direction), "{line}");
        let stamp = &line[1..24];
        assert!(
            *before <= *stamp && *stamp <= *after,
            "{stamp} is not UTC between {before} and {after}"
        );
    }
}
