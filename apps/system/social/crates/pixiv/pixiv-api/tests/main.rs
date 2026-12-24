mod addresses;
mod any_addresses;
mod novel_text;
mod parse;
mod requests;

fn data(name: &str) -> String {
    let path = std::path::PathBuf::from("tests/data").join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}
