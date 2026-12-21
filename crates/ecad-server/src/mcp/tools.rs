//! The tool list: one tool per command, named as the command is, with the
//! command's doc comment for its description and its arguments' schema for
//! its input. A tool's schema stands on its own: the argument struct is its
//! top level, and every `$ref` in it points into its own `$defs`. One tool
//! is MCP's own: `read_written` (`large.rs`).

use ecad_api::command::{commands, CommandInfo};
use schemars::generate::SchemaSettings;
use serde_json::{json, Map, Value};

use super::large::{read_tool, FOLDER, INLINE_LIMIT, READ_TOOL};

const DIALECT: &str = "https://json-schema.org/draft/2020-12/schema";

/// Commands that change nothing a client keeps: they read a drawing, a
/// routing job or its ways, or list sessions.
const READ_ONLY: &[&str] = &[
    "sessions",
    "info",
    "parts",
    "nets",
    "net",
    "connections",
    "copper",
    "swaps",
    "text_form",
    "diff",
    "check",
    "costs",
    "job_status",
    "job_wait",
    "candidates",
    "history",
];

/// A tool as `tools/list` gives it.
pub struct Tool {
    pub name: &'static str,
    definition: Value,
}

impl Tool {
    pub fn definition(&self) -> &Value {
        &self.definition
    }
}

/// Every command as a tool, and the one that reads large replies.
pub fn all() -> Vec<Tool> {
    let read = Tool {
        name: READ_TOOL,
        definition: read_tool(),
    };
    commands().iter().map(tool).chain([read]).collect()
}

fn tool(info: &CommandInfo) -> Tool {
    let mut description = info.description();
    if info.name == "export" {
        description.push_str(&format!(
            " Over MCP, without `to`, a result of more than {} KiB is written into \
             `{FOLDER}/` under the server's first folder, and the reply gives \
             the paths instead of the contents.",
            INLINE_LIMIT / 1024
        ));
    }
    let mut definition = json!({
        "name": info.name,
        "description": description,
        "inputSchema": input_schema(info),
    });
    if READ_ONLY.contains(&info.name) {
        definition["annotations"] = json!({"readOnlyHint": true});
    }
    Tool {
        name: info.name,
        definition,
    }
}

/// The arguments' schema with its own `$defs`. The generator hands back a
/// `$ref` to the argument struct; that struct is made the top level, which
/// clients need to be an object.
fn input_schema(info: &CommandInfo) -> Value {
    let mut generator = SchemaSettings::draft2020_12()
        .with(|s| s.meta_schema = None)
        .into_generator();
    let root = serde_json::to_value((info.args)(&mut generator)).unwrap_or(Value::Null);
    let mut defs = generator.take_definitions(true);
    let mut schema = match root.get("$ref").and_then(Value::as_str) {
        Some(reference) => {
            let name = reference.rsplit('/').next().unwrap_or_default();
            match defs.remove(name) {
                Some(Value::Object(object)) => object,
                _ => Map::new(),
            }
        }
        None => root.as_object().cloned().unwrap_or_default(),
    };
    schema.insert("$schema".into(), DIALECT.into());
    if !defs.is_empty() {
        schema.insert("$defs".into(), Value::Object(defs));
    }
    Value::Object(schema)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every `$ref` under `value`.
    fn refs<'a>(value: &'a Value, out: &mut Vec<&'a str>) {
        match value {
            Value::Object(map) => {
                for (key, inner) in map {
                    match (key.as_str(), inner.as_str()) {
                        ("$ref", Some(reference)) => out.push(reference),
                        _ => refs(inner, out),
                    }
                }
            }
            Value::Array(items) => items.iter().for_each(|i| refs(i, out)),
            _ => {}
        }
    }

    #[test]
    fn one_tool_per_command_with_its_doc() {
        let tools = all();
        assert_eq!(tools.len(), commands().len() + 1);
        let open = tools.iter().find(|t| t.name == "open").unwrap();
        let description = open.definition["description"].as_str().unwrap();
        assert!(description.starts_with("Open a drawing"), "{description}");
        assert!(!description.contains('\n'));
    }

    #[test]
    fn every_schema_is_an_object_that_stands_on_its_own() {
        for tool in all() {
            let schema = &tool.definition["inputSchema"];
            assert_eq!(schema["type"], "object", "{}", tool.name);
            let mut found = Vec::new();
            refs(schema, &mut found);
            for reference in found {
                let name = reference
                    .strip_prefix("#/$defs/")
                    .unwrap_or_else(|| panic!("{}: {reference} leaves the schema", tool.name));
                assert!(
                    schema["$defs"].get(name).is_some(),
                    "{}: {reference} isn't defined in it",
                    tool.name
                );
            }
        }
    }

    #[test]
    fn export_keeps_its_kind_definition_and_says_where_large_files_go() {
        let tools = all();
        let export = tools.iter().find(|t| t.name == "export").unwrap();
        assert!(export.definition["inputSchema"]["$defs"]["ExportKind"].is_object());
        let description = export.definition["description"].as_str().unwrap();
        assert!(description.contains(FOLDER));
    }

    #[test]
    fn reading_commands_say_they_only_read() {
        let tools = all();
        let nets = tools.iter().find(|t| t.name == "nets").unwrap();
        assert_eq!(nets.definition["annotations"]["readOnlyHint"], true);
        let open = tools.iter().find(|t| t.name == "open").unwrap();
        assert!(open.definition.get("annotations").is_none());
    }
}
