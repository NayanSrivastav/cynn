use crate::audit::run_audit;
use crate::core::{GenesisAnalyzer, Target};
use crate::git::GitRepo;
use crate::output::render_json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

/// Inbound JSON-RPC 2.0 request or notification
#[derive(Debug, Deserialize)]
pub struct JsonRpcRequest {
    pub jsonrpc: String,
    pub id: Option<Value>,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

/// Outbound JSON-RPC 2.0 response
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct JsonRpcResponse {
    pub jsonrpc: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<JsonRpcError>,
}

/// JSON-RPC 2.0 error body
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct JsonRpcError {
    pub code: i32,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

/// Run the MCP server over standard input and standard output
pub fn run_stdio_server() -> io::Result<()> {
    // In MCP mode, disable interactive terminal prompts on stdin
    std::env::set_var("CYNN_MCP", "1");
    crate::enrich::provider::disable_interactive_prompt();
    let stdin = io::stdin();
    let mut stdout = io::stdout();

    for line in stdin.lock().lines() {
        let line = match line {
            Ok(l) => l,
            Err(e) => {
                eprintln!("[cynn-mcp] Error reading from stdin: {e}");
                break;
            }
        };

        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        if let Some(response) = handle_jsonrpc_message(trimmed) {
            let serialized = serde_json::to_string(&response).unwrap_or_default();
            writeln!(stdout, "{serialized}")?;
            stdout.flush()?;
        }
    }

    Ok(())
}

/// Process a single JSON-RPC message string and produce an optional response
pub fn handle_jsonrpc_message(msg: &str) -> Option<JsonRpcResponse> {
    let req: JsonRpcRequest = match serde_json::from_str(msg) {
        Ok(r) => r,
        Err(e) => {
            return Some(JsonRpcResponse {
                jsonrpc: "2.0",
                id: None,
                result: None,
                error: Some(JsonRpcError {
                    code: -32700,
                    message: format!("Parse error: {e}"),
                    data: None,
                }),
            });
        }
    };

    let id = req.id.clone();

    // Notifications (no id) require no response
    if id.is_none() && req.method.starts_with("notifications/") {
        return None;
    }

    match req.method.as_str() {
        "initialize" => Some(JsonRpcResponse {
            jsonrpc: "2.0",
            id,
            result: Some(json!({
                "protocolVersion": "2024-11-05",
                "capabilities": {
                    "tools": {}
                },
                "serverInfo": {
                    "name": "cynn",
                    "version": env!("CARGO_PKG_VERSION")
                }
            })),
            error: None,
        }),

        "ping" => Some(JsonRpcResponse {
            jsonrpc: "2.0",
            id,
            result: Some(json!({})),
            error: None,
        }),

        "tools/list" => Some(tools_list_response(id)),

        "tools/call" => {
            let tool_name = req
                .params
                .get("name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            let arguments = req.params.get("arguments").cloned().unwrap_or(json!({}));
            Some(execute_tool(id, tool_name, &arguments))
        }

        unknown => Some(JsonRpcResponse {
            jsonrpc: "2.0",
            id,
            result: None,
            error: Some(JsonRpcError {
                code: -32601,
                message: format!("Method not found: '{unknown}'"),
                data: None,
            }),
        }),
    }
}

fn tools_list_response(id: Option<Value>) -> JsonRpcResponse {
    JsonRpcResponse {
        jsonrpc: "2.0",
        id,
        result: Some(json!({
            "tools": [
                {
                    "name": "cynn_lineage",
                    "description": "Reconstruct the true genesis commit, PR discussions, reviewer rationale, and confidence metrics for any line range or function before modifying legacy code.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "target": {
                                "type": "string",
                                "description": "Target file and line range or function (e.g. 'src/main.rs:1-10', 'file.rs:42', or 'file.rs:function_name')"
                            },
                            "repo": {
                                "type": "string",
                                "description": "Optional repository path (defaults to current working directory)"
                            },
                            "diff": {
                                "type": "boolean",
                                "description": "Include the unified patch from the introducing genesis commit"
                            },
                            "ignore_revs_file": {
                                "type": "string",
                                "description": "Optional path to file listing commits to ignore (defaults to auto-detecting .git-blame-ignore-revs)"
                            },
                            "ignore_revs": {
                                "type": "array",
                                "items": { "type": "string" },
                                "description": "Optional list of commit SHAs to ignore during blame traversal"
                            }
                        },
                        "required": ["target"]
                    }
                },
                {
                    "name": "cynn_audit",
                    "description": "Audit a file or directory for dormant legacy code, unrecorded rationale, and high-churn multi-origin blocks.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "path": {
                                "type": "string",
                                "description": "File or directory path to audit (defaults to '.')"
                            },
                            "repo": {
                                "type": "string",
                                "description": "Optional repository path (defaults to current working directory)"
                            },
                            "min_dormant_months": {
                                "type": "integer",
                                "description": "Minimum dormancy in months (default: 24)"
                            },
                            "ignore_revs_file": {
                                "type": "string",
                                "description": "Optional path to file listing commits to ignore (defaults to auto-detecting .git-blame-ignore-revs)"
                            },
                            "ignore_revs": {
                                "type": "array",
                                "items": { "type": "string" },
                                "description": "Optional list of commit SHAs to ignore during blame traversal"
                            }
                        }
                    }
                }
            ]
        })),
        error: None,
    }
}

