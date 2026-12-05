use rikka_net::{Checksum, ChecksumAlgorithm};
use windows_runner::{Family, Verification, Version};

use crate::support::{Response, Scratch, Server, catalog, fixture, listing, write_tool};

const GE_PAGE: &str = "/repos/GloriousEggroll/proton-ge-custom/releases?per_page=30&page=1";

fn checksum_file(server: &Server, path: &str, algorithm: ChecksumAlgorithm) -> Verification {
    Verification::ChecksumFile {
        url: server.url(path),
        algorithm,
    }
}

#[test]
fn listing_picks_x86_64_archive_and_its_checksum() {
    let server = Server::start();
    server.serve(GE_PAGE, Response::ok(fixture("github-ge.json", &server)));

    let page = catalog(&server)
        .releases(Family::GeProton, 1)
        .expect("listing loads");

    let [current, old] = page.releases.as_slice() else {
        panic!("two releases expected, got {:?}", page.releases);
    };
    assert_eq!(current.tag, "GE-Proton11-16");
    assert_eq!(current.version, Version::new("11-16"));
    assert_eq!(current.asset.name, "GE-Proton11-16-x86_64.tar.gz");
    assert_eq!(
        current.verification,
        checksum_file(
            &server,
            "/download/GE-Proton11-16/GE-Proton11-16-x86_64.sha512sum",
            ChecksumAlgorithm::Sha512
        )
    );
    assert_eq!(old.asset.name, "GE-Proton10-4.tar.gz");
    assert_eq!(page.next, None);
}

#[test]
fn families_follow_their_forge_conventions() {
    let server = Server::start();
    server.serve(
        "/repos/CachyOS/proton-cachyos/releases?per_page=30&page=1",
        Response::ok(fixture("github-cachyos.json", &server)),
    );
    server.serve(
        "/api/v1/repos/dawn-winery/dwproton/releases?limit=30&page=1",
        Response::ok(fixture("forgejo-dwproton.json", &server)),
    );
    server.serve(
        "/repos/BananaWorks07/Proton/releases?per_page=30&page=1",
        Response::ok(fixture("github-em.json", &server)),
    );
    let catalog = catalog(&server);

    let cases = [
        (
            Family::ProtonCachyOs,
            "proton-cachyos-11.0-20261015-slr-x86_64.tar.xz",
            "11.0-20261015-slr",
            false,
            checksum_file(
                &server,
                "/download/cachyos-11.0-20261015-slr/proton-cachyos-11.0-20261015-slr-x86_64.sha512sum",
                ChecksumAlgorithm::Sha512,
            ),
        ),
        (
            Family::DwProton,
            "dwproton-11.0-18-x86_64.tar.xz",
            "11.0-18",
            false,
            checksum_file(
                &server,
                "/download/dwproton-11.0-18/dwproton-11.0-18-x86_64.sha512sum",
                ChecksumAlgorithm::Sha512,
            ),
        ),
        (
            Family::ProtonEm,
            "proton-EM-10.0-37-HDR.tar.xz",
            "10.0-37-HDR",
            false,
            checksum_file(
                &server,
                "/download/EM-10.0-37-HDR/proton-EM-10.0-37-HDR.sha256sum",
                ChecksumAlgorithm::Sha256,
            ),
        ),
    ];

    for (family, asset, version, prerelease, verification) in cases {
        let page = catalog.releases(family, 1).expect("listing loads");
        let newest = page.releases.first().expect("a release");
        assert_eq!(newest.asset.name, asset, "{family:?}");
        assert_eq!(newest.version, Version::new(version), "{family:?}");
        assert_eq!(newest.prerelease, prerelease, "{family:?}");
        assert_eq!(newest.verification, verification, "{family:?}");
    }
    let em = catalog
        .releases(Family::ProtonEm, 1)
        .expect("listing loads");
    assert!(em.releases[1].prerelease);
    let cachyos = catalog
        .releases(Family::ProtonCachyOs, 1)
        .expect("listing loads");
    assert_eq!(cachyos.releases.len(), 1, "nightlies have no runtime build");
}

#[test]
fn verification_falls_back_to_digest_then_unverified() {
    let server = Server::start();
    let digest = "a".repeat(64);
    let with_digest = listing(
        server.origin(),
        "UMU-Proton-10.0-4",
        &[("UMU-Proton-10.0-4.tar.gz", Some(format!("sha256:{digest}")))],
    );
    let without = listing(
        server.origin(),
        "UMU-Proton-9.0-4e",
        &[("UMU-Proton-9.0-4e.tar.gz", None)],
    );
    let path = "/repos/Open-Wine-Components/umu-proton/releases?per_page=30&page=1";
    let catalog = catalog(&server);

    server.serve(path, Response::ok(with_digest));
    let digested = catalog
        .releases(Family::UmuProton, 1)
        .expect("listing loads");
    server.serve(path, Response::ok(without));
    let bare = catalog
        .releases(Family::UmuProton, 1)
        .expect("listing loads");

    assert_eq!(
        digested.releases[0].verification,
        Verification::Digest(Checksum::sha256(&digest).expect("valid digest"))
    );
    assert_eq!(bare.releases[0].verification, Verification::Unverified);
}

#[test]
fn pagination_follows_link_header() {
    let server = Server::start();
    let next = format!(
        "<{}/repos/GloriousEggroll/proton-ge-custom/releases?per_page=30&page=2>; rel=\"next\"",
        server.origin()
    );
    server.serve(
        GE_PAGE,
        Response::ok(fixture("github-ge.json", &server)).with_header("Link", &next),
    );
    server.serve(
        "/repos/GloriousEggroll/proton-ge-custom/releases?per_page=30&page=2",
        Response::ok("[]"),
    );
    let catalog = catalog(&server);

    assert_eq!(
        catalog.releases(Family::GeProton, 1).expect("page 1").next,
        Some(2)
    );
    let second = catalog.releases(Family::GeProton, 2).expect("page 2");
    assert!(second.releases.is_empty());
    assert_eq!(second.next, None);
}

#[test]
fn updates_report_newer_stable_releases() {
    let server = Server::start();
    server.serve(GE_PAGE, Response::ok(fixture("github-ge.json", &server)));
    let scratch = Scratch::new();
    let root = scratch.runners.root();
    write_tool(
        &root.join("GE-Proton10-4"),
        Some("GE-Proton10-4"),
        1_628_350,
    );
    write_tool(&root.join("Proton 9.0"), None, 1_628_350);

    let outdated = scratch.runners.list().expect("store lists").runners;
    let checks = catalog(&server).updates(&outdated);

    let [check] = checks.as_slice() else {
        panic!("one family expected, got {checks:?}");
    };
    assert_eq!(check.family, Family::GeProton);
    assert_eq!(check.installed, Version::new("10-4"));
    let update = check.update.as_ref().expect("check succeeds");
    assert_eq!(
        update.as_ref().map(|release| release.tag.as_str()),
        Some("GE-Proton11-16")
    );

    write_tool(
        &root.join("GE-Proton11-16-x86_64"),
        Some("GE-Proton11-16"),
        4_183_110,
    );
    let current = scratch.runners.list().expect("store lists").runners;
    let checks = catalog(&server).updates(&current);
    assert!(matches!(checks[0].update, Ok(None)));
}
