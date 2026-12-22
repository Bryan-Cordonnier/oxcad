//! A client that talks to the built server over its pipes.

use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;
use std::{fs, thread};

const PLATE: &str = "part \"P\" {\n    sketch s {\n        plane: XY\n        rect r { center: (0, 0), size: (20, 10) }\n    }\n    extrude e { profile: s, distance: 3 }\n}\n";

struct Server {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<String>,
    id: u64,
}

impl Server {
    fn start(folder: &Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_oxcad-mcp"))
            .arg(folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let (send, lines) = channel();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        thread::spawn(move || stdout.lines().map_while(Result::ok).try_for_each(|line| send.send(line)));
        let stdin = child.stdin.take();
        Self { child, stdin, lines, id: 0 }
    }

    fn send(&mut self, line: &str) {
        writeln!(self.stdin.as_mut().unwrap(), "{line}").unwrap();
    }

    fn receive(&mut self) -> Value {
        let line = self.lines.recv_timeout(Duration::from_secs(90)).expect("no answer");
        let message: Value = serde_json::from_str(&line).expect(&line);
        assert_eq!(message["jsonrpc"], "2.0", "{line}");
        message
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        self.id += 1;
        self.send(&json!({ "jsonrpc": "2.0", "id": self.id, "method": method, "params": params }).to_string());
        let answer = self.receive();
        assert_eq!(answer["id"], self.id, "{answer}");
        answer
    }

    /// The texts of the answer put together, and whether it is an error.
    fn call(&mut self, tool: &str, arguments: Value) -> (bool, String) {
        let answer = self.request("tools/call", json!({ "name": tool, "arguments": arguments }));
        let result = &answer["result"];
        let texts: Vec<&str> =
            result["content"].as_array().expect("content").iter().map(|c| c["text"].as_str().unwrap()).collect();
        (result["isError"].as_bool().unwrap(), texts.join("\n"))
    }
}

/// An empty folder of its own.
fn folder(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    folder
}

fn revision(answer: &str) -> String {
    answer.split_once("revision: ").unwrap().1[..16].to_string()
}

#[test]
fn a_conversation() {
    let dir = folder("conversation");
    let mut server = Server::start(&dir);
    let init = server.request("initialize", json!({ "protocolVersion": "2025-06-18", "capabilities": {} }));
    assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
    assert!(init["result"]["capabilities"]["tools"].is_object());
    // Never answered: the next line read is the answer to the ping.
    server.send(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
    server.send(r#"{"jsonrpc":"2.0","method":"notifications/nothing"}"#);
    server.send(r#"{"jsonrpc":"2.0","id":99,"result":{}}"#);
    server.send("");
    assert_eq!(server.request("ping", json!({}))["result"], json!({}));
    let tools = server.request("tools/list", json!({}));
    let names: Vec<_> = tools["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].clone()).collect();
    assert_eq!(
        names,
        ["language_guide", "list_parts", "read_part", "write_part", "build_report", "export_mesh"]
    );

    assert_eq!(server.call("list_parts", json!({})), (false, "no part yet".into()));
    let (error, written) = server.call("write_part", json!({ "path": "plate.part", "text": PLATE }));
    assert!(!error && written.contains("build ok: P") && written.contains("e.side(r.top)"), "{written}");
    assert!(written.contains("edge_between("), "{written}");
    assert_eq!(server.call("list_parts", json!({})).1, "plate.part");
    let (_, read) = server.call("read_part", json!({ "path": "plate.part" }));
    assert!(read.ends_with(PLATE) && revision(&read) == revision(&written), "{read}");
    let (error, report) = server.call("build_report", json!({ "path": "plate.part" }));
    assert!(!error && report.contains("size: 20.0 x 10.0 x 3.0 mm"), "{report}");
    for format in ["stl", "3mf"] {
        let (error, done) = server.call("export_mesh", json!({ "path": "plate.part", "format": format }));
        assert!(!error && done.starts_with(&format!("written: plate.{format}")), "{done}");
        assert!(dir.join(format!("plate.{format}")).metadata().unwrap().len() > 100);
    }

    // Does not load: nothing is written unless asked.
    let bad = PLATE.replace("distance: 3", "distance 3");
    let (error, why) = server.call("write_part", json!({ "path": "bad.part", "text": bad }));
    assert!(error && why.contains("bad.part:6:") && !dir.join("bad.part").exists(), "{why}");
    let (error, why) = server.call("write_part", json!({ "path": "bad.part", "text": bad, "keep_errors": true }));
    assert!(!error && why.contains("does not load"), "{why}");
    assert_eq!(fs::read_to_string(dir.join("bad.part")).unwrap(), bad);
    // Loads but does not build: written, and told.
    let unbuilt = PLATE.replace("profile: s,", "profile: nothing,");
    let (error, why) = server.call("write_part", json!({ "path": "unbuilt.part", "text": unbuilt }));
    assert!(!error && why.contains("but it does not build") && why.contains("error E"), "{why}");
    assert!(dir.join("unbuilt.part").exists());
    let (error, why) = server.call("export_mesh", json!({ "path": "unbuilt.part", "format": "stl" }));
    assert!(error && !dir.join("unbuilt.stl").exists(), "{why}");

    // Two pieces are only exported when asked.
    let two = PLATE.replace("size: (20, 10) }", "size: (20, 10) }\n        circle c { center: (40, 0), diameter: 5 }");
    server.call("write_part", json!({ "path": "two.part", "text": two }));
    let (error, why) = server.call("export_mesh", json!({ "path": "two.part", "format": "stl" }));
    assert!(error && why.contains("2 separate pieces") && !dir.join("two.stl").exists(), "{why}");
    let ask = json!({ "path": "two.part", "format": "stl", "allow_separate_pieces": true });
    assert!(!server.call("export_mesh", ask).0);

    // Errors of the protocol.
    assert_eq!(server.request("resources/list", json!({}))["error"]["code"], -32601);
    assert_eq!(server.request("server/discover", json!({}))["error"]["code"], -32601);
    assert_eq!(server.request("tools/call", json!({ "name": "rm" }))["error"]["code"], -32602);
    assert!(server.call("read_part", json!({})).0);
    for (line, code) in [("{oops", -32700), ("[]", -32600), (r#"{"id":1}"#, -32600)] {
        server.send(line);
        assert_eq!(server.receive()["error"]["code"], code, "{line}");
    }
    server.send(&"x".repeat(3 * 1024 * 1024));
    assert_eq!(server.receive()["error"]["message"], "message too long");
    assert_eq!(server.request("ping", json!({}))["result"], json!({}));
    // Closing stdin ends the server.
    server.stdin = None;
    assert!(server.child.wait().unwrap().success());
}

#[test]
fn without_handshake() {
    let mut server = Server::start(&folder("stateless"));
    let meta = |version: &str| json!({ "_meta": { "io.modelcontextprotocol/protocolVersion": version } });
    let found = server.request("server/discover", meta("2026-07-28"));
    assert_eq!(found["result"]["supportedVersions"], json!(["2026-07-28"]));
    let tools = server.request("tools/list", meta("2026-07-28"));
    assert_eq!(tools["result"]["resultType"], "complete");
    assert!(tools["result"]["ttlMs"].is_u64());
    let refused = server.request("tools/list", meta("1900-01-01"));
    assert_eq!(refused["error"]["code"], -32022);
    let init = server.request("initialize", json!({ "protocolVersion": "1999-01-01" }));
    assert_eq!(init["result"]["protocolVersion"], "2025-11-25");
}

#[test]
fn nothing_leaves_the_folder() {
    let base = folder("escape");
    let (dir, outside) = (base.join("parts"), base.join("outside"));
    fs::create_dir_all(dir.join("sub")).unwrap();
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("secret.part"), PLATE).unwrap();
    fs::write(dir.join("plate.part"), PLATE).unwrap();
    fs::write(dir.join("notes.txt"), "private").unwrap();
    symlink(&outside, dir.join("linked")).unwrap();
    symlink(outside.join("secret.part"), dir.join("file.part")).unwrap();
    symlink(dir.join("plate.part"), dir.join("inside.part")).unwrap();
    symlink(outside.join("new.part"), dir.join("dangling.part")).unwrap();
    symlink(outside.join("mesh.stl"), dir.join("plate.stl")).unwrap();
    let mut server = Server::start(&dir);

    assert_eq!(server.call("list_parts", json!({})).1, "plate.part");
    let secret = revision(&{
        fs::write(dir.join("copy.part"), PLATE).unwrap();
        server.call("read_part", json!({ "path": "copy.part" })).1
    });
    let absolute = outside.join("secret.part");
    for path in [
        "../outside/secret.part",
        "sub/../../outside/secret.part",
        absolute.to_str().unwrap(),
        "linked/secret.part",
        "linked/new.part",
        "file.part",
        "inside.part",
        "dangling.part",
        "notes.txt",
        "plate.stl",
        "..\\outside\\secret.part",
        "./plate.part",
        "sub",
        "missing/new.part",
        "",
    ] {
        for (tool, arguments) in [
            ("read_part", json!({ "path": path })),
            ("build_report", json!({ "path": path })),
            ("write_part", json!({ "path": path, "text": PLATE })),
            ("write_part", json!({ "path": path, "text": PLATE, "revision": secret })),
            ("export_mesh", json!({ "path": path, "format": "stl" })),
        ] {
            let (error, why) = server.call(tool, arguments);
            assert!(error, "{tool} {path}: {why}");
        }
    }
    // A `use` does not reach outside either.
    let using = PLATE.replace("part \"P\" {", "part \"P\" {\n    use \"linked/secret.part\" as other");
    let (error, why) = server.call("write_part", json!({ "path": "using.part", "text": using }));
    assert!(error && why.contains("E0107"), "{why}");
    // Never through a link, never another extension.
    let (error, why) = server.call("export_mesh", json!({ "path": "plate.part", "format": "stl" }));
    assert!(error && why.contains("link"), "{why}");
    assert!(server.call("export_mesh", json!({ "path": "plate.part", "format": "part" })).0);
    let huge = format!("{PLATE}//{}", "x".repeat(300 * 1024));
    let (error, why) = server.call("write_part", json!({ "path": "huge.part", "text": huge }));
    assert!(error && why.contains("larger than"), "{why}");
    fs::write(dir.join("huge.part"), huge).unwrap();
    assert!(server.call("read_part", json!({ "path": "huge.part" })).0);

    assert_eq!(fs::read_dir(&outside).unwrap().count(), 1);
    assert_eq!(fs::read_to_string(outside.join("secret.part")).unwrap(), PLATE);
}

#[test]
fn a_file_changed_elsewhere_is_not_replaced() {
    let dir = folder("concurrent");
    let file = dir.join("plate.part");
    fs::write(&file, PLATE).unwrap();
    let mut server = Server::start(&dir);
    let old = revision(&server.call("read_part", json!({ "path": "plate.part" })).1);
    let theirs = PLATE.replace("distance: 3", "distance: 4");
    fs::write(&file, &theirs).unwrap();
    let mine = PLATE.replace("distance: 3", "distance: 5");
    for arguments in [
        json!({ "path": "plate.part", "text": mine, "revision": old }),
        json!({ "path": "plate.part", "text": mine }),
        json!({ "path": "gone.part", "text": mine, "revision": old }),
    ] {
        let (error, why) = server.call("write_part", arguments);
        assert!(error && why.starts_with("not written"), "{why}");
    }
    assert_eq!(fs::read_to_string(&file).unwrap(), theirs);
    assert!(!dir.join("gone.part").exists());
    let new = revision(&server.call("read_part", json!({ "path": "plate.part" })).1);
    let (error, why) = server.call("write_part", json!({ "path": "plate.part", "text": mine, "revision": new }));
    assert!(!error, "{why}");
    assert_eq!(fs::read_to_string(&file).unwrap(), mine);
}

#[test]
fn every_example_of_the_guide_builds_in_one_piece() {
    let dir = folder("guide");
    let mut server = Server::start(&dir);
    let (_, guide) = server.call("language_guide", json!({}));
    let examples: Vec<&str> =
        guide.split("```part\n").skip(1).map(|block| block.split_once("```").unwrap().0).collect();
    assert_eq!(examples.len(), 3);
    for (i, text) in examples.iter().enumerate() {
        let path = format!("example{i}.part");
        let (error, report) = server.call("write_part", json!({ "path": path, "text": text }));
        assert!(!error && report.contains("build ok") && !report.contains("warning"), "{report}");
        assert!(!server.call("export_mesh", json!({ "path": path, "format": "3mf" })).0);
    }
}
