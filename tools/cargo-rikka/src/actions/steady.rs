use anyhow::Result;

use super::{Action, inside, owned};
use crate::toolchain::Toolchain;
use crate::tree::{Digest, File};

const SOURCE: &str = include_str!("steady.c");
const SOURCE_PATH: &str = "steady.c";

pub(crate) const LIBRARY: &str = "tools/steady.so";

pub(crate) fn library(toolchain: &Toolchain) -> Result<Action> {
    let mut action = Action::new(
        "build the steady source of randomness".to_owned(),
        vec![
            toolchain.bash.clone(),
            "-c".to_owned(),
            format!("mkdir -p tools && cc -shared -fPIC -O2 -o {LIBRARY} {SOURCE_PATH}"),
        ],
    );
    let source = SOURCE.as_bytes().to_vec();
    action.add_file(SOURCE_PATH, File::plain(Digest::of(&source)), source)?;
    action.environment = owned([("PATH", &toolchain.path)]);
    action.outputs = vec![LIBRARY.to_owned()];
    Ok(action)
}

impl Action {
    pub(crate) fn steady(mut self, library: File) -> Result<Self> {
        self.inputs.insert_file(LIBRARY, library)?;
        self.environment
            .push(("LD_PRELOAD".to_owned(), inside(LIBRARY)));
        Ok(self)
    }
}
