//! The engine runs in a child process, this same program: OpenCascade may crash, or take forever on odd input, and
//! only a process can be stopped from outside. The server always answers.
// shortcut: one request at a time, so a long build delays the next answer by up to `LIMIT`, and `notifications/cancelled`
// is ignored. Serve requests on threads if agents start to wait.

use oxcad_cli::{Failure, compile, designations, mesh_bytes};
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const LIMIT: Duration = Duration::from_secs(60);
const NOT_LOADED: u8 = 10;
const NOT_BUILT: u8 = 11;

#[derive(Debug)]
pub enum Outcome {
    Done(String),
    NotLoaded(String),
    NotBuilt(String),
}

/// Asks a child to work on `text`, the part at `path`. `mode` is `report`, `stl` or `3mf`, the last two with `+pieces`
/// to allow a part in several pieces. `Err` when the child did not finish.
pub fn run(mode: &str, path: &Path, shown: &str, text: &str) -> Result<Outcome, String> {
    let program = std::env::current_exe().map_err(|e| format!("cannot start the engine: {e}"))?;
    let mut command = Command::new(program);
    command.args(["--worker", mode]).arg(path).arg(shown);
    limited(command, text, LIMIT)
}

fn limited(mut command: Command, input: &str, limit: Duration) -> Result<Outcome, String> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot start the engine: {e}"))?;
    let (mut stdin, input) = (child.stdin.take().expect("piped"), input.to_string());
    // Threads: a full pipe would block the child, and so the limit.
    thread::spawn(move || stdin.write_all(input.as_bytes()));
    let drain = |mut pipe: Box<dyn Read + Send>| {
        thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = pipe.read_to_end(&mut bytes);
            String::from_utf8_lossy(&bytes).into_owned()
        })
    };
    let stdout = drain(Box::new(child.stdout.take().expect("piped")));
    let stderr = drain(Box::new(child.stderr.take().expect("piped")));
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if start.elapsed() < limit => thread::sleep(Duration::from_millis(10)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("the engine was stopped after {} s: this part is too slow", limit.as_secs()));
            }
        }
    };
    let (stdout, stderr) = (stdout.join().unwrap_or_default(), stderr.join().unwrap_or_default());
    match status.code().and_then(|c| u8::try_from(c).ok()) {
        Some(0) => Ok(Outcome::Done(stdout)),
        Some(NOT_LOADED) => Ok(Outcome::NotLoaded(stderr)),
        Some(NOT_BUILT) => Ok(Outcome::NotBuilt(stderr)),
        _ => {
            let last: String = stderr.chars().take(2000).collect();
            Err(format!("the engine crashed on this part ({status})\n{last}"))
        }
    }
}

/// The other side of [`run`].
pub fn child(mode: &str, path: &Path, shown: &str) -> ExitCode {
    let mut text = String::new();
    let result = io::stdin()
        .read_to_string(&mut text)
        .map_err(|e| Failure::Build(e.to_string()))
        .and_then(|_| work(mode, path, shown, &text));
    let (code, message) = match result {
        Ok(done) => {
            print!("{done}");
            return ExitCode::SUCCESS;
        }
        Err(Failure::Load(errors)) => (NOT_LOADED, errors),
        Err(Failure::Build(errors)) => (NOT_BUILT, errors),
    };
    eprint!("{message}");
    ExitCode::from(code)
}

fn work(mode: &str, path: &Path, shown: &str, text: &str) -> Result<String, Failure> {
    let build = compile(path, shown, text)?;
    let report = build.report.to_string();
    if mode == "report" {
        return Ok(match build.shape {
            Some(_) => format!("{report}\n{}", designations(&build)),
            None => report,
        });
    }
    let (format, pieces) = match mode.strip_suffix("+pieces") {
        Some(format) => (format, true),
        None => (mode, false),
    };
    if build.shape.is_none() {
        return Err(Failure::Build("not exported: the part has no volume yet, an `extrude` makes one".into()));
    }
    if build.report.pieces > 1 && !pieces {
        let message = format!(
            "not exported: the part is in {} separate pieces. Merge them, or ask the person and give \
             `allow_separate_pieces`.\n{report}",
            build.report.pieces
        );
        return Err(Failure::Build(message));
    }
    let file = path.with_extension(format);
    mesh_bytes(&build, format == "3mf")
        .and_then(|bytes| oxcad_lang::write_atomic(&file, &bytes))
        .map_err(|e| Failure::Build(format!("not exported: {e}")))?;
    let name = Path::new(shown).with_extension(format);
    Ok(format!("written: {}\n{report}", name.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shell(script: &str, limit: Duration) -> String {
        let mut command = Command::new("sh");
        command.args(["-c", script]);
        limited(command, "", limit).unwrap_err()
    }

    #[test]
    fn a_crash_and_a_hang_become_errors() {
        let crash = shell("echo boom >&2; kill -SEGV $$", LIMIT);
        assert!(crash.contains("crashed") && crash.contains("boom"), "{crash}");
        assert!(shell("exit 101", LIMIT).contains("crashed"));
        let start = Instant::now();
        assert!(shell("exec sleep 30", Duration::from_millis(200)).contains("stopped"));
        assert!(start.elapsed() < Duration::from_secs(10));
    }
}
