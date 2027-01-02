mod digest;
mod home;
mod modules;
mod stacks;
mod target;

use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Result, bail};
use clap::{Args, Parser, Subcommand};

use home::Home;

#[derive(Parser)]
#[command(
    about = "Try Windows programs on rikka-nt in homes of their own",
    after_help = "Build what it runs into one folder, and start it from there:\n  \
                  cargo rikka build --program rikka-nt-ring0 --out target/nt-lab/bin\n  \
                  cargo rikka build --release --program rikka-nt --program rikka-cli \
                  --program nt-lab --out target/nt-lab/bin",
    arg_required_else_help = true
)]
struct Lab {
    #[command(subcommand)]
    task: Task,
}

#[derive(Subcommand)]
enum Task {
    #[command(about = "make a home that has Windows and its runtimes, from the template `clean`")]
    New { home: String },
    #[command(about = "run a program, then tell what rikka-nt lacked")]
    Run {
        home: String,
        #[command(flatten)]
        detail: Detail,
        #[arg(
            long = "for",
            value_name = "SECONDS",
            help = "end everything after this long"
        )]
        limit: Option<u64>,
        #[arg(long, help = "folder the program starts in")]
        folder: Option<PathBuf>,
        #[arg(trailing_var_arg = true, required = true, allow_hyphen_values = true)]
        program: Vec<String>,
    },
    #[command(about = "install, remove or list as `rikka windows` does")]
    Windows {
        home: String,
        #[arg(trailing_var_arg = true, required = true, allow_hyphen_values = true)]
        arguments: Vec<String>,
    },
    #[command(about = "tell what rikka-nt lacked in the last session")]
    Digest { home: String },
    #[command(about = "print the log of the last session")]
    Log { home: String },
    #[command(about = "print where the threads of running programs are")]
    Stacks {
        home: String,
        #[arg(help = "only programs whose name contains this")]
        program: Option<String>,
        #[arg(long, default_value_t = 48)]
        depth: usize,
    },
    #[command(about = "end all programs of a home")]
    Stop { home: String },
}

#[derive(Args)]
struct Detail {
    #[arg(long, help = "log every system call")]
    calls: bool,
    #[arg(
        long,
        value_name = "FILTER",
        help = "what else to log, as RUST_LOG has it"
    )]
    log: Option<String>,
}

impl Detail {
    fn filter(&self) -> String {
        const USUAL: &str = "warn,rikka_nt_graphics=info";
        const CALLS: &str = "rikka_nt::calls=trace";
        let mut filter = USUAL.to_owned();
        for more in [self.calls.then_some(CALLS), self.log.as_deref()]
            .into_iter()
            .flatten()
        {
            filter.push(',');
            filter.push_str(more);
        }
        filter
    }
}

fn main() -> Result<()> {
    unsafe { libc::signal(libc::SIGPIPE, libc::SIG_DFL) };
    match Lab::parse().task {
        Task::New { home } => Home::create(&home),
        Task::Run {
            home,
            detail,
            limit,
            folder,
            program,
        } => {
            let home = Home::open(&home)?;
            let limit = limit.map(Duration::from_secs);
            let end = home.run(&program, folder.as_deref(), &detail.filter(), limit)?;
            println!("{end}");
            digest::print(&home.log()?);
            Ok(())
        }
        Task::Windows { home, arguments } => {
            let home = Home::open(&home)?;
            home.forget_ended_program_log()?;
            let status = home.windows(&arguments)?.status()?;
            if !status.success() {
                bail!("rikka windows ended with {status}");
            }
            Ok(())
        }
        Task::Digest { home } => {
            digest::print(&Home::open(&home)?.log()?);
            Ok(())
        }
        Task::Log { home } => {
            print!("{}", Home::open(&home)?.log()?);
            Ok(())
        }
        Task::Stacks {
            home,
            program,
            depth,
        } => stacks::print(&Home::open(&home)?, program.as_deref(), depth),
        Task::Stop { home } => Home::open(&home)?.stop(),
    }
}
