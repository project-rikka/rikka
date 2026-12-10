use std::path::PathBuf;
use std::process::ExitCode;

use rikka_symbols_scanner::{Error, Fill, Kind, Result};

enum Mode {
    Table(Kind),
    Symbolic { name: String, fill: Fill },
}

struct Task {
    job: Mode,
    listing: PathBuf,
    font: PathBuf,
    output: PathBuf,
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("rikka-symbols-scanner: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    let task = task(std::env::args().skip(1))?;
    let output_text = match task.job {
        Mode::Table(kind) => rikka_symbols_scanner::constants(kind, &task.listing, &task.font)?,
        Mode::Symbolic { name, fill } => {
            rikka_symbols_scanner::symbolic_icon(&task.listing, &task.font, &name, fill)?
        }
    };
    std::fs::write(&task.output, output_text).map_err(|source| Error::Write {
        path: task.output,
        source,
    })
}

fn task(args: impl Iterator<Item = String>) -> Result<Task> {
    let args: Vec<String> = args.collect();
    let fill = args.first().and_then(|mode| Fill::named(mode));
    let (job, listing, font, output) = match (fill, args.as_slice()) {
        (Some(fill), [_, listing, font, name, output]) => {
            let name = name.clone();
            (Mode::Symbolic { name, fill }, listing, font, output)
        }
        (Some(_), [mode, rest @ ..]) => {
            return Err(Error::Usage(format!(
                "{mode} expects 4 arguments, got {}",
                rest.len()
            )));
        }
        (None, [kind, listing, font, output]) => {
            let kind =
                Kind::named(kind).ok_or_else(|| Error::Usage(format!("unknown kind {kind:?}")))?;
            (Mode::Table(kind), listing, font, output)
        }
        _ => {
            return Err(Error::Usage(format!(
                "expected 4 arguments, got {}",
                args.len()
            )));
        }
    };
    Ok(Task {
        job,
        listing: listing.into(),
        font: font.into(),
        output: output.into(),
    })
}
