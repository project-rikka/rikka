/// The folders a program's configuration, the file named like the program with
/// `.config` behind, adds to where its own assemblies are looked for. They are
/// relative to the folder of the program.
#[must_use]
pub fn probed_folders(configuration: &str) -> Vec<String> {
    let text = configuration.trim_start_matches('\u{feff}');
    let Some(root) = rikka_xml::parse_lenient(text).filter(|root| root.name() == "configuration")
    else {
        return Vec::new();
    };
    root.children_named("windows")
        .flat_map(|windows| windows.children_named("assemblyBinding"))
        .flat_map(|binding| binding.children_named("probing"))
        .filter_map(|probing| probing.attribute("privatePath"))
        .flat_map(|paths| paths.split(';'))
        .map(|path| path.trim().to_owned())
        .filter(|path| !path.is_empty())
        .collect()
}
