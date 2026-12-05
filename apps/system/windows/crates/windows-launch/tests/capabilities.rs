use windows_launch::{Capabilities, Feature, Reason, Support};
use windows_runner::{Family, Version};

use crate::support::{DXVK_LOW_LATENCY, Fixture, NVAPI, PROTONFIXES, WINEWAYLAND};

const FULL: [&str; 4] = [WINEWAYLAND, NVAPI, PROTONFIXES, DXVK_LOW_LATENCY];

fn unavailable(reason: Reason) -> Support {
    Support::Unavailable(reason)
}

#[test]
fn families_offer_their_documented_switches() {
    let fixture = Fixture::new();
    let host = fixture.host();
    let cases: [(&str, [(Feature, Support); 7]); 6] = [
        (
            "GE-Proton11-16",
            [
                (Feature::WaylandDriver, Support::Available),
                (Feature::Nvapi, Support::Available),
                (Feature::DlssUpgrade, Support::Available),
                (Feature::Fsr4Upgrade, Support::Available),
                (Feature::XessUpgrade, Support::Available),
                (
                    Feature::ShaderAsync,
                    unavailable(Reason::NotInFamily(Family::GeProton)),
                ),
                (Feature::Protonfixes, Support::Available),
            ],
        ),
        (
            "dwproton-11.0-3",
            [
                (Feature::WaylandDriver, Support::Available),
                (Feature::Nvapi, Support::Available),
                (Feature::DlssUpgrade, Support::Available),
                (Feature::Fsr4Upgrade, Support::Available),
                (Feature::XessUpgrade, Support::Available),
                (Feature::ShaderAsync, Support::Available),
                (Feature::Protonfixes, Support::Available),
            ],
        ),
        (
            "proton-cachyos-11.0-20261101-slr",
            [
                (Feature::WaylandDriver, Support::Available),
                (Feature::Nvapi, Support::Available),
                (Feature::DlssUpgrade, Support::Available),
                (Feature::Fsr4Upgrade, Support::Available),
                (Feature::XessUpgrade, Support::Available),
                (
                    Feature::ShaderAsync,
                    unavailable(Reason::NotInFamily(Family::ProtonCachyOs)),
                ),
                (Feature::Protonfixes, Support::Available),
            ],
        ),
        (
            "proton-EM-11.0-2",
            [
                (Feature::WaylandDriver, Support::Available),
                (Feature::Nvapi, Support::Available),
                (
                    Feature::DlssUpgrade,
                    unavailable(Reason::NotInFamily(Family::ProtonEm)),
                ),
                (
                    Feature::Fsr4Upgrade,
                    unavailable(Reason::NotInFamily(Family::ProtonEm)),
                ),
                (
                    Feature::XessUpgrade,
                    unavailable(Reason::NotInFamily(Family::ProtonEm)),
                ),
                (
                    Feature::ShaderAsync,
                    unavailable(Reason::NotInFamily(Family::ProtonEm)),
                ),
                (Feature::Protonfixes, Support::Available),
            ],
        ),
        (
            "UMU-Proton-11.0-1",
            [
                (
                    Feature::WaylandDriver,
                    unavailable(Reason::NotInFamily(Family::UmuProton)),
                ),
                (Feature::Nvapi, Support::Available),
                (
                    Feature::DlssUpgrade,
                    unavailable(Reason::NotInFamily(Family::UmuProton)),
                ),
                (
                    Feature::Fsr4Upgrade,
                    unavailable(Reason::NotInFamily(Family::UmuProton)),
                ),
                (
                    Feature::XessUpgrade,
                    unavailable(Reason::NotInFamily(Family::UmuProton)),
                ),
                (
                    Feature::ShaderAsync,
                    unavailable(Reason::NotInFamily(Family::UmuProton)),
                ),
                (Feature::Protonfixes, Support::Available),
            ],
        ),
        (
            "custom-proton",
            [
                (Feature::WaylandDriver, unavailable(Reason::UnknownRunner)),
                (Feature::Nvapi, Support::Available),
                (Feature::DlssUpgrade, unavailable(Reason::UnknownRunner)),
                (Feature::Fsr4Upgrade, unavailable(Reason::UnknownRunner)),
                (Feature::XessUpgrade, unavailable(Reason::UnknownRunner)),
                (Feature::ShaderAsync, unavailable(Reason::UnknownRunner)),
                (Feature::Protonfixes, unavailable(Reason::UnknownRunner)),
            ],
        ),
    ];
    for (name, expected) in cases {
        let capabilities = Capabilities::inspect(&fixture.runner(name, &FULL), &host);
        for (feature, support) in expected {
            assert_eq!(
                capabilities.support(feature),
                &support,
                "{name} {feature:?}"
            );
        }
    }
}

#[test]
fn runner_files_gate_family_switches() {
    let fixture = Fixture::new();
    let host = fixture.host();
    let capabilities = Capabilities::inspect(&fixture.runner("GE-Proton11-16", &[]), &host);
    for (feature, missing) in [
        (Feature::WaylandDriver, WINEWAYLAND),
        (Feature::Nvapi, NVAPI),
        (Feature::DlssUpgrade, PROTONFIXES),
        (Feature::Protonfixes, PROTONFIXES),
    ] {
        assert_eq!(
            capabilities.support(feature),
            &unavailable(Reason::MissingFromRunner(missing)),
            "{feature:?}"
        );
    }
    assert_eq!(
        capabilities.support(Feature::Hdr),
        &unavailable(Reason::NoHdrOutput)
    );
    assert_eq!(
        capabilities.support(Feature::Gamescope),
        &unavailable(Reason::MissingTool("gamescope"))
    );
}

#[test]
fn outdated_runners_lose_family_switches() {
    let fixture = Fixture::new();
    let capabilities =
        Capabilities::inspect(&fixture.runner("GE-Proton9-27", &FULL), &fixture.host());
    assert_eq!(
        capabilities.support(Feature::WaylandDriver),
        &unavailable(Reason::OutdatedRunner {
            minimum: Version::new("10")
        })
    );
}

#[test]
fn gamescope_makes_hdr_reachable_without_wayland() {
    let fixture = Fixture::new();
    let host = fixture.host().with_gamescope(fixture.gamescope());
    let capabilities = Capabilities::inspect(&fixture.runner("UMU-Proton-11.0-1", &FULL), &host);
    assert!(capabilities.has(Feature::Gamescope));
    assert!(capabilities.has(Feature::Hdr));
}
