use rikka_nix_edit::Set;

use crate::answers::Answers;

pub(crate) fn body(answers: &Answers) -> Set {
    let set = Set::new()
        .bind("networking.hostName", &answers.hostname)
        .bind("time.timeZone", &answers.timezone)
        .bind("i18n.defaultLocale", answers.locale.name);
    let set = match answers.english_messages && !answers.locale.english {
        true => set.bind("i18n.extraLocaleSettings.LC_MESSAGES", "en_US.UTF-8"),
        false => set,
    };
    answers.keyboard.startup().bind(set)
}