fn execute_tool(id: Option<Value>, tool_name: &str, arguments: &Value) -> JsonRpcResponse {
    match tool_name {
        "cynn_lineage" => execute_cynn_lineage(id, arguments),
        "cynn_audit" => execute_cynn_audit(id, arguments),
        unknown => make_tool_error(id, format!("Unknown tool: '{unknown}'")),
    }
}

fn execute_cynn_lineage(id: Option<Value>, arguments: &Value) -> JsonRpcResponse {
    let Some(target_str) = arguments.get("target").and_then(serde_json::Value::as_str) else {
        return make_tool_error(id, "Missing required argument 'target'");
    };

    let repo_arg = arguments
        .get("repo")
        .and_then(serde_json::Value::as_str)
        .map(String::from);

    let diff = arguments
        .get("diff")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);

    let parsed_remote = Target::parse_remote_url(target_str);
    let (repo_str, target, git_ref) = if let Some(rt) = parsed_remote {
        let r_url = repo_arg.unwrap_or(rt.repo_url);
        let Some(file_path) = rt.file_path else {
            return make_tool_error(
                id,
                format!(
                    "Target '{target_str}' specifies remote repository without a file path. Use cynn_audit to audit this repository."
                ),
            );
        };
        let t = Target {
            path: file_path,
            start_line: rt.start_line,
            end_line: rt.end_line,
            function_name: rt.function_name,
        };
        (r_url, t, rt.git_ref)
    } else {
        let t: Target = match target_str.parse() {
            Ok(t) => t,
            Err(e) => {
                return make_tool_error(id, format!("Invalid target: {e}"));
            }
        };
        (repo_arg.unwrap_or_else(|| ".".to_string()), t, None)
    };

    let repo = match GitRepo::discover_or_clone(Path::new(&repo_str), git_ref.as_deref()) {
        Ok(r) => r,
        Err(e) => {
            return make_tool_error(id, format!("Git discovery failed: {e}"));
        }
    };

    let ignore_revs_file = arguments
        .get("ignore_revs_file")
        .and_then(serde_json::Value::as_str)
        .map(PathBuf::from);

    let ignore_revs: Vec<String> = arguments
        .get("ignore_revs")
        .and_then(serde_json::Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(serde_json::Value::as_str)
                .map(String::from)
                .collect()
        })
        .unwrap_or_default();

    let analyzer = GenesisAnalyzer::new(&repo);
    let dossier = match analyzer.analyze_with_config(
        &target,
        diff,
        ignore_revs_file.as_deref(),
        &ignore_revs,
    ) {
        Ok(d) => d,
        Err(e) => {
            return make_tool_error(id, format!("Analysis failed: {e}"));
        }
    };

    let json_payload = match render_json(&dossier) {
        Ok(j) => j,
        Err(e) => {
            return make_tool_error(id, format!("Serialization failed: {e}"));
        }
    };

    JsonRpcResponse {
        jsonrpc: "2.0",
        id,
        result: Some(json!({
            "content": [
                {
                    "type": "text",
                    "text": json_payload
                }
            ],
            "isError": false
        })),
        error: None,
    }
}

