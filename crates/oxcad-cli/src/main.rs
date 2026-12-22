use std::{env, fs, process::ExitCode};

const USAGE: &str = "usage: oxcad build <file.part> --stl <file.stl>";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let (part, stl) = match args[..] {
        ["build", part, "--stl", stl] | ["build", "--stl", stl, part] => (part, stl),
        ["--help" | "-h" | "help"] => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match build(part, stl) {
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

fn build(part: &str, stl: &str) -> Result<String, String> {
    let text = fs::read_to_string(part).map_err(|e| format!("cannot read {part}: {e}"))?;
    let document = oxcad_lang::load(&text)
        .map_err(|errors| errors.iter().map(|e| e.render(part, &text)).collect::<Vec<_>>().join("\n"))?;
    let build = oxcad_engine::build(&document).map_err(|e| e.render(part, &text))?;
    let mut bytes = Vec::new();
    oxcad_engine::write_stl(&build.mesh, &mut bytes)
        .and_then(|()| fs::write(stl, bytes))
        .map_err(|e| format!("cannot write {stl}: {e}"))?;
    Ok(format!("{}\nwritten: {stl}", build.report))
}
