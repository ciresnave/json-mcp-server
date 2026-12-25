# Changelog

## 0.5.3 - 2026-12-25 (allocated by pm-assist; dependency updates, dev-dependency only, not breaking)

- Dependencies at their newest releases: `jiff` 1.1.1 and `tokio` 1.55; the `jsonschema` dev-dependency 0.64 to 0.67 (tests only, no change to the shipped API).

## 0.5.2 - 2026-12-17 (allocated by pm-assist; CI only; not breaking)

- CI: the `deny` job's cargo-deny action is repinned to the composite action's fixed defaults (`--all-features`, the Docker action's argument order).

## 0.5.1 - 2026-12-17 (allocated by pm-assist; not breaking)

- CI: the `deny` job runs cargo-deny from the checksummed release binary of CodeRipper's composite action (no Docker Hub pull).

## 0.5.0 - 2026-12-15 (allocated by pm-assist; **BREAKING**)

### Changed
- The protocol is now served by [`mcpant`](https://crates.io/crates/mcpant) 0.2.0 (over `rmcp`) in place of this crate's own implementation. The tools, their schemas and their results are unchanged.
- **BREAKING (library):** the `mcp` module is removed. `JsonToolsHandler` implements `mcpant::backend::ToolBackend` (`definitions`, `call`) in place of `ToolHandler` (`get_tools`, `call_tool`); the other tool types no longer implement a trait.
- **BREAKING (protocol):** a failing tool and an unknown tool answer with an `isError` result, not a JSON-RPC error (-32603, -32602).
- **BREAKING (protocol):** a handshake-era client must send `initialize` before `tools/list` or `tools/call`.
- **BREAKING (protocol):** one input line longer than 16 MiB is refused (-32600), so `json-write` cannot be given more data than that in one call.
- `tools/list` and `server/discover` now send `ttlMs: 0` and `cacheScope: "private"` (were 300000 and `"public"`).
- A line that is not JSON is ignored (it used to get an error with a null id).
- Calls still run one at a time, in the order received.

## 0.4.2 - 2026-12-15 (allocated by pm-assist; not breaking)

### Changed
- `json-query` also evaluates these while parsing, instead of loading the whole file: a filter (`[?...]`), a negative index, a slice, a union of names or indexes, and `..name`, after a simple path and followed by steps that do not use `$` or `,`. Results are unchanged. Still parsed whole: `..*`, `..[N]`, filters that use `$`, and more than one of these in ways that need several values at once. Memory depends on what the path has to hold; for example a filter holds one element at a time, and a slice with a negative end or step holds every match.
- `json-read` of a single large object with `offset` above 0 checks the document without building it.
- Results are no longer copied twice on their way into the response.
- CI: the CodeRipper portfolio pin moves to 45a04632 (CodeRipper 0.48.27).
- Documentation: one internal record was removed from the repository.

## 0.4.1 - 2026-12-10 (allocated by pm-assist; not breaking)

### Changed
- `json-query` evaluates a simple path (`.name`, `['name']`, `[N]`, `.*`, `[*]`) while parsing and keeps only what it matches. The whole file is still validated and results are unchanged. Other paths (filters, slices, `..`, negative indexes, unions) parse the file whole as before.

## 0.4.0 - 2026-12-09 (allocated by pm-assist; **BREAKING**: new fields on `Tool` and `ToolResult`)

### Changed
- **BREAKING:** `mcp::protocol::Tool` gains `output_schema` and `mcp::protocol::ToolResult` gains `structured_content`; both are exhaustive public structs, so struct literals must add the field.
- Dependencies: `serde_json` 1.0.157 (RUSTSEC-2026-0649/0650), `jsonschema` 0.64.1, `serde` 1.0.230.

### Added
- `outputSchema` on `json-read`, `json-write`, `json-query` and `json-validate`, with matching `structuredContent`; `ToolResult::success_structured`.

### Fixed
- Packaging: cached deb/rpm output is removed before packaging.

## 0.3.10 - 2026-12-04 (allocated by pm-assist; dependency swap; not breaking)

### Changed
- `chrono` (unmaintained, RUSTSEC-2026-0543) replaced by `jiff` 1.1.0; the `deny.toml` ignore for it is removed. Debug-log timestamps keep their format (UTC, milliseconds), now covered by `tests/debug_log.rs`.

## 0.3.9 - 2026-11-26 (allocated by pm-assist; CI and docs only)

### Added

- CI check that `server.json` (both version fields) equals `Cargo.toml`; README standalone `mcp-name` line; CHANGELOG 0.3.7 heading fix. No code change.

## 0.3.8 - 2026-11-26 (allocated by pm-assist; index readiness catch-up)

### Added
- `server.json` for the official MCP Registry (`registryType: cargo`) and a visible `mcp-name:` line in the README (the registry checks it on crates.io; HTML comments are stripped there). Not published to the registry: that needs the maintainer's GitHub login.
- `SECURITY.md`.

### Changed
- Dependencies at their newest versions: anyhow 1.0.105, clap 4.6.10, jsonpath-rust 1.0.13 (lockfile refreshed throughout). Unused dependencies `uuid` and `tracing-subscriber` removed.
- README: states the supported MCP revisions and the unimplemented parts (pagination cursors, `outputSchema`, subscriptions); drops the "full support" and "extremely large datasets" claims.
- CI: the CodeRipper portfolio pin moves to 467fd259 (CodeRipper 0.48.1); the macOS jobs in `test-package-managers.yml` and `test-prebuilt.yml` no longer end with exit 1 at `source ~/.cargo/env` (the file does not exist on macOS runners). The `macos-14` matrix entries are dropped (GitHub answers "The configuration 'macos-14-arm64-us-default' is not supported" and cancels the job at once, which cancelled every scheduled run of Test Package Installations); `macos-15` stays.

## 0.3.7

### Changed
- CI only: the CodeRipper portfolio pin moves from 33bd929 to dc45e36 (portfolio rollout wave). Allocated by pm-assist.

## 0.3.6

### Changed
- `LICENSE-APACHE` replaced with the canonical Apache-2.0 text (11358 bytes, sha256 cfc7749b; licence text only, no scope change); `ROADMAP.md` and `HANDOFF.md` updated. Allocated by pm-assist 2026-11-23.

## 0.3.5

### Fixed
- `json-read` on a top-level JSON array now streams one element at a time and stops at `limit`; before, the whole file was parsed and every result cloned. No memory figure is claimed (not measured). The tool description, help text and README no longer claim streaming "of any size" for a single large object. Tests: `test_json_read_array_*` in `tests/integration_tests.rs` (the tail test fails on the old parser). The array is recognised before the line-delimited heuristic (compact one-line and pretty-printed arrays), content after its closing bracket is an error, only JSON whitespace is skipped, line-delimited records may be any JSON value, and a stop at `limit` is disclosed in the result.

### Changed
- `cargo update -p rustix` to 1.1.6 (RUSTSEC-2026-0486; lockfile only, dev-dependency via tempfile). `deny.toml` carries a dated ignore for chrono RUSTSEC-2026-0543 (unmaintained, no patch), re-review by 2026-12-17.

## 0.3.4

### Changed
- HANDOFF.md rewritten for the scale-to-zero stop. Docs only; not published to crates.io.

## 0.3.3

### Changed
- Committed binaries are no longer tracked: `dist/` (a Windows zip and exe), `packages/chocolatey/tools/json-mcp-server.exe` and `packages/json-mcp-server.0.1.16.nupkg` (about 8.6 MB, built by hand from 0.1.16; they stay in git history). They are git-ignored; releases carry the binaries. The Chocolatey package test now copies the binary the run built or downloaded into the package. CI only; not published to crates.io (the package `include` list never shipped them).

## 0.3.2

### Changed
- Documentation only; not published to crates.io.

## 0.3.1

### Fixed
- `test-package-managers.yml`: the Arch Linux job container reference had its digest doubled by the 0.2.3 pinning (`archlinux:latest@sha256:...@sha256:...`), so Docker rejected it; now a single digest.

### Changed
- ROADMAP.md and HANDOFF.md brought current after the 0.3.0 publish. CI and docs only; not published to crates.io.

## 0.3.0

### Breaking
- Error codes changed: a `tools/call` for an unknown tool is now a JSON-RPC protocol error (-32602), as the spec requires, instead of a tool result with `isError: true`; malformed `tools/call` params also return -32602 (was -32603). Clients that matched the old behaviour must be updated.

### Added
- MCP revision 2026-07-28 (current as of 2026-10-25): `server/discover`, per-request `_meta` protocol version (served statelessly), `resultType` on results, `ttlMs`/`cacheScope` on `tools/list` and `server/discover`, and `UnsupportedProtocolVersionError` (-32022) listing the supported versions. The server is dual-era: `initialize` and the handshake revisions 2025-11-25, 2025-06-18, 2025-03-26 and 2024-11-05 still work.

### Changed
- `tools/list` returns tools sorted by name (deterministic order).

## 0.2.3

### Changed
- Workflows: every `uses:` is pinned to a full commit SHA with its version in a comment; `archlinux:latest` is pinned by digest; `dtolnay/rust-toolchain` names its channel explicitly.
- Workflows: top-level `permissions: contents: read` everywhere; `contents: write` only on the two jobs that attach files to a release; the unused `packages: write` is dropped.
- Workflows: `cargo build`/`test`/`install` run with `--locked`.
- SPDX header added to `packaging/homebrew/json-mcp-server.rb`.
- `.github/CODEOWNERS` added. Not published to crates.io (no change to the crate).

## 0.2.2

### Changed
- ROADMAP.md brought current after the 0.2.1 publish; HANDOFF.md added. Documentation only; not published to crates.io.

## 0.2.1

### Fixed
- The built-in `json-help` text and the README documented parameter names the tools do not accept (`json_path`, `format`/`output_format` on reads, `content`, `merge_shallow`/`merge_deep`, `backup`, `create_path`, `start_index`); they now match the tool schemas (`query`, `limit`, `offset`, `data`, `mode` = replace/merge/append, `create_dirs`, `pretty`). A client following the old help text had its filter silently ignored.
- Streaming claims corrected: only line-delimited JSON is read record by record; a single large JSON document is parsed whole.

### Changed
- The published crate contains only sources, tests, examples, README, CHANGELOG, licences and lockfile (`include` list); committed binaries and packaging trees are no longer packaged.

## 0.2.0

First release since 0.1.0 on crates.io; includes everything in 0.1.17-0.1.19 below.

### Changed (breaking)
- Minimum supported Rust version is now 1.89 (was 1.75) and the crate uses edition 2024.
- MCP output changed: `inputSchema`/`isError` field names, notifications are not answered, protocol version is negotiated (see 0.1.18).

### Added
- Hosted CI: fmt, clippy `-D warnings`, test, doc on Linux/Windows/macOS, MSRV, cargo-deny, cargo-audit, SPDX header check, CodeRipper portfolio job (advisory).
- `Cargo.lock` is tracked; every dependency is at its current release; every source file carries an SPDX header.

## 0.1.19

- Documentation only.

## 0.1.18

### Fixed
- `tools/list` now serializes `inputSchema` (was `input_schema`), and tool results use `isError` (#1).
- Notifications such as `notifications/initialized` are no longer answered with an error (#2).
- Added `ping`; `initialize` negotiates the protocol version and reports the real crate version.
- `tools/call` accepts a missing `arguments` field.
- `mcp_debug.log` is written only when `MCP_DEBUG_LOG` names a file (it used to be created in the client's working directory).

## 0.1.17

### Changed
- CI: packaging-manager tests no longer run on pull requests (push to main, schedule and manual runs remain); retired `macos-12`/`macos-13` runners replaced by `macos-14`/`macos-15`; the Snap test job, which validated nothing, is removed.

## Version history note

`Cargo.toml` reached 0.1.16 and git tags `v0.1.1`-`v0.1.16` exist, but only 0.1.0 was ever
published to crates.io. Versions 0.1.1-0.1.16 were never released as crates and, being
pre-protocol-fix, advertised tools that MCP clients rejected (#1).
