// SPDX-License-Identifier: MIT OR Apache-2.0
use json_mcp_server::json_tools::JsonToolsHandler;
use mcpant::backend::{BackendServer, ToolBackend};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// Helper to create temporary test files
struct TestEnvironment {
    _temp_dir: TempDir,
    temp_path: PathBuf,
}

impl TestEnvironment {
    fn new() -> Self {
        let temp_dir = tempfile::tempdir().unwrap();
        let temp_path = temp_dir.path().to_path_buf();
        Self {
            _temp_dir: temp_dir,
            temp_path,
        }
    }

    fn create_json_file(&self, name: &str, content: &str) -> PathBuf {
        let file_path = self.temp_path.join(name);
        fs::write(&file_path, content).unwrap();
        file_path
    }
}

fn create_args(pairs: &[(&str, Value)]) -> HashMap<String, Value> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.clone()))
        .collect()
}

async fn call_tool(
    handler: &JsonToolsHandler,
    name: &str,
    args: HashMap<String, Value>,
) -> Result<String, String> {
    let args = Value::Object(args.into_iter().collect());
    match handler.call(name, args).await {
        Ok(reply) if reply.is_error => Err(reply.text),
        Ok(reply) => Ok(reply.text),
        Err(e) => Err(e.message),
    }
}

#[tokio::test]
async fn test_complete_json_workflow() {
    let env = TestEnvironment::new();
    let handler = JsonToolsHandler::new();

    // Test data
    let initial_data = json!({
        "users": [
            {"id": 1, "name": "Alice", "age": 30, "active": true},
            {"id": 2, "name": "Bob", "age": 25, "active": false},
            {"id": 3, "name": "Charlie", "age": 35, "active": true}
        ],
        "metadata": {
            "total": 3,
            "created": "2025-01-01"
        }
    });

    // 1. Write initial data
    let file_path = env.temp_path.join("users.json");
    let write_args = create_args(&[
        ("file_path", json!(file_path.to_string_lossy())),
        ("data", initial_data.clone()),
    ]);

    let result = call_tool(&handler, "json-write", write_args).await;
    assert!(result.is_ok(), "Failed to write initial data: {:?}", result);

    // 2. Validate the file
    let validate_args = create_args(&[("file_path", json!(file_path.to_string_lossy()))]);

    let result = call_tool(&handler, "json-validate", validate_args).await;
    assert!(result.is_ok(), "Validation failed: {:?}", result);
    assert!(result.unwrap().contains("is valid"));

    // 3. Read the entire file
    let read_args = create_args(&[("file_path", json!(file_path.to_string_lossy()))]);

    let result = call_tool(&handler, "json-read", read_args).await;
    assert!(result.is_ok(), "Failed to read file: {:?}", result);
    let content = result.unwrap();
    assert!(content.contains("Alice"));
    assert!(content.contains("Bob"));
    assert!(content.contains("Charlie"));

    // 4. Query active users only
    let query_args = create_args(&[
        ("file_path", json!(file_path.to_string_lossy())),
        ("query", json!("$.users[?(@.active == true)].name")),
    ]);

    let result = call_tool(&handler, "json-query", query_args).await;
    assert!(result.is_ok(), "Query failed: {:?}", result);
    let query_result = result.unwrap();
    assert!(query_result.contains("Alice"));
    assert!(query_result.contains("Charlie"));
    assert!(!query_result.contains("Bob")); // Bob is inactive

    // 5. Add new user via merge
    let new_user_data = json!({
        "users": [
            {"id": 4, "name": "Diana", "age": 28, "active": true}
        ]
    });

    let merge_args = create_args(&[
        ("file_path", json!(file_path.to_string_lossy())),
        ("data", new_user_data),
        ("mode", json!("merge")),
    ]);

    let result = call_tool(&handler, "json-write", merge_args).await;
    assert!(result.is_ok(), "Merge failed: {:?}", result);

    // 6. Verify the merge worked
    let final_read_args = create_args(&[
        ("file_path", json!(file_path.to_string_lossy())),
        ("query", json!("$.users[*].name")),
    ]);

    let result = call_tool(&handler, "json-read", final_read_args).await;
    assert!(result.is_ok(), "Final read failed: {:?}", result);
    let final_content = result.unwrap();
    assert!(final_content.contains("Diana"));
}

