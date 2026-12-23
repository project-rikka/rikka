mod addresses;
mod danmaku;
mod ids;
mod live;
mod login;
mod parse;
mod play;
mod sign;

fn data(name: &str) -> serde_json::Value {
    let path =
        std::path::PathBuf::from("tests/data")
            .join(name);
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}
