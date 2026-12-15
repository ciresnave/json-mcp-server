// SPDX-License-Identifier: MIT OR Apache-2.0
use crate::json_tools::definition;
use crate::json_tools::{operations::JsonOperations, query::JsonQuery, streaming::JsonStreaming};
use mcpant::backend::{ToolBackend, ToolDefinition, ToolFailure, ToolReply};
use serde_json::{Map, Value, json};
use tokio::sync::Mutex;

pub struct JsonToolsHandler {
    operations: JsonOperations,
    query: JsonQuery,
    streaming: JsonStreaming,
    /// rmcp runs each request in its own task, so calls can overlap. They run one at a time:
    /// two overlapping writes to one file would lose data.
    one_at_a_time: Mutex<()>,
}

impl JsonToolsHandler {
    pub fn new() -> Self {
        Self {
            operations: JsonOperations::new(),
            query: JsonQuery::new(),
            streaming: JsonStreaming::new(),
            one_at_a_time: Mutex::new(()),
        }
    }

    fn create_json_help_tool() -> ToolDefinition {
        definition(
            "json-help",
            "Get comprehensive help about all available JSON tools and their usage patterns. This tool provides guidance on how to effectively use the JSON MCP server for various tasks.",
            json!({
                "type": "object",
                "properties": {
                    "topic": {
                        "type": "string",
                        "description": "Specific topic to get help about. Options: 'overview', 'reading', 'writing', 'querying', 'streaming', 'examples', 'tools'",
                        "enum": ["overview", "reading", "writing", "querying", "streaming", "examples", "tools"]
                    }
                },
                "required": []
            }),
            None,
        )
    }

