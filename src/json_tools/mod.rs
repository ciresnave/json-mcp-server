// SPDX-License-Identifier: MIT OR Apache-2.0
pub mod handler;
pub mod operations;
mod path_stream;
pub mod query;
pub mod streaming;

pub use handler::JsonToolsHandler;

use mcpant::backend::{ToolDefinition, ToolReply, tool};
use serde_json::Value;
use std::sync::Arc;

/// A tool definition, with the schema of its `structuredContent` when it returns one.
fn definition(
    name: &'static str,
    description: &'static str,
    input_schema: Value,
    output_schema: Option<Value>,
) -> ToolDefinition {
    let mut definition = tool(name, description, input_schema);
    definition.output_schema = output_schema.map(|schema| {
        let Value::Object(schema) = schema else {
            panic!("output_schema for tool {name} must be a JSON object");
        };
        Arc::new(schema)
    });
    definition
}

/// A success reply whose text is accompanied by `structuredContent`.
fn with_data(text: String, data: Value) -> ToolReply {
    ToolReply::text(text).with_structured(data)
}
