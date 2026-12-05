use windows_deps::{
    Catalog, Category, Defect, Dependency, Download, Error, Executable, RunInstaller, Step,
};

const MOVING_HOSTS: [&str; 3] = ["aka.ms", "go.microsoft.com", "fwlink"];

const DOWNLOAD: Download = Download {
    url: "https://example.org/setup.exe",
    sha256: "0000000000000000000000000000000000000000000000000000000000000000",
    size: 1,
    file_name: "setup.exe",
};

const fn dependency(
    id: &'static str,
    requires: &'static [&'static str],
    steps: &'static [Step],
) -> Dependency {
    Dependency {
        id,
        name: id,
        category: Category::Other,
        version: "1",
        requires,
        conflicts: &[],
        steps,
    }
}

fn steps(dependency: &Dependency) -> Vec<&'static Step> {
    dependency
        .steps
        .iter()
        .flat_map(|step| match step {
            Step::AsWindows { steps, .. } => steps.iter().collect(),
            step => vec![step],
        })
        .collect()
}

#[test]
fn standard_catalog_is_valid() {
    Catalog::standard()
        .validate()
        .expect("standard catalog is valid");
}

#[test]
fn standard_downloads_are_pinned_https() {
    for dependency in Catalog::standard().dependencies() {
        for step in steps(dependency) {
            if let Step::Download(download) = step {
                assert!(download.url.starts_with("https://"), "{}", download.url);
                assert!(
                    MOVING_HOSTS.iter().all(|host| !download.url.contains(host)),
                    "{}",
                    download.url
                );
                assert_eq!(download.sha256.len(), 64, "{}", download.url);
                assert!(
                    download
                        .sha256
                        .bytes()
                        .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
                );
                assert!(download.size > 0, "{}", download.url);
            }
        }
    }
}

#[test]
fn standard_catalog_offers_requested_dependencies() {
    let catalog = Catalog::standard();
    for id in [
        "vcrun2005",
        "vcrun2008",
        "vcrun2010",
        "vcrun2012",
        "vcrun2013",
        "vcrun2022",
        "dotnet48",
        "dotnetdesktop6",
        "dotnetdesktop8",
        "dotnetdesktop9",
        "dotnetdesktop10",
        "corefonts",
        "cjkfonts",
        "xact",
        "d3dcompiler_47",
        "webview2",
        "physx",
        "openal",
    ] {
        assert!(catalog.get(id).is_some(), "{id} is missing");
    }
    let framework = catalog.get("dotnet48").expect("dotnet48");
    assert!(framework.steps.contains(&Step::RemoveWineMono));
    assert_eq!(framework.requires, ["dotnet40"]);
    for id in ["vcrun2005", "vcrun2013", "vcrun2022", "dotnetdesktop8"] {
        let downloads = steps(catalog.get(id).expect("entry"))
            .into_iter()
            .filter(|step| matches!(step, Step::Download(_)))
            .count();
        assert_eq!(downloads, 2, "{id} ships x86 and x64");
    }
}

#[test]
fn invalid_catalogs_are_rejected() {
    static DUPLICATE: [Dependency; 2] = [dependency("a", &[], &[]), dependency("a", &[], &[])];
    static UNKNOWN: [Dependency; 1] = [dependency("a", &["b"], &[])];
    static CHECKSUM: [Dependency; 1] = [dependency(
        "a",
        &[],
        &[Step::Download(Download {
            sha256: "ABC",
            ..DOWNLOAD
        })],
    )];
    static UNDOWNLOADED: [Dependency; 1] = [dependency(
        "a",
        &[],
        &[Step::RunInstaller(RunInstaller {
            program: Executable::Downloaded("setup.exe"),
            arguments: &[],
            success: &[0],
            dll_overrides: &[],
        })],
    )];
    static FONTLESS: [Dependency; 1] = [dependency("a", &[], &[Step::RegisterFonts])];
    let cases: [(&'static [Dependency], Defect); 5] = [
        (&DUPLICATE, Defect::DuplicateId),
        (&UNKNOWN, Defect::UnknownReference("b")),
        (&CHECKSUM, Defect::InvalidChecksum("ABC")),
        (&UNDOWNLOADED, Defect::NotDownloaded("setup.exe")),
        (&FONTLESS, Defect::NoFonts),
    ];
    for (dependencies, expected) in cases {
        match Catalog::new(dependencies) {
            Err(Error::InvalidCatalog { defect, .. }) => assert_eq!(defect, expected),
            other => panic!("expected {expected:?}, got {other:?}"),
        }
    }
}

#[test]
fn requirement_cycles_are_rejected() {
    static CYCLE: [Dependency; 2] = [dependency("a", &["b"], &[]), dependency("b", &["a"], &[])];
    assert!(matches!(Catalog::new(&CYCLE), Err(Error::Cycle(_))));
}
