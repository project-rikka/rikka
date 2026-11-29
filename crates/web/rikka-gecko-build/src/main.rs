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
use toolchain::{Linkage, Toolchain};
use work::Work;

const PACKAGE: &str = "dist/rikka-gecko";

struct Request {
    source: PathBuf,
    engine: PathBuf,
    toolchain: PathBuf,
    out: PathBuf,
    linkage: Linkage,
}

impl Request {
    fn parse(arguments: impl IntoIterator<Item = OsString>) -> Result<Request> {
        let mut source = None;
        let mut engine = None;
        let mut toolchain = None;
        let mut out = None;
        let mut linkage = None;
        let mut arguments = arguments.into_iter();
        while let Some(flag) = arguments.next() {
            let value = arguments.next().ok_or(Error::Usage)?;
            let slot = match flag.to_str() {
                Some("--source") => &mut source,
                Some("--engine") => &mut engine,
                Some("--toolchain") => &mut toolchain,
                Some("--out") => &mut out,
                Some("--linkage") => {
                    linkage = Some(
                        value
                            .to_str()
                            .and_then(Linkage::parse)
                            .ok_or(Error::Usage)?,
                    );
                    continue;
                }
                _ => return Err(Error::Usage),
            };
            *slot = Some(absolute(Path::new(&value))?);
        }
        match (source, engine, toolchain, out, linkage) {
            (Some(source), Some(engine), Some(toolchain), Some(out), Some(linkage)) => {
                Ok(Request {
                    source,
                    engine,
                    toolchain,
                    out,
                    linkage,
                })
            }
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
    let mach = Mach::new(
        &toolchain,
        &work,
        &request.engine.join("mozconfig"),
        request.linkage,
    )?;
    mach.run("build")?;
    mach.run("package")?;
    copy::copy_tree(&work.objdir().join(PACKAGE), &request.out)
}

fn absolute(path: &Path) -> Result<PathBuf> {
    std::path::absolute(path).map_err(io("resolve", path))
}
