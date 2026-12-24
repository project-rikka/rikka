use discord_markdown::{parse, parse_line};
use rikka_test_property::Property;

const PIECES: [&str; 30] = [
    "word",
    " ",
    "\n",
    "# ",
    "-# ",
    "- ",
    "1. ",
    "> ",
    ">>> ",
    "```",
    "```ansi\n",
    "\x1b[1;31m",
    "`",
    "``",
    "**",
    "*",
    "__",
    "_",
    "~~",
    "||",
    "[a](http://b)",
    "](",
    "<@1234567890>",
    "<:name:1234567890>",
    "<t:1700000000:R>",
    "http://x.y/(z)",
    "\\",
    "@everyone",
    "日本",
    "👩‍👧",
];

#[test]
fn any_message_parses() {
    Property::new().cases(2048).check(
        |source| source.text_of(&PIECES, 0..=24),
        |message| {
            let _ = parse(&message);
            let _ = parse_line(&message);
        },
    );
}