#[tokio::test]
async fn test_all_write_modes() {
    let env = TestEnvironment::new();
    let handler = JsonToolsHandler::new();

    // Test replace mode (default)
    let file_path = env.temp_path.join("write_test.json");
    let initial_data = json!({"name": "test", "value": 1});

    let replace_args = create_args(&[
        ("file_path", json!(file_path.to_string_lossy())),
        ("data", initial_data),
        ("mode", json!("replace")),
    ]);

    let result = call_tool(&handler, "json-write", replace_args).await;
    assert!(result.is_ok());

    // Test merge mode
    let merge_data = json!({"extra": "field", "value": 2});
    let merge_args = create_args(&[
        ("file_path", json!(file_path.to_string_lossy())),
        ("data", merge_data),
        ("mode", json!("merge")),
    ]);

    let result = call_tool(&handler, "json-write", merge_args).await;
    assert!(result.is_ok());

    // Verify merge result
    let read_args = create_args(&[("file_path", json!(file_path.to_string_lossy()))]);

    let result = call_tool(&handler, "json-read", read_args).await;
    assert!(result.is_ok());
    let content = result.unwrap();
    assert!(content.contains("test")); // Original name
    assert!(content.contains("extra")); // Merged field
    assert!(content.contains("\"value\": 2")); // Updated value

    // Test append mode with array
    let array_file = env.temp_path.join("array_test.json");
    let initial_array = json!([1, 2, 3]);

    let array_args = create_args(&[
        ("file_path", json!(array_file.to_string_lossy())),
        ("data", initial_array),
    ]);

    let result = call_tool(&handler, "json-write", array_args).await;
    assert!(result.is_ok());

    // Append to array
    let append_data = json!([4, 5]);
    let append_args = create_args(&[
        ("file_path", json!(array_file.to_string_lossy())),
        ("data", append_data),
        ("mode", json!("append")),
    ]);

    let result = call_tool(&handler, "json-write", append_args).await;
    assert!(result.is_ok());

    // Verify append
    let read_array_args = create_args(&[("file_path", json!(array_file.to_string_lossy()))]);

    let result = call_tool(&handler, "json-read", read_array_args).await;
    assert!(result.is_ok());
    let array_content = result.unwrap();
    assert!(array_content.contains("1"));
    assert!(array_content.contains("5")); // Should contain both original and appended
}

#[tokio::test]
async fn test_complex_jsonpath_queries() {
    let env = TestEnvironment::new();
    let handler = JsonToolsHandler::new();

    // Create complex test data
    let complex_data = json!({
        "store": {
            "book": [
                {
                    "category": "reference",
                    "author": "Nigel Rees",
                    "title": "Sayings of the Century",
                    "price": 8.95
                },
                {
                    "category": "fiction",
                    "author": "Evelyn Waugh",
                    "title": "Sword of Honour",
                    "price": 12.99
                },
                {
                    "category": "fiction",
                    "author": "Herman Melville",
                    "title": "Moby Dick",
                    "price": 8.99
                }
            ],
            "bicycle": {
                "color": "red",
                "price": 19.95
            }
        }
    });

    let file_path = env.temp_path.join("bookstore.json");
    let write_args = create_args(&[
        ("file_path", json!(file_path.to_string_lossy())),
        ("data", complex_data),
    ]);

    let result = call_tool(&handler, "json-write", write_args).await;
    assert!(result.is_ok());

    // Test various JSONPath queries
    let test_cases = vec![
        // All book titles
        (
            "$.store.book[*].title",
            vec!["Sayings of the Century", "Sword of Honour", "Moby Dick"],
        ),
        // Books under $10
        (
            "$.store.book[?(@.price < 10)].title",
            vec!["Sayings of the Century", "Moby Dick"],
        ),
        // Fiction books
        (
            "$.store.book[?(@.category == 'fiction')].author",
            vec!["Evelyn Waugh", "Herman Melville"],
        ),
        // All prices in the store
        ("$.store..price", vec!["8.95", "12.99", "8.99", "19.95"]),
    ];

    for (query, expected_content) in test_cases {
        let query_args = create_args(&[
            ("file_path", json!(file_path.to_string_lossy())),
            ("query", json!(query)),
        ]);

        let result = call_tool(&handler, "json-query", query_args).await;
        assert!(result.is_ok(), "Query '{}' failed: {:?}", query, result);

        let query_result = result.unwrap();
        for expected in expected_content {
            assert!(
                query_result.contains(expected),
                "Query '{}' result should contain '{}', but got: {}",
                query,
                expected,
                query_result
            );
        }
    }
}

