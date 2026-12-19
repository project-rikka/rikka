mod addresses;
mod novel_text;
mod parse;
mod requests;

fn data(name: &str) -> String {
    let path =
        std::path::PathBuf::from("apps/system/social/crates/pixiv/pixiv-api/tests/data").join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}
