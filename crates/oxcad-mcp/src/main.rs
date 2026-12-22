//! `oxcad-mcp <folder>`: a Model Context Protocol server on stdio, one JSON-RPC message per line. Stdout carries the
//! protocol and nothing else; nothing listens on the network.
//!
//! Two ways of the protocol are served: with `initialize` (2025-11-25, 2025-06-18), and without it, the version of
//! each request in its `_meta` (2026-07-28). Written by hand: the official SDK brings an async runtime, and these few
//! requests, served one at a time, need none.

mod files;
mod tools;
mod worker;

use serde_json::{Value, json};
use std::io::{self, BufRead, Read, Write};
use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "usage: oxcad-mcp <folder of parts>";
const WITH_HANDSHAKE: [&str; 2] = ["2025-11-25", "2025-06-18"];
const STATELESS: &str = "2026-07-28";
const VERSION_KEY: &str = "io.modelcontextprotocol/protocolVersion";
/// Longest message: a part of the largest size, even with every character escaped.
const MAX_LINE: u64 = 2 * 1024 * 1024;
const INSTRUCTIONS: &str = "Oxcad is a CAD where a part is a text file (`.part`). Call `language_guide` before \
writing a part. Write the whole text with `write_part`: the answer is the report of the rebuild, or the errors with \
line and column. Fix the text and write again.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["--worker", mode, path, shown] => worker::child(mode, Path::new(path), shown),
        [folder] if !folder.starts_with('-') => match Path::new(folder).canonicalize() {
            Ok(root) if root.is_dir() => serve(&root),
            _ => {
                eprintln!("{folder} is not a folder");
                ExitCode::FAILURE
            }
        },
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

/// Answers until stdin is closed.
fn serve(root: &Path) -> ExitCode {
    let (mut input, mut output) = (io::stdin().lock(), io::stdout().lock());
    let mut line = Vec::new();
    loop {
        line.clear();
        match (&mut input).take(MAX_LINE).read_until(b'\n', &mut line) {
            Ok(0) => return ExitCode::SUCCESS,
            Ok(_) => {}
            Err(_) => return ExitCode::FAILURE,
        }
        let answer = if line.len() as u64 == MAX_LINE && line.last() != Some(&b'\n') {
            if input.skip_until(b'\n').is_err() {
                return ExitCode::FAILURE;
            }
            Some(error(Value::Null, -32600, "message too long", None))
        } else if line.iter().all(u8::is_ascii_whitespace) {
            None
        } else {
            match serde_json::from_slice(&line) {
                Ok(message) => answer(root, &message),
                Err(_) => Some(error(Value::Null, -32700, "parse error", None)),
            }
        };
        if let Some(answer) = answer
            && writeln!(output, "{answer}").and_then(|()| output.flush()).is_err()
        {
            return ExitCode::FAILURE;
        }
    }
}

fn error(id: Value, code: i64, message: &str, data: Option<Value>) -> Value {
    let mut error = json!({ "code": code, "message": message });
    if let Some(data) = data {
        error["data"] = data;
    }
    json!({ "jsonrpc": "2.0", "id": id, "error": error })
}

/// `None` for what is never answered: notifications, and answers to requests we did not make.
fn answer(root: &Path, message: &Value) -> Option<Value> {
    let Some(object) = message.as_object() else {
        return Some(error(Value::Null, -32600, "invalid request", None));
    };
    let Some(method) = object.get("method").and_then(Value::as_str) else {
        let response = object.contains_key("result") || object.contains_key("error");
        let id = object.get("id").cloned().unwrap_or_default();
        return (!response).then(|| error(id, -32600, "invalid request", None));
    };
    let id = object.get("id")?.clone();
    let params = &message["params"];

    let version = params["_meta"].get(VERSION_KEY);
    if let Some(version) = version
        && version != STATELESS
    {
        let data = json!({ "supported": [STATELESS], "requested": version });
        return Some(error(id, -32022, "Unsupported protocol version", Some(data)));
    }
    let server = json!({ "name": "oxcad-mcp", "version": env!("CARGO_PKG_VERSION") });
    let capabilities = json!({ "tools": {} });
    let cached = |mut result: Value| {
        if version.is_some() {
            result["ttlMs"] = 3_600_000.into();
            result["cacheScope"] = "private".into();
        }
        result
    };
    let mut result = match method {
        "initialize" => {
            let asked = params["protocolVersion"].as_str().unwrap_or_default();
            let spoken = WITH_HANDSHAKE.into_iter().find(|v| *v == asked).unwrap_or(WITH_HANDSHAKE[0]);
            json!({ "protocolVersion": spoken, "capabilities": capabilities, "serverInfo": server,
                    "instructions": INSTRUCTIONS })
        }
        "server/discover" if version.is_some() => cached(json!({
            "supportedVersions": [STATELESS], "capabilities": capabilities, "instructions": INSTRUCTIONS
        })),
        "ping" => json!({}),
        "tools/list" => cached(json!({ "tools": tools::list() })),
        "tools/call" => {
            let Some(result) = params["name"].as_str().and_then(|name| tools::call(root, name, &params["arguments"]))
            else {
                return Some(error(id, -32602, "unknown tool", None));
            };
            let (text, is_error) = match result {
                Ok(content) => (content, false),
                Err(message) => (vec![message], true),
            };
            let content: Vec<Value> = text.into_iter().map(|t| json!({ "type": "text", "text": t })).collect();
            json!({ "content": content, "isError": is_error })
        }
        _ => return Some(error(id, -32601, "method not found", None)),
    };
    if version.is_some() {
        result["resultType"] = "complete".into();
        result["_meta"] = json!({ "io.modelcontextprotocol/serverInfo": server });
    }
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}
