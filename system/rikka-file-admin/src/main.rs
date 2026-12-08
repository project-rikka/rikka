mod error;
mod root;
mod serve;
mod session;
mod sessions;

use std::process::ExitCode;

use rikka_file_admin_protocol::SERVICE;

fn main() -> ExitCode {
    rikka_log::install("warn");
    if !rustix::process::geteuid().is_root() {
        eprintln!("rikka-file-admin must run as root; systemd activates it for {SERVICE}");
        return ExitCode::FAILURE;
    }

    match async_io::block_on(serve::run()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
