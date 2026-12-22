use std::{env, fs, io::Cursor, path::Path, process::ExitCode};

const USAGE: &str = "usage: oxcad build <file.part> [--stl <file.stl>] [--3mf <file.3mf>]";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if let ["--help" | "-h" | "help"] = args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let Some((part, outputs)) = arguments(&args) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    match build(part, &outputs) {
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
    let text = fs::read_to_string(part).map_err(|e| format!("cannot read {part}: {e}"))?;
    // `--stl box.part` would replace a source by a mesh.
    if let Some((_, file)) = outputs.iter().find(|(_, f)| Path::new(f).extension().is_some_and(|e| e == "part")) {
        return Err(format!("cannot write {file}: this is the name of a part, not of a mesh"));
    }
    let document = oxcad_lang::load_with(&text, &oxcad_lang::files_beside(Path::new(part)))
        .map_err(|errors| errors.iter().map(|e| e.render(part, &text)).collect::<Vec<_>>().join("\n"))?;
    let build = oxcad_engine::build(&document).map_err(|e| e.render(part, &text))?;
    if build.shape.is_none() {
        return Err(format!("nothing to write: `{}` has no volume yet, an `extrude` makes one", document.name));
    }
    let mut report = build.report.to_string();
    for (format, file) in outputs {
        let mut bytes = Vec::new();
        match format {
            Format::Stl => oxcad_engine::write_stl(&build.mesh, &mut bytes),
            Format::ThreeMf => oxcad_engine::write_3mf(&build, Cursor::new(&mut bytes)),
        }
        .and_then(|()| fs::write(file, bytes))
        .map_err(|e| format!("cannot write {file}: {e}"))?;
        report += &format!("\nwritten: {file}");
    }
    Ok(report)
}
