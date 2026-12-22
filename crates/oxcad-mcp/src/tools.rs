//! The tools: what they are called, what they ask, what they do.

use crate::files::{self, MAX_TEXT, resolve, revision};
use crate::worker::{self, Outcome};
use oxcad_lang::{SaveError, save_over};
use serde_json::{Value, json};
use std::fs::{self, OpenOptions};
use std::path::Path;

/// The texts of the answer, or why the tool could not do it.
type Answer = Result<Vec<String>, String>;

pub fn list() -> Value {
    let tool = |name: &str, description: &str, properties: Value, required: &[&str]| {
        json!({ "name": name, "description": description,
                "inputSchema": { "type": "object", "properties": properties, "required": required } })
    };
    let path = json!({ "type": "string", "description": "path from the folder of the parts, such as `box.part`" });
    json!([
        tool("language_guide", "How to write a part, with examples. Read it before writing one.", json!({}), &[]),
        tool("list_parts", "The `.part` files of the folder.", json!({}), &[]),
        tool("read_part", "The revision of a part, then its text.", json!({ "path": path }), &["path"]),
        tool(
            "write_part",
            "Writes the whole text of a part, rebuilds it and answers the report. A text that does not load (syntax, \
             unknown word, missing field...) is not written; one that loads but does not build is written.",
            json!({
                "path": path,
                "text": { "type": "string", "description": "the whole text of the part" },
                "revision": { "type": "string", "description":
                    "the one `read_part` or `write_part` gave, to replace a file. Leave out to create a new file." },
                "keep_errors": { "type": "boolean", "description": "write even a text that does not load" }
            }),
            &["path", "text"],
        ),
        tool(
            "build_report",
            "Rebuilds a part: volume, size and features, then the names of its faces and edges; or the errors with \
             line and column.",
            json!({ "path": path }),
            &["path"],
        ),
        tool(
            "export_mesh",
            "Writes the STL or 3MF of a part beside it, under the same name.",
            json!({
                "path": path,
                "format": { "type": "string", "enum": ["stl", "3mf"] },
                "allow_separate_pieces": { "type": "boolean", "description":
                    "export a part that is in several pieces. Ask the person first." }
            }),
            &["path", "format"],
        ),
    ])
}

/// `None` when there is no such tool.
pub fn call(root: &Path, name: &str, arguments: &Value) -> Option<Answer> {
    Some(match name {
        "language_guide" => Ok(vec![include_str!("guide.md").into()]),
        "list_parts" => Ok(vec![match files::list(root) {
            parts if parts.is_empty() => "no part yet".into(),
            parts => parts.join("\n"),
        }]),
        "read_part" => read_part(root, arguments),
        "write_part" => write_part(root, arguments),
        "build_report" => build_report(root, arguments),
        "export_mesh" => export_mesh(root, arguments),
        _ => return None,
    })
}

fn string<'a>(arguments: &'a Value, name: &str) -> Result<&'a str, String> {
    arguments[name].as_str().ok_or_else(|| format!("the argument `{name}` (a string) is missing"))
}

fn read_part(root: &Path, arguments: &Value) -> Answer {
    let name = string(arguments, "path")?;
    let text = files::read(&resolve(root, name)?, name)?;
    Ok(vec![format!("revision: {}", revision(&text)), text])
}

fn build_report(root: &Path, arguments: &Value) -> Answer {
    let name = string(arguments, "path")?;
    let path = resolve(root, name)?;
    let text = files::read(&path, name)?;
    match worker::run("report", &path, name, &text)? {
        Outcome::Done(report) => Ok(vec![report]),
        Outcome::NotLoaded(errors) | Outcome::NotBuilt(errors) => Err(errors),
    }
}

fn write_part(root: &Path, arguments: &Value) -> Answer {
    let name = string(arguments, "path")?;
    let text = string(arguments, "text")?;
    let given = arguments["revision"].as_str().filter(|r| !r.is_empty());
    let keep_errors = arguments["keep_errors"].as_bool() == Some(true);
    if text.len() > MAX_TEXT {
        return Err(format!("not written: the text is larger than {} KiB", MAX_TEXT / 1024));
    }
    let path = resolve(root, name)?;
    let changed = || format!("not written: `{name}` changed since that revision; read it again");
    let known = match given {
        Some(given) => {
            let current = files::read(&path, name).map_err(|_| changed())?;
            if revision(&current) != given {
                return Err(changed());
            }
            Some(current)
        }
        None if path.exists() => {
            return Err(format!("not written: `{name}` exists; read it and give its revision"));
        }
        None => None,
    };
    // Built before it is written; `save_over` then sees what changed meanwhile.
    let (loads, report) = match worker::run("report", &path, name, text) {
        Ok(Outcome::Done(report)) => (true, report),
        Ok(Outcome::NotBuilt(errors)) => (true, format!("but it does not build:\n{errors}")),
        Ok(Outcome::NotLoaded(errors)) => (false, errors),
        Err(crash) => (false, crash),
    };
    if !loads && !keep_errors {
        return Err(format!("not written:\n{report}"));
    }
    let save = |known: &str| {
        save_over(&path, Some(known), text).map_err(|e| match e {
            SaveError::ChangedElsewhere => changed(),
            SaveError::Disk => format!("not written: the disk refused `{name}`"),
        })
    };
    // The folder may have been swapped for a link during the build.
    resolve(root, name)?;
    match known {
        Some(known) => save(&known)?,
        None => {
            // Takes the name, so that nothing written meanwhile is replaced.
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
                .map_err(|e| format!("not written: cannot create `{name}`: {e}"))?;
            save("").inspect_err(|_| {
                if fs::metadata(&path).is_ok_and(|m| m.len() == 0) {
                    let _ = fs::remove_file(&path);
                }
            })?;
        }
    }
    let report = if loads { report } else { format!("but it does not load:\n{report}") };
    Ok(vec![format!("written: {name}, revision: {}\n{report}", revision(text))])
}

fn export_mesh(root: &Path, arguments: &Value) -> Answer {
    let name = string(arguments, "path")?;
    let format = string(arguments, "format")?;
    if !matches!(format, "stl" | "3mf") {
        return Err("`format` is `stl` or `3mf`".into());
    }
    let path = resolve(root, name)?;
    let text = files::read(&path, name)?;
    if fs::symlink_metadata(path.with_extension(format)).is_ok_and(|m| !m.is_file()) {
        return Err(format!("not exported: the `.{format}` beside `{name}` is a link or a folder"));
    }
    let pieces = arguments["allow_separate_pieces"].as_bool() == Some(true);
    let mode = if pieces { format!("{format}+pieces") } else { format.into() };
    match worker::run(&mode, &path, name, &text)? {
        Outcome::Done(done) => Ok(vec![done]),
        Outcome::NotLoaded(errors) | Outcome::NotBuilt(errors) => Err(errors),
    }
}