    fn handle_json_help(&self, args: &Map<String, Value>) -> ToolReply {
        let topic = args
            .get("topic")
            .and_then(|v| v.as_str())
            .unwrap_or("overview");

        let help_text = match topic {
            "overview" => {
                r#"# JSON MCP Server Help

This server provides comprehensive JSON file operations for LLMs. Available tools:

## Core Tools:
- **json-read**: Read JSON files; top-level arrays and line-delimited files are streamed, a single large object is parsed whole
- **json-write**: Write or update JSON files with various merge strategies  
- **json-query**: Query JSON files using JSONPath expressions
- **json-validate**: Validate JSON structure and content
- **json-help**: Get help about tools (this tool)

## Required Parameters by Tool:
- **json-read**: `file_path` (required)
- **json-write**: `file_path`, `data` (both required)
- **json-query**: `file_path`, `query` (both required)
- **json-validate**: `file_path` (required)
- **json-help**: none (all parameters optional)

## Quick Start Examples:
```json
{"name": "json-read", "arguments": {"file_path": "./data.json"}}
{"name": "json-write", "arguments": {"file_path": "./output.json", "data": {"key": "value"}}}
{"name": "json-query", "arguments": {"file_path": "./data.json", "query": "$.users[0].name"}}
{"name": "json-validate", "arguments": {"file_path": "./data.json"}}
{"name": "json-help", "arguments": {"topic": "reading"}}
```

## Key Features:
- Streaming of large top-level arrays and line-delimited files (a single huge object is parsed whole)
- JSONPath querying for complex data extraction
- Multiple write/update modes (replace, merge, append)
- Validation and error handling with detailed diagnostics
- LLM-optimized responses and formatting
- Robust error handling for malformed JSON

Use 'json-help' with specific topics for detailed guidance:
- topic: 'reading' - Learn about reading JSON files
- topic: 'writing' - Learn about writing/updating JSON files  
- topic: 'querying' - Learn about JSONPath queries
- topic: 'streaming' - Learn about handling large files
- topic: 'examples' - See practical usage examples
- topic: 'tools' - Get detailed help for individual tools"#
            }
            "reading" => {
                r#"# Reading JSON Files

## json-read Tool
Reads JSON files. A top-level array is read element by element and reading stops at `limit` (the rest of the file is then not read or validated); line-delimited JSON is read record by record; any other single JSON document is parsed whole.

**Parameters:**
- `file_path` (required): Path to JSON file
- `query` (optional): JSONPath to extract specific data
- `offset` (optional): Number of results to skip (default: 0)
- `limit` (optional): Maximum number of results to return (default: 1000)

**Examples:**
```json
{
  "name": "json-read",
  "arguments": {
    "file_path": "./data.json"
  }
}
```

```json
{
  "name": "json-read", 
  "arguments": {
    "file_path": "./users.json",
    "query": "$.users[*].name"
  }
}
```

**Use Cases:**
- Read a JSON file (arrays and line-delimited files are streamed; a single large object is parsed whole)
- Extract specific fields or arrays
- Read configuration files
- Parse API responses stored as JSON
- Handle large datasets efficiently"#
            }
            "writing" => {
                r#"# Writing JSON Files

## json-write Tool
Creates or updates JSON files with flexible merge strategies.

**Parameters:**
- `file_path` (required): Path to JSON file
- `data` (required): JSON data to write
- `mode` (optional): Write mode - "replace", "merge", "append" (default: "replace")
- `create_dirs` (optional): Create parent directories if needed (default: true)
- `pretty` (optional): Indent the written JSON (default: true)

**Write Modes:**
- **replace**: Completely replace file content
- **merge**: Merge with existing JSON (objects only)
- **append**: Append to arrays or create new array

**Examples:**
```json
{
  "name": "json-write",
  "arguments": {
    "file_path": "./config.json",
    "data": {"setting": "value", "enabled": true}
  }
}
```

```json
{
  "name": "json-write",
  "arguments": {
    "file_path": "./users.json", 
    "data": {"name": "John", "age": 30},
    "mode": "append"
  }
}
```"#
            }
            "querying" => {
                r#"# Querying JSON with JSONPath

## json-query Tool
Execute complex JSONPath queries on JSON files.

**Parameters:**
- `file_path` (required): Path to JSON file
- `query` (required): JSONPath expression
- `format` (optional): Output format - "json", "text", "table" (default: "json")

**JSONPath Syntax:**
- `$` - Root element
- `.` - Child element  
- `[]` - Array index or filter
- `*` - Wildcard
- `..` - Recursive descent
- `[?()]` - Filter expression

**Examples:**
```json
{
  "name": "json-query",
  "arguments": {
    "file_path": "./data.json",
    "query": "$.users[?(@.age > 25)].name"
  }
}
```

```json
{
  "name": "json-query", 
  "arguments": {
    "file_path": "./products.json",
    "query": "$..products[*].price",
    "format": "table"
  }
}
```

**Common Patterns:**
- `$.array[*]` - All array elements
- `$..field` - All fields named 'field' anywhere
- `$.object.field` - Specific nested field
- `$[*]` - All root level elements"#
            }
            "streaming" => {
                r#"# Streaming Large JSON Files

## json-read Tool (Automatic Streaming)
The json-read tool reads line-delimited JSON (one object per line) record by record, so large `.jsonl` files are not loaded whole. A top-level array is read element by element and reading stops at `limit`; any other single large JSON document is parsed in full.

**Streaming Features:**
- Top-level arrays: read element by element, stopping at `limit`
- Line-delimited JSON (one JSON value per line): read record by record
- A single large object, or a JSONPath over a whole document, is parsed whole
- Memory use has not been measured

**Parameters for Large Files:**
- `file_path` (required): Path to large JSON file
- `query` (optional): JSONPath to filter each record
- `limit` (optional): Maximum number of results (default: 1000)
- `offset` (optional): Skip number of results (default: 0)

**Examples:**
```json
{
  "name": "json-read",
  "arguments": {
    "file_path": "./large-dataset.json",
    "query": "$.records[*].id",
    "limit": 100
  }
}
```

**Best Practices:**
- Use specific JSONPath queries to filter early
- Set reasonable limits for large datasets
- Use offset for pagination
- Stream arrays rather than large objects when possible"#
            }
            "examples" => {
                r#"# Practical JSON Tool Examples

## Example 1: Configuration Management
```json
// Read config
{"name": "json-read", "arguments": {"file_path": "./config.json"}}

// Update specific setting
{"name": "json-write", "arguments": {
  "file_path": "./config.json",
  "data": {"database": {"host": "localhost", "port": 5432}},
  "mode": "merge"
}}
```

## Example 2: Data Analysis
```json
// Query user data
{"name": "json-query", "arguments": {
  "file_path": "./users.json", 
  "query": "$.users[?(@.active == true)]",
  "format": "table"
}}

// Count by category
{"name": "json-query", "arguments": {
  "file_path": "./products.json",
  "query": "$..category"
}}
```

## Example 3: Large File Processing
```json
// Read a large log file (line-delimited records are streamed)
{"name": "json-read", "arguments": {
  "file_path": "./logs.json",
  "query": "$.logs[?(@.level == 'ERROR')]",
  "limit": 50
}}
```

## Example 4: API Response Handling
```json
// Extract specific fields
{"name": "json-read", "arguments": {
  "file_path": "./api-response.json",
  "query": "$.data.items[*].name"
}}
```

## Example 5: Batch Updates
```json
// Add new items to array
{"name": "json-write", "arguments": {
  "file_path": "./items.json",
  "data": [{"id": 123, "name": "New Item"}],
  "mode": "append"
}}
```"#
            }
            "tools" => {
                r#"# Individual Tool Help

## json-read
**Purpose**: Read JSON files (top-level arrays and line-delimited files are streamed)
**Required**: `file_path`
**Optional**: `query`, `limit`, `offset`
**Example**: `{"file_path": "./data.json", "query": "$.users"}`

## json-write  
**Purpose**: Write or update JSON files with various merge strategies
**Required**: `file_path`, `data`
**Optional**: `mode`, `create_dirs`, `pretty`
**Example**: `{"file_path": "./output.json", "data": {"key": "value"}, "mode": "replace"}`

## json-query
**Purpose**: Execute JSONPath queries on JSON files
**Required**: `file_path`, `query`
**Optional**: `format`
**Example**: `{"file_path": "./data.json", "query": "$.users[?(@.age > 25)].name"}`

## json-validate
**Purpose**: Validate JSON file syntax and structure
**Required**: `file_path`
**Optional**: `schema`
**Example**: `{"file_path": "./data.json"}`

## json-help
**Purpose**: Get help about tools and usage patterns
**Required**: none
**Optional**: `topic`
**Example**: `{"topic": "reading"}` or `{}`

## Common Error Fixes:
- **"file_path is required"** → Add: `"file_path": "./your-file.json"`
- **"data is required"** → Add: `"data": {"your": "json data"}`
- **"query is required"** → Add: `"query": "$.your.jsonpath"`"#
            }
            _ => {
                "Unknown help topic. Available topics: overview, reading, writing, querying, streaming, examples, tools"
            }
        };

        ToolReply::text(help_text)
    }
}

