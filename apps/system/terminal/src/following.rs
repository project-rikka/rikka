use rikka_app::prelude::*;
use rikka_terminal::Config;

const FOLLOW_KEY: &str = "rikka.terminal.config";

pub(crate) fn follow<S: State>(config: &Config, config_of: fn(&mut S) -> &mut Tracked<Config>) {
    let Some(changes) = config.changes() else {
        return;
    };
    stream_keyed(FOLLOW_KEY, changes, move |state: &mut S, announcement| {
        if !config_of(state).apply(&announcement) {
            skip_view();
            return;
        }
        motion::reshape();
    });
}