#[tokio::test]
async fn test_error_handling() {
    let env = TestEnvironment::new();
    let handler = JsonToolsHandler::new();

    // Test missing file
    let missing_file = env.temp_path.join("nonexistent.json");
    let read_args = create_args(&[("file_path", json!(missing_file.to_string_lossy()))]);

    let result = call_tool(&handler, "json-read", read_args).await;
    assert!(result.is_err(), "Should fail for missing file");

    // Test invalid JSON
    let invalid_file = env.create_json_file("invalid.json", "{invalid json");
    let validate_args = create_args(&[("file_path", json!(invalid_file.to_string_lossy()))]);

    let result = call_tool(&handler, "json-validate", validate_args).await;
    assert!(result.is_err(), "Should fail for invalid JSON");

    // Test missing required parameters
    let empty_args = HashMap::new();
    let result = call_tool(&handler, "json-read", empty_args).await;
    assert!(result.is_err(), "Should fail without file_path");
    assert!(result.unwrap_err().contains("file_path is required"));

    // Test invalid JSONPath
    let valid_file = env.create_json_file("valid.json", r#"{"test": "data"}"#);
    let invalid_query_args = create_args(&[
        ("file_path", json!(valid_file.to_string_lossy())),
        ("query", json!("$[invalid")), // Invalid JSONPath syntax
    ]);

    let result = call_tool(&handler, "json-query", invalid_query_args).await;
    assert!(result.is_err(), "Should fail for invalid JSONPath");
}

#[tokio::test]
async fn test_large_file_simulation() {
    let env = TestEnvironment::new();
    let handler = JsonToolsHandler::new();

    // Create a larger JSON structure
    let mut large_data = json!({
        "records": [],
        "metadata": {
            "total": 1000,
            "generated": "2025-01-01"
        }
    });

    // Add 1000 records
    for i in 0..1000 {
        large_data["records"].as_array_mut().unwrap().push(json!({
            "id": i,
            "name": format!("User {}", i),
            "score": i * 10,
            "active": i % 2 == 0
        }));
    }

    let file_path = env.temp_path.join("large_data.json");
    let write_args = create_args(&[
        ("file_path", json!(file_path.to_string_lossy())),
        ("data", large_data),
    ]);

    let result = call_tool(&handler, "json-write", write_args).await;
    assert!(result.is_ok(), "Failed to write large file");

    // Test reading with limit
    let limited_read_args = create_args(&[
        ("file_path", json!(file_path.to_string_lossy())),
        ("query", json!("$.records[*].id")),
        ("limit", json!(10)),
    ]);

    let result = call_tool(&handler, "json-read", limited_read_args).await;
    assert!(result.is_ok(), "Failed to read with limit");

    // Test reading with offset
    let offset_read_args = create_args(&[
        ("file_path", json!(file_path.to_string_lossy())),
        ("query", json!("$.records[*].id")),
        ("limit", json!(5)),
        ("offset", json!(10)),
    ]);

    let result = call_tool(&handler, "json-read", offset_read_args).await;
    assert!(result.is_ok(), "Failed to read with offset");

    // Test high-score query
    let high_score_args = create_args(&[
        ("file_path", json!(file_path.to_string_lossy())),
        ("query", json!("$.records[?(@.score > 5000)].name")),
    ]);

    let result = call_tool(&handler, "json-query", high_score_args).await;
    assert!(result.is_ok(), "Failed high score query");
    let high_score_result = result.unwrap();
    assert!(high_score_result.contains("User 50")); // Score would be 500, so this shouldn't match
}

#[tokio::test]
async fn test_help_system_comprehensive() {
    let handler = JsonToolsHandler::new();

    let help_topics = vec![
        ("", "JSON MCP Server Help"), // Default topic content
        ("overview", "JSON MCP Server Help"),
        ("reading", "Reading JSON Files"),
        ("writing", "Writing JSON Files"),
        ("querying", "Querying JSON with JSONPath"),
        ("streaming", "Streaming Large JSON Files"),
        ("examples", "Practical JSON Tool Examples"),
        ("tools", "Individual Tool Help"),
    ];

    for (topic, expected_content) in help_topics {
        let args = if topic.is_empty() {
            HashMap::new()
        } else {
            create_args(&[("topic", json!(topic))])
        };

        let result = call_tool(&handler, "json-help", args).await;
        assert!(
            result.is_ok(),
            "Help topic '{}' failed: {:?}",
            topic,
            result
        );

        let help_content = result.unwrap();
        assert!(
            help_content.contains(expected_content),
            "Help topic '{}' should contain '{}', but got: {}",
            topic,
            expected_content,
            help_content
        );
    }
}

const INITIALIZE: &str = r#"{"jsonrpc":"2.0","id":"init","method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}"#;
const INITIALIZED: &str = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
const MODERN_META: &str = r#""_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientInfo":{"name":"t","version":"1"},"io.modelcontextprotocol/clientCapabilities":{}}"#;

/// Sends the lines to a new server, closes its input, and returns every message it wrote.
async fn exchange(lines: &[&str]) -> Vec<Value> {
    let (client, server) = tokio::io::duplex(1 << 20);
    let (server_read, server_write) = tokio::io::split(server);
    let serving = tokio::spawn(
        BackendServer::new(JsonToolsHandler::new())
            .with_server_info("json-mcp-server", env!("CARGO_PKG_VERSION"))
            .serve_io(server_read, server_write),
    );
    let (mut client_read, mut client_write) = tokio::io::split(client);
    let input: String = lines.iter().map(|line| format!("{line}\n")).collect();
    let sending = tokio::spawn(async move {
        client_write.write_all(input.as_bytes()).await.unwrap();
        client_write.shutdown().await.unwrap();
    });
    let mut output = String::new();
    client_read.read_to_string(&mut output).await.unwrap();
    sending.await.unwrap();
    serving.await.unwrap().unwrap();
    output
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

/// The answer to `body`, after the handshake unless the request is a stateless one.
async fn request_json(body: &str) -> Value {
    let id = serde_json::from_str::<Value>(body).unwrap()["id"].clone();
    let lines = if body.contains("\"_meta\"") {
        vec![body]
    } else {
        vec![INITIALIZE, INITIALIZED, body]
    };
    exchange(&lines)
        .await
        .into_iter()
        .find(|message| message["id"] == id)
        .expect("no answer")
}

#[tokio::test]
async fn test_mcp_protocol_integration() {
    let list = request_json(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}"#).await;
    let names: Vec<&str> = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "json-help",
            "json-query",
            "json-read",
            "json-validate",
            "json-write"
        ],
        "tools must come back in a deterministic order"
    );

    let env = TestEnvironment::new();
    let test_file = env.create_json_file("mcp_test.json", r#"{"test": "mcp integration"}"#);
    let call = json!({"jsonrpc":"2.0","id":2,"method":"tools/call",
        "params":{"name":"json-validate","arguments":{"file_path": test_file.to_str().unwrap()}}})
    .to_string();
    let response = request_json(&call).await;
    assert!(
        response["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("is valid")
    );
}

#[tokio::test]
async fn test_tools_list_uses_camel_case_input_schema() {
    // Issue #1: clients reject tools without `inputSchema`.
    let v = request_json(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#).await;
    let tools = v["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 5);
    for tool in tools {
        assert!(
            tool["inputSchema"].is_object(),
            "missing inputSchema: {tool}"
        );
        assert!(tool.get("input_schema").is_none());
    }
}

#[tokio::test]
async fn test_notifications_get_no_response() {
    // Issue #2: answering notifications/initialized with an id:null error breaks strict clients.
    let messages = exchange(&[INITIALIZE, INITIALIZED]).await;
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert_eq!(messages[0]["id"], "init");
}

#[tokio::test]
async fn test_initialize_negotiates_version_and_ping_works() {
    let init = |version: &str| {
        format!(
            r#"{{"jsonrpc":"2.0","id":1,"method":"initialize","params":{{"protocolVersion":"{version}","capabilities":{{}},"clientInfo":{{"name":"t","version":"1"}}}}}}"#
        )
    };
    let v = exchange(&[&init("2025-03-26")]).await;
    assert_eq!(v[0]["result"]["protocolVersion"], "2025-03-26");
    assert_eq!(
        v[0]["result"]["serverInfo"]["version"],
        env!("CARGO_PKG_VERSION")
    );
    let v = exchange(&[&init("1999-01-01")]).await;
    assert_eq!(v[0]["result"]["protocolVersion"], "2025-11-25");

    let pong = request_json(r#"{"jsonrpc":"2.0","id":9,"method":"ping"}"#).await;
    assert_eq!(pong["result"], json!({}));
}

#[tokio::test]
async fn test_tools_call_without_arguments_field() {
    let v = request_json(
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"json-help"}}"#,
    )
    .await;
    assert!(
        v["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("JSON MCP Server Help")
    );
}

#[tokio::test]
async fn test_server_discover() {
    let body = format!(
        r#"{{"jsonrpc":"2.0","id":"d","method":"server/discover","params":{{{MODERN_META}}}}}"#
    );
    let v = request_json(&body).await;
    let r = &v["result"];
    assert_eq!(r["resultType"], "complete");
    let supported = r["supportedVersions"].as_array().unwrap();
    assert!(supported.contains(&json!("2026-07-28")), "{supported:?}");
    assert!(r["capabilities"]["tools"].is_object());
    assert_eq!(
        r["_meta"]["io.modelcontextprotocol/serverInfo"]["name"],
        "json-mcp-server"
    );
    assert!(r["ttlMs"].as_u64().is_some());
    assert!(r["cacheScope"].is_string());
}

#[tokio::test]
async fn test_modern_tools_list_and_call() {
    let list =
        format!(r#"{{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{{{MODERN_META}}}}}"#);
    let v = request_json(&list).await;
    assert_eq!(v["result"]["resultType"], "complete");
    assert!(v["result"]["ttlMs"].as_u64().is_some());

    let call = format!(
        r#"{{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{{"name":"json-help",{MODERN_META}}}}}"#
    );
    let v = request_json(&call).await;
    assert_eq!(v["result"]["resultType"], "complete");
    assert!(
        v["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("JSON MCP Server Help")
    );
}

#[tokio::test]
async fn test_legacy_results_have_no_modern_fields() {
    let v = request_json(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#).await;
    assert!(v["result"].get("resultType").is_none(), "{v}");
    assert!(v["result"].get("ttlMs").is_none(), "{v}");
}

#[tokio::test]
async fn test_unsupported_protocol_version_error() {
    let body =
        format!(r#"{{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{{{MODERN_META}}}}}"#)
            .replace("2026-07-28", "1900-01-01");
    let v = request_json(&body).await;
    assert_eq!(v["error"]["code"], -32022, "{v}");
    assert_eq!(v["error"]["data"]["requested"], "1900-01-01");
    let supported = v["error"]["data"]["supported"].as_array().unwrap();
    assert!(supported.contains(&json!("2026-07-28")), "{supported:?}");
}

#[tokio::test]
async fn test_unknown_tool_is_an_error_result() {
    let v = request_json(
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"nope","arguments":{}}}"#,
    )
    .await;
    assert_eq!(v["result"]["isError"], true, "{v}");
    assert!(
        v["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("unknown_tool")
    );
}

#[tokio::test]
async fn test_failing_tool_answers_in_plain_text() {
    let v = request_json(
        r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"json-read","arguments":{}}}"#,
    )
    .await;
    assert_eq!(v["result"]["isError"], true, "{v}");
    assert!(
        v["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .starts_with("Tool call failed: file_path is required")
    );
}

/// Overlapping calls on one file must not lose writes: the server runs rmcp's calls
/// concurrently when a library user has a multi-threaded runtime.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_overlapping_appends_are_all_kept() {
    let env = TestEnvironment::new();
    let path = env.temp_path.join("appended.json");
    let handler = std::sync::Arc::new(JsonToolsHandler::new());
    let calls: Vec<_> = (0..100)
        .map(|i| {
            let handler = handler.clone();
            let args = json!({"file_path": path.to_str().unwrap(), "data": i, "mode": "append"});
            tokio::spawn(async move { handler.call("json-write", args).await.unwrap() })
        })
        .collect();
    for call in calls {
        let reply = call.await.unwrap();
        assert!(!reply.is_error, "{}", reply.text);
    }
    let mut written: Vec<u64> = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    written.sort_unstable();
    assert_eq!(written, (0..100).collect::<Vec<u64>>());
}

/// Requests written without waiting for answers are run in the order they arrived.
#[test]
fn test_binary_runs_pipelined_writes_in_order() {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let env = TestEnvironment::new();
    let path = env.temp_path.join("ordered.json");
    let mut input = format!("{INITIALIZE}\n{INITIALIZED}\n");
    for i in 0..200 {
        let call = json!({"jsonrpc":"2.0","id":i,"method":"tools/call","params":{"name":"json-write",
            "arguments":{"file_path": path.to_str().unwrap(), "data": i, "mode": "append"}}});
        input.push_str(&format!("{call}\n"));
    }
    let mut child = Command::new(env!("CARGO_BIN_EXE_json-mcp-server"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let sending = std::thread::spawn(move || stdin.write_all(input.as_bytes()).unwrap());
    let output = child.wait_with_output().unwrap();
    sending.join().unwrap();
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap().lines().count(),
        201
    );
    let written: Vec<u64> = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(written, (0..200).collect::<Vec<u64>>());
}

/// json-read on a top-level array must stop at `limit` without reading the rest of the file.
/// Red on the whole-file parser (the garbage tail fails the parse); green when streaming.
#[tokio::test]
async fn test_json_read_array_stops_at_limit_without_reading_tail() {
    let env = TestEnvironment::new();
    let handler = JsonToolsHandler::new();
    let mut body = String::from("[");
    for i in 0..100 {
        body.push_str(&format!("{{\"id\":{i}}},"));
    }
    body.push_str("THIS TAIL IS NOT JSON");
    let path = env.create_json_file("tail.json", &body);

    let args = create_args(&[
        ("file_path", json!(path.to_string_lossy())),
        ("limit", json!(5)),
        ("offset", json!(2)),
    ]);
    let out = call_tool(&handler, "json-read", args).await.unwrap();
    assert!(
        out.contains("\"id\": 2") && out.contains("\"id\": 6"),
        "{out}"
    );
    assert!(!out.contains("\"id\": 7"), "{out}");
}

/// A malformed array that is read to its end (limit not reached) is still an error.
#[tokio::test]
async fn test_json_read_array_malformed_before_limit_errors() {
    let env = TestEnvironment::new();
    let handler = JsonToolsHandler::new();
    let path = env.create_json_file("bad.json", "[{\"id\":1},{\"id\":2},oops]");
    let args = create_args(&[
        ("file_path", json!(path.to_string_lossy())),
        ("limit", json!(10)),
    ]);
    let res = call_tool(&handler, "json-read", args).await;
    assert!(res.is_err() || res.unwrap().to_lowercase().contains("error"));
}

/// Query filtering, offset and limit over a streamed array (the query runs per element; offset counts source elements).
#[tokio::test]
async fn test_json_read_array_query_offset_limit() {
    let env = TestEnvironment::new();
    let handler = JsonToolsHandler::new();
    let items: Vec<Value> = (0..50)
        .map(|i| {
            if i % 2 == 0 {
                json!({"id": i, "tag": "e"})
            } else {
                json!({"id": i})
            }
        })
        .collect();
    let path = env.create_json_file("items.json", &serde_json::to_string(&items).unwrap());
    let args = create_args(&[
        ("file_path", json!(path.to_string_lossy())),
        ("query", json!("$.tag")),
        ("offset", json!(10)),
        ("limit", json!(3)),
    ]);
    let out = call_tool(&handler, "json-read", args).await.unwrap();
    assert!(
        out.contains("\"id\": 10") && out.contains("\"id\": 12") && out.contains("\"id\": 14"),
        "{out}"
    );
    assert!(!out.contains("\"id\": 16"), "{out}");
}

async fn read_with(
    handler: &JsonToolsHandler,
    path: &std::path::Path,
    extra: &[(&str, Value)],
) -> Result<String, String> {
    let mut pairs = vec![("file_path", json!(path.to_string_lossy()))];
    pairs.extend(extra.iter().cloned());
    call_tool(handler, "json-read", create_args(&pairs)).await
}

/// Pretty-printed array whose element lines look like standalone objects: still an array.
#[tokio::test]
async fn test_json_read_pretty_array_offset_is_by_element() {
    let env = TestEnvironment::new();
    let handler = JsonToolsHandler::new();
    let path = env.create_json_file(
        "pretty.json",
        "[\n{\"id\": 0},\n{\"id\": 1},\n{\"id\": 2},\n{\"id\": 3}\n]\n",
    );
    let out = read_with(
        &handler,
        &path,
        &[("offset", json!(1)), ("limit", json!(2))],
    )
    .await
    .unwrap();
    assert!(
        out.contains("\"id\": 1") && out.contains("\"id\": 2"),
        "{out}"
    );
    assert!(
        !out.contains("\"id\": 0") && !out.contains("\"id\": 3"),
        "{out}"
    );
}

/// Compact one-line array works and a limit stop is disclosed.
#[tokio::test]
async fn test_json_read_compact_array_and_truncation_notice() {
    let env = TestEnvironment::new();
    let handler = JsonToolsHandler::new();
    let path = env.create_json_file("compact.json", "[{\"id\":0},{\"id\":1},{\"id\":2}]");
    let cut = read_with(&handler, &path, &[("limit", json!(2))])
        .await
        .unwrap();
    assert!(cut.contains("stopped at the limit"), "{cut}");
    let full = read_with(&handler, &path, &[("limit", json!(10))])
        .await
        .unwrap();
    assert!(
        !full.contains("stopped at the limit") && full.contains("\"id\": 2"),
        "{full}"
    );
}

/// Content after the closing bracket is an error when the array was read to its end.
#[tokio::test]
async fn test_json_read_array_trailing_garbage_errors() {
    let env = TestEnvironment::new();
    let handler = JsonToolsHandler::new();
    let path = env.create_json_file("trail.json", "[{\"id\":1}] garbage");
    let res = read_with(&handler, &path, &[("limit", json!(10))]).await;
    assert!(res.is_err() || res.unwrap().to_lowercase().contains("error"));
}

/// Vertical tab / form feed are not JSON whitespace.
#[tokio::test]
async fn test_json_read_array_rejects_non_json_whitespace() {
    let env = TestEnvironment::new();
    let handler = JsonToolsHandler::new();
    let path = env.create_json_file("vt.json", "\u{b}[{\"id\":1}]");
    let res = read_with(&handler, &path, &[("limit", json!(10))]).await;
    assert!(res.is_err() || res.unwrap().to_lowercase().contains("error"));
}

/// Line-delimited records of any JSON type (here numbers and arrays) are streamed.
#[tokio::test]
async fn test_json_read_line_delimited_scalars_and_arrays() {
    let env = TestEnvironment::new();
    let handler = JsonToolsHandler::new();
    let path = env.create_json_file("lines.jsonl", "1\n[2,3]\n\"four\"\n");
    let out = read_with(&handler, &path, &[("limit", json!(10))])
        .await
        .unwrap();
    assert!(
        out.contains("Streamed 3 results") && out.contains("\"four\""),
        "{out}"
    );
}

/// Row 7 (`outputSchema`): every tool that advertises an `outputSchema` returns `structuredContent`
/// that validates against it, checked through the JSON-RPC path with real tool output.
#[tokio::test]
async fn test_structured_content_conforms_to_output_schema() {
    let env = TestEnvironment::new();
    let obj = env.create_json_file("obj.json", r#"{"a":1,"b":[1,2,3]}"#);
    let arr = env.create_json_file("arr.json", r#"[{"id":1},{"id":2},{"id":3}]"#);
    let out = env.temp_path.join("out.json");

    let list = request_json(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#).await;
    let schemas: HashMap<String, Value> = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| !t["outputSchema"].is_null())
        .map(|t| {
            (
                t["name"].as_str().unwrap().to_string(),
                t["outputSchema"].clone(),
            )
        })
        .collect();
    let mut names: Vec<_> = schemas.keys().cloned().collect();
    names.sort();
    assert_eq!(
        names,
        ["json-query", "json-read", "json-validate", "json-write"]
    );

    let p = |f: &PathBuf| f.to_str().unwrap().to_string();
    let calls: Vec<(&str, Value)> = vec![
        (
            "json-write",
            json!({"file_path": p(&out), "data": {"k": "v"}, "mode": "merge"}),
        ),
        (
            "json-write",
            json!({"file_path": p(&out), "data": {"k": "v"}}),
        ),
        ("json-validate", json!({"file_path": p(&obj)})),
        ("json-validate", json!({"file_path": p(&arr)})),
        (
            "json-query",
            json!({"file_path": p(&arr), "query": "$[*].id"}),
        ),
        (
            "json-query",
            json!({"file_path": p(&arr), "query": "$[*].id", "format": "table"}),
        ),
        (
            "json-query",
            json!({"file_path": p(&arr), "query": "$.nope"}),
        ),
        ("json-read", json!({"file_path": p(&arr)})),
        ("json-read", json!({"file_path": p(&arr), "limit": 1})),
        ("json-read", json!({"file_path": p(&obj)})),
        (
            "json-read",
            json!({"file_path": p(&obj), "query": "$.b[*]"}),
        ),
    ];
    for (name, args) in calls {
        let body = json!({"jsonrpc":"2.0","id":2,"method":"tools/call",
            "params":{"name":name,"arguments":args}})
        .to_string();
        let resp = request_json(&body).await;
        let result = &resp["result"];
        assert_eq!(result["isError"], false, "{name} {args}: {resp}");
        let structured = &result["structuredContent"];
        assert!(
            structured.is_object(),
            "{name} {args}: no structuredContent: {resp}"
        );
        let validator = jsonschema::validator_for(&schemas[name]).unwrap();
        let errors: Vec<String> = validator
            .iter_errors(structured)
            .map(|e| e.to_string())
            .collect();
        assert!(errors.is_empty(), "{name} {args}: {errors:?}\n{structured}");
    }

    // Spot-check values, not just shape.
    let body = json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"json-read",
        "arguments":{"file_path": p(&arr), "limit": 1}}})
    .to_string();
    let s = request_json(&body).await["result"]["structuredContent"].clone();
    assert_eq!(s["count"], 1);
    assert_eq!(s["stopped_at_limit"], true);
    assert_eq!(s["results"], json!([{"id": 1}]));
}

/// The schema must be able to fail: a result missing a required field is rejected.
#[tokio::test]
async fn test_output_schema_rejects_nonconforming_value() {
    let list = request_json(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#).await;
    let schema = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "json-validate")
        .unwrap()["outputSchema"]
        .clone();
    let validator = jsonschema::validator_for(&schema).unwrap();
    assert!(!validator.is_valid(&json!({"file_path": "x"})));
    assert!(
        !validator.is_valid(&json!({"file_path":"x","valid":true,"type":"blob","size_bytes":1}))
    );
    assert!(validator.is_valid(
        &json!({"file_path":"x","valid":true,"type":"array","size_bytes":1,"elements":0})
    ));
}
