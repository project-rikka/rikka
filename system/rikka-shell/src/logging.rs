use std::backtrace::Backtrace;
use std::io::Write as _;

const DEFAULT_FILTER: &str = "info,rikka_shell=debug,shell_=debug";

pub(crate) fn install() {
    rikka_log::install(DEFAULT_FILTER);
    std::panic::set_hook(Box::new(|panic| {
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("unnamed");
        let backtrace = Backtrace::force_capture();
        let _unread = writeln!(
            std::io::stderr(),
            "thread '{name}' {panic}\nstack backtrace:\n{backtrace}"
        );
    }));
}
