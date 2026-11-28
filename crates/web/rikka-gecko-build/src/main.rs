mod copy;
mod error;
mod mach;
mod source;
mod toolchain;
mod work;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use error::{Error, Result, io};
use mach::Mach;
use toolchain::Toolchain;
use work::Work;

const PACKAGE: &str = "dist/rikka-gecko";

struct Request {
    source: PathBuf,
    engine: PathBuf,
    toolchain: PathBuf,
    out: PathBuf,
}

impl Request {
    fn parse(arguments: impl IntoIterator<Item = OsString>) -> Result<Request> {
        let mut source = None;
        let mut engine = None;
        let mut toolchain = None;
        let mut out = None;
        let mut arguments = arguments.into_iter();
        while let Some(flag) = arguments.next() {
            let slot = match flag.to_str() {
                Some("--source") => &mut source,
                Some("--engine") => &mut engine,
                Some("--toolchain") => &mut toolchain,
                Some("--out") => &mut out,
                _ => return Err(Error::Usage),
            };
            let value = arguments.next().ok_or(Error::Usage)?;
            *slot = Some(absolute(Path::new(&value))?);
        }
        match (source, engine, toolchain, out) {
            (Some(source), Some(engine), Some(toolchain), Some(out)) => Ok(Request {
                source,
                engine,
                toolchain,
                out,
            }),
            _ => Err(Error::Usage),
        }
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("rikka-gecko-build: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    let request = Request::parse(std::env::args_os().skip(1))?;
    let toolchain = Toolchain::read(&request.toolchain)?;
    let work = Work::new()?;
    source::unpack(&toolchain, &work, &request.source)?;
    source::patch(&toolchain, &work, &request.engine.join("patches"))?;
    source::add_project(&work, &request.engine.join("rikka"))?;
    let mach = Mach::new(&toolchain, &work, &request.engine.join("mozconfig"))?;
    mach.run("build")?;
    mach.run("package")?;
    copy::copy_tree(&work.objdir().join(PACKAGE), &request.out)
}

fn absolute(path: &Path) -> Result<PathBuf> {
    std::path::absolute(path).map_err(io("resolve", path))
}
