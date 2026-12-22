use std::{env, fs, path::Path, process::ExitCode};

const USAGE: &str =
    "usage: oxcad build <file.part> [--stl <file.stl>] [--3mf <file.3mf>]\n       oxcad check <file.part>";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if let ["--help" | "-h" | "help"] = args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["check", part] if !part.starts_with('-') => check(part),
        _ => match arguments(&args) {
            Some((part, outputs)) => build(part, &outputs),
            None => {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
        },
    };
    match result {
        Ok(report) => {
            println!("{report}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn read(part: &str) -> Result<String, String> {
    fs::read_to_string(part).map_err(|e| format!("cannot read {part}: {e}"))
}

/// The report or the errors; writes nothing.
fn check(part: &str) -> Result<String, String> {
    let text = read(part)?;
    let build = oxcad_cli::compile(Path::new(part), part, &text).map_err(oxcad_cli::Failure::message)?;
    Ok(build.report.to_string())
}

#[derive(Clone, Copy, PartialEq)]
enum Format {
    Stl,
    ThreeMf,
}

/// The part and the files to write: at least one, each format once.
fn arguments(args: &[String]) -> Option<(&str, Vec<(Format, &str)>)> {
    let mut args = args.iter().map(String::as_str);
    let (mut part, mut outputs) = (None, Vec::new());
    if args.next() != Some("build") {
        return None;
    }
    while let Some(arg) = args.next() {
        let format = match arg {
            "--stl" => Format::Stl,
            "--3mf" => Format::ThreeMf,
            _ if arg.starts_with('-') || part.is_some() => return None,
            _ => {
                part = Some(arg);
                continue;
            }
        };
        if outputs.iter().any(|(f, _)| *f == format) {
            return None;
        }
        outputs.push((format, args.next()?));
    }
    part.filter(|_| !outputs.is_empty()).map(|part| (part, outputs))
}

fn build(part: &str, outputs: &[(Format, &str)]) -> Result<String, String> {
    let text = read(part)?;
    // `--stl box.part` would replace a source by a mesh.
    if let Some((_, file)) = outputs.iter().find(|(_, f)| Path::new(f).extension().is_some_and(|e| e == "part")) {
        return Err(format!("cannot write {file}: this is the name of a part, not of a mesh"));
    }
    let build = oxcad_cli::compile(Path::new(part), part, &text).map_err(oxcad_cli::Failure::message)?;
    if build.shape.is_none() {
        let name = &build.report.part;
        return Err(format!("nothing to write: `{name}` has no volume yet, an `extrude` makes one"));
    }
    let mut report = build.report.to_string();
    for (format, file) in outputs {
        oxcad_cli::mesh_bytes(&build, *format == Format::ThreeMf)
            .and_then(|bytes| fs::write(file, bytes))
            .map_err(|e| format!("cannot write {file}: {e}"))?;
        report += &format!("\nwritten: {file}");
    }
    Ok(report)
}
