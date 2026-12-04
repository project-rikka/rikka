use rikka_text_catalog::{Catalog, CatalogConfig};

const SAMPLES: usize = 7;

fn main() {
    startup_bench::run("font catalog", SAMPLES, |sample| {
        let cache = tempfile::tempdir().expect("a scratch cache folder");
        let config = CatalogConfig::from_env().cache_dir(cache.path());
        let cold = sample.time("cold (no index)", || Catalog::load(&config));
        let report = cold.report();
        eprintln!(
            "{} faces, {} files scanned, {} problems",
            cold.faces().len(),
            report.scanned_files,
            report.problems.len()
        );
        drop(cold);
        let warm = sample.time("warm (index written by the cold load)", || {
            Catalog::load(&config)
        });
        assert_eq!(
            warm.report().scanned_files,
            0,
            "the warm load rescanned files"
        );
        eprintln!("warm discovery: {:?}", warm.report().discovery);
        drop(warm);
        sample.repeat("warm, median of 5 loads", 5, || Catalog::load(&config));
    });
}