#[allow(clippy::too_many_lines)]
fn execute_cynn_audit(id: Option<Value>, arguments: &Value) -> JsonRpcResponse {
    let path_str = arguments
        .get("path")
        .and_then(serde_json::Value::as_str)
        .unwrap_or(".");

    let repo_arg = arguments
        .get("repo")
        .and_then(serde_json::Value::as_str)
        .map(String::from);

    let min_dormant_months = arguments
        .get("min_dormant_months")
        .and_then(serde_json::Value::as_u64)
        .map_or(24, |m| u32::try_from(m).unwrap_or(24));

    let ignore_revs_file = arguments
        .get("ignore_revs_file")
        .and_then(serde_json::Value::as_str)
        .map(PathBuf::from);

    let ignore_revs: Vec<String> = arguments
        .get("ignore_revs")
        .and_then(serde_json::Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(serde_json::Value::as_str)
                .map(String::from)
                .collect()
        })
        .unwrap_or_default();

    let (repo_str, mut audit_rel_path, git_ref) = if let Some(ref r) = repo_arg {
        if crate::git::is_remote_repo_url(r) {
            (r.clone(), PathBuf::from(path_str), None)
        } else if crate::git::is_remote_repo_url(path_str) {
            let remote_target = Target::parse_remote_url(path_str);
            let (r_url, r_path, r_ref) = if let Some(rt) = remote_target {
                let sub = rt.file_path.unwrap_or_else(|| PathBuf::from("."));
                (rt.repo_url, sub, rt.git_ref)
            } else {
                (path_str.to_string(), PathBuf::from("."), None)
            };
            (r_url, r_path, r_ref)
        } else {
            (r.clone(), PathBuf::from(path_str), None)
        }
    } else if crate::git::is_remote_repo_url(path_str) {
        let remote_target = Target::parse_remote_url(path_str);
        let (r_url, r_path, r_ref) = if let Some(rt) = remote_target {
            let sub = rt.file_path.unwrap_or_else(|| PathBuf::from("."));
            (rt.repo_url, sub, rt.git_ref)
        } else {
            (path_str.to_string(), PathBuf::from("."), None)
        };
        (r_url, r_path, r_ref)
    } else {
        let local_p = Path::new(path_str);
        let repo_path = if local_p.exists() {
            local_p.to_string_lossy().to_string()
        } else {
            ".".to_string()
        };
        (repo_path, PathBuf::from(path_str), None)
    };

    let repo = match GitRepo::discover_or_clone(Path::new(&repo_str), git_ref.as_deref()) {
        Ok(r) => r,
        Err(e) => {
            return make_tool_error(id, format!("Git discovery failed: {e}"));
        }
    };

    if audit_rel_path.is_absolute() {
        if let Ok(rel) = audit_rel_path.strip_prefix(&repo.root) {
            audit_rel_path = rel.to_path_buf();
        }
    }

    let report = match run_audit(
        &repo,
        &audit_rel_path,
        min_dormant_months,
        ignore_revs_file.as_deref(),
        &ignore_revs,
    ) {
        Ok(r) => r,
        Err(e) => {
            return make_tool_error(id, format!("Audit failed: {e}"));
        }
    };

    let json_payload = match serde_json::to_string_pretty(&report) {
        Ok(j) => j,
        Err(e) => {
            return make_tool_error(id, format!("Serialization failed: {e}"));
        }
    };

    JsonRpcResponse {
        jsonrpc: "2.0",
        id,
        result: Some(json!({
            "content": [
                {
                    "type": "text",
                    "text": json_payload
                }
            ],
            "isError": false
        })),
        error: None,
    }
}

fn make_tool_error(id: Option<Value>, message: impl Into<String>) -> JsonRpcResponse {
    JsonRpcResponse {
        jsonrpc: "2.0",
        id,
        result: Some(json!({
            "content": [
                {
                    "type": "text",
                    "text": message.into()
                }
            ],
            "isError": true
        })),
        error: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mcp_initialize() {
        let msg = r#"{"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2024-11-05"}}"#;
        let resp = handle_jsonrpc_message(msg).expect("Expected response");
        assert_eq!(resp.id, Some(json!(1)));
        let result = resp.result.expect("Expected result");
        assert_eq!(result["serverInfo"]["name"], "cynn");
    }

    #[test]
    fn test_mcp_tools_list() {
        let msg = r#"{"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}}"#;
        let resp = handle_jsonrpc_message(msg).expect("Expected response");
        assert_eq!(resp.id, Some(json!(2)));
        let result = resp.result.expect("Expected result");
        let tools = result["tools"].as_array().expect("Expected array of tools");
        assert_eq!(tools.len(), 2);
        assert_eq!(tools[0]["name"], "cynn_lineage");
        assert_eq!(tools[1]["name"], "cynn_audit");
    }

    #[test]
    fn test_mcp_unknown_method() {
        let msg = r#"{"jsonrpc": "2.0", "id": 99, "method": "foobar", "params": {}}"#;
        let resp = handle_jsonrpc_message(msg).expect("Expected response");
        assert_eq!(resp.id, Some(json!(99)));
        let err = resp.error.expect("Expected error");
        assert_eq!(err.code, -32601);
    }
}
