// SPDX-License-Identifier: MIT OR Apache-2.0
use crate::json_tools::path_stream;
use crate::json_tools::{definition, with_data};
use jsonpath_rust::JsonPath;
use mcpant::backend::{ToolDefinition, ToolReply};
use serde_json::{Map, Value, json};
use std::fs;

pub struct JsonQuery;

impl JsonQuery {
    pub fn new() -> Self {
        Self
    }

    fn create_query_tool() -> ToolDefinition {
        definition(
            "json-query",
            "Execute JSONPath queries on JSON files. Supports complex queries with filtering, projection, and various output formats.",
            json!({
                "type": "object",
                "properties": {
                    "file_path": {
                        "type": "string",
                        "description": "Path to the JSON file to query"
                    },
                    "query": {
                        "type": "string",
                        "description": "JSONPath expression to execute (e.g., '$.users[?(@.age > 25)].name')"
                    },
                    "format": {
                        "type": "string",
                        "description": "Output format: 'json' (default), 'text', or 'table'",
                        "enum": ["json", "text", "table"],
                        "default": "json"
                    }
                },
                "required": ["file_path", "query"]
            }),
            Some(json!({
                "type": "object",
                "properties": {
                    "file_path": { "type": "string" },
                    "query": { "type": "string", "description": "The JSONPath expression that was run" },
                    "format": { "type": "string", "enum": ["json", "text", "table"], "description": "Format used for the text content; results is always the raw values" },
                    "count": { "type": "integer", "minimum": 0 },
                    "results": { "type": "array", "description": "Every value the JSONPath matched" }
                },
                "required": ["file_path", "query", "format", "count", "results"]
            })),
        )
    }

    pub(super) fn definitions(&self) -> Vec<ToolDefinition> {
        vec![Self::create_query_tool()]
    }

    pub(super) async fn handle_query(
        &self,
        args: &Map<String, Value>,
    ) -> anyhow::Result<ToolReply> {
        let file_path = args.get("file_path")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!(
                "file_path is required. Usage example:\n{{\n  \"file_path\": \"./data.json\",\n  \"query\": \"$.users[0].name\"\n}}"
            ))?;

        let query = args.get("query")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!(
                "query is required. Usage example:\n{{\n  \"file_path\": \"./data.json\",\n  \"query\": \"$.users[0].name\"\n}}\nUse JSONPath syntax: $ (root), .property, [index], [?(@.condition)]"
            ))?;

        let format = args
            .get("format")
            .and_then(|v| v.as_str())
            .unwrap_or("json");

        // Most paths are evaluated while parsing, keeping only what they need. The others, and
        // every error, go through the full parse.
        let results = match path_stream::query_file(file_path, query) {
            Some(results) => results,
            None => {
                // Read the file
                let content = fs::read_to_string(file_path)
                    .map_err(|e| anyhow::anyhow!("Failed to read file '{}': {}", file_path, e))?;

                // Parse JSON content
                let json_value: Value = serde_json::from_str(&content)
                    .map_err(|e| anyhow::anyhow!("Failed to parse JSON: {}", e))?;

                // Execute JSONPath query
                match json_value.query(query) {
                    Ok(values) => values.into_iter().cloned().collect::<Vec<Value>>(),
                    Err(e) => return Ok(ToolReply::error(format!("JSONPath query error: {}", e))),
                }
            }
        };

        // Format output based on requested format
        let results_value = Value::Array(results);
        let output = match format {
            "json" => serde_json::to_string_pretty(&results_value)?,
            "text" => self.format_as_text(&results_value),
            "table" => self.format_as_table(&results_value),
            _ => return Ok(ToolReply::error(format!("Unknown format: {}", format))),
        };

        let count = results_value.as_array().map_or(0, Vec::len);
        let mut structured = json!({
            "file_path": file_path,
            "query": query,
            "format": format,
            "count": count,
        });
        // Moved in, not passed to `json!`, which would copy every result.
        structured["results"] = results_value;
        Ok(with_data(
            format!(
                "Query results from '{}' using JSONPath '{}':\n\n{}",
                file_path, query, output
            ),
            structured,
        ))
    }

    fn format_as_text(&self, value: &Value) -> String {
        match value {
            Value::Array(arr) => arr
                .iter()
                .map(|v| match v {
                    Value::String(s) => s.clone(),
                    _ => v.to_string().trim_matches('"').to_string(),
                })
                .collect::<Vec<_>>()
                .join("\n"),
            Value::String(s) => s.clone(),
            _ => value.to_string().trim_matches('"').to_string(),
        }
    }

    fn format_as_table(&self, value: &Value) -> String {
        match value {
            Value::Array(arr) => {
                if arr.is_empty() {
                    return "No results found".to_string();
                }

                // Try to format as table if items are objects
                if let Some(Value::Object(first_obj)) = arr.first() {
                    let headers: Vec<String> = first_obj.keys().cloned().collect();
                    let mut table = vec![headers.join(" | ")];
                    table.push(
                        headers
                            .iter()
                            .map(|_| "---")
                            .collect::<Vec<_>>()
                            .join(" | "),
                    );

                    for item in arr {
                        if let Value::Object(obj) = item {
                            let row: Vec<String> = headers
                                .iter()
                                .map(|h| {
                                    obj.get(h)
                                        .map(|v| match v {
                                            Value::String(s) => s.clone(),
                                            _ => v.to_string().trim_matches('"').to_string(),
                                        })
                                        .unwrap_or_else(|| "".to_string())
                                })
                                .collect();
                            table.push(row.join(" | "));
                        }
                    }
                    table.join("\n")
                } else {
                    // Simple list format
                    arr.iter()
                        .enumerate()
                        .map(|(i, v)| {
                            format!(
                                "{}: {}",
                                i + 1,
                                match v {
                                    Value::String(s) => s.clone(),
                                    _ => v.to_string().trim_matches('"').to_string(),
                                }
                            )
                        })
                        .collect::<Vec<_>>()
                        .join("\n")
                }
            }
            _ => value.to_string().trim_matches('"').to_string(),
        }
    }
}

impl Default for JsonQuery {
    fn default() -> Self {
        Self::new()
    }
}
