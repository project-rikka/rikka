use rikka_switcheroo::{Gpu, GpuPreference, State};

fn gpu(name: &str, is_default: bool, is_discrete: bool, prime: Option<&str>) -> Gpu {
    Gpu {
        name: name.to_owned(),
        environment: prime
            .map(|value| vec![("DRI_PRIME".to_owned(), value.to_owned())])
            .unwrap_or_default(),
        is_default,
        is_discrete,
    }
}

#[test]
fn picks_the_gpu_other_desktops_offload_to() {
    let integrated = || gpu("Intel", true, false, Some("pci-0000_00_02_0"));
    let cases: [(&str, Vec<Gpu>, Option<&str>); 5] = [
        ("one GPU", vec![integrated()], None),
        (
            "a discrete GPU",
            vec![
                integrated(),
                gpu("NVIDIA", false, true, Some("pci-0000_01_00_0")),
            ],
            Some("NVIDIA"),
        ),
        (
            "a discrete GPU after another one",
            vec![
                integrated(),
                gpu("Matrox", false, false, Some("pci-0000_02_00_0")),
                gpu("AMD", false, true, Some("pci-0000_03_00_0")),
            ],
            Some("AMD"),
        ),
        (
            "no discrete GPU",
            vec![
                integrated(),
                gpu("Matrox", false, false, Some("pci-0000_02_00_0")),
            ],
            Some("Matrox"),
        ),
        (
            "a GPU without environment",
            vec![integrated(), gpu("NVIDIA", false, true, None)],
            None,
        ),
    ];
    for (case, gpus, expected) in cases {
        let state = State {
            has_dual_gpu: true,
            gpus,
        };
        let chosen = state.non_default().map(|gpu| gpu.name.as_str());
        assert_eq!(chosen, expected, "{case}");
        assert_eq!(state.offers_choice(), expected.is_some(), "{case}");
    }
}

#[test]
fn only_the_non_default_preference_changes_the_environment() {
    let mut state = State {
        has_dual_gpu: false,
        gpus: vec![
            gpu("Intel", true, false, Some("pci-0000_00_02_0")),
            gpu("NVIDIA", false, true, Some("pci-0000_01_00_0")),
        ],
    };
    let prime = [("DRI_PRIME".to_owned(), "pci-0000_01_00_0".to_owned())];
    assert_eq!(state.environment(GpuPreference::NonDefault), prime);
    assert!(state.environment(GpuPreference::Default).is_empty());
    assert!(!state.offers_choice(), "the daemon reports no dual GPU");

    state.has_dual_gpu = true;
    let preferred = GpuPreference::of(true);
    assert_eq!(preferred, GpuPreference::NonDefault);
    assert_eq!(
        state.gpu(preferred.other()).map(|gpu| gpu.name.as_str()),
        Some("Intel")
    );
}
