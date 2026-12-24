mod input;
mod sandbox;
mod session;

use clap::Args;

pub(crate) use sandbox::sandboxed;
pub(crate) use session::session;

#[derive(Args)]
pub(crate) struct Play {
    #[arg(long, default_value_t = 60, help = "how long to play")]
    seconds: u64,
    #[arg(long, help = "play what an earlier run with this seed played")]
    seed: Option<u32>,
}

impl Play {
    fn seed(&self) -> u32 {
        self.seed.unwrap_or_else(rand::random)
    }
}