impl Default for JsonToolsHandler {
    fn default() -> Self {
        Self::new()
    }
}

impl ToolBackend for JsonToolsHandler {
    /// The tools, sorted by name.
    fn definitions(&self) -> Vec<ToolDefinition> {
        let mut tools = self.operations.definitions();
        tools.extend(self.query.definitions());
        tools.extend(self.streaming.definitions());
        tools.push(Self::create_json_help_tool());
        tools.sort_by(|a, b| a.name.cmp(&b.name));
        tools
    }

    /// Runs one tool. A tool that fails answers with an `isError` reply in plain text.
    async fn call(&self, name: &str, arguments: Value) -> Result<ToolReply, ToolFailure> {
        let Value::Object(args) = arguments else {
            return Err(ToolFailure::bad_request("arguments must be an object"));
        };
        let _running = self.one_at_a_time.lock().await;
        let reply = match name {
            "json-help" => Ok(self.handle_json_help(&args)),
            "json-write" => self.operations.handle_write(&args).await,
            "json-validate" => self.operations.handle_validate(&args).await,
            "json-query" => self.query.handle_query(&args).await,
            "json-read" => self.streaming.handle_stream_read(&args).await,
            other => return Err(ToolFailure::unknown_tool(other)),
        };
        Ok(reply.unwrap_or_else(|e| ToolReply::error(format!("Tool call failed: {e}"))))
    }
}
