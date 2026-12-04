use rikka_icons::Icons;
use rikka_xdg::Catalog;

const SAMPLES: usize = 9;
const SIZE: u32 = 48;
const DEFAULT_THEMES: [&str; 2] = ["Adwaita", "hicolor"];

fn main() {
    let themes: Vec<String> = match std::env::args().skip(1).collect::<Vec<_>>() {
        named if named.is_empty() => DEFAULT_THEMES.map(str::to_owned).to_vec(),
        named => named,
    };
    startup_bench::run("icon themes", SAMPLES, |sample| {
        let names: Vec<String> = Catalog::read()
            .entries()
            .iter()
            .filter_map(|entry| entry.icon.clone())
            .collect();
        let first = names
            .first()
            .cloned()
            .unwrap_or_else(|| "folder".to_owned());
        let lookups = |icons: &Icons| {
            names
                .iter()
                .filter(|name| icons.lookup(name, SIZE, 1).is_some())
                .count()
        };
        for theme in &themes {
            let mut icons = sample.time(format!("{theme}: Icons::new"), || Icons::new(theme));
            sample.time(format!("{theme}: first lookup (cold)"), || {
                icons.lookup(&first, SIZE, 1)
            });
            sample.time(
                format!("{theme}: {} app icons, first pass", names.len()),
                || lookups(&icons),
            );
            sample.time(format!("{theme}: app icons, cached pass"), || {
                lookups(&icons)
            });
            sample.time(format!("{theme}: rescan, then app icons"), || {
                icons.clear_cache();
                lookups(&icons)
            });
        }
    });
}
