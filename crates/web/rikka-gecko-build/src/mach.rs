use std::path::Path;

use crate::error::{Error, Result, io};
use crate::toolchain::{Linkage, Toolchain, run};
use crate::work::Work;

const SOURCE_STAMP: &str = "sourcestamp.txt";

pub(crate) struct Mach<'a> {
    toolchain: &'a Toolchain,
    work: &'a Work,
    linkage: Linkage,
    build_date: String,
}

impl<'a> Mach<'a> {
    pub(crate) fn new(
        toolchain: &'a Toolchain,
        work: &'a Work,
        mozconfig: &Path,
        linkage: Linkage,
    ) -> Result<Mach<'a>> {
        let generated = [
            format!(". \"{}\"", utf8(mozconfig)?),
            format!(
                "ac_add_options --with-libclang-path={}",
                utf8(&toolchain.libclang)?
            ),
            format!(
                "ac_add_options --with-wasi-sysroot={}",
                utf8(&toolchain.wasi_sysroot)?
            ),
            String::new(),
        ]
        .join("\n");
        let path = work.mozconfig();
        std::fs::write(&path, generated).map_err(io("write", &path))?;
        Ok(Mach {
            toolchain,
            work,
            linkage,
            build_date: build_date(&work.firefox().join(SOURCE_STAMP))?,
        })
    }

    pub(crate) fn build(&self) -> Result<()> {
        self.run(&["build", "--keep-going"])
    }

    pub(crate) fn package(&self) -> Result<()> {
        self.run(&["package"])
    }

    fn run(&self, task: &[&str]) -> Result<()> {
        run(self
            .toolchain
            .command("python3", &self.work.home(), &self.work.temporary())
            .current_dir(self.work.firefox())
            .env("MOZCONFIG", self.work.mozconfig())
            .env("MOZ_OBJDIR", self.work.objdir())
            .env("MOZBUILD_STATE_PATH", self.work.state())
            .env("MOZ_BUILD_DATE", &self.build_date)
            .envs(self.toolchain.linkage(self.linkage))
            .arg("mach")
            .arg("--no-interactive")
            .args(task))
    }
}

fn build_date(stamp: &Path) -> Result<String> {
    let text = std::fs::read_to_string(stamp).map_err(io("read", stamp))?;
    text.lines()
        .next()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| Error::SourceStamp {
            path: stamp.to_owned(),
        })
}

fn utf8(path: &Path) -> Result<&str> {
    path.to_str().ok_or_else(|| Error::Path {
        path: path.to_owned(),
    })
}
