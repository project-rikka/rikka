use rikka_gpu_drivers::{Adapter, AdapterKind, PciAddress, Reason, Refusal, Selection, choose};

const INTEL: usize = 0;
const NVIDIA: usize = 1;
const LLVMPIPE: usize = 2;

type Setting = (&'static str, &'static str);
type Case = (&'static [Setting], Option<usize>, Option<usize>);

fn hybrid_laptop(presenting: Option<usize>) -> Vec<Adapter> {
    let adapter = |vendor, device, kind, pci| Adapter {
        vendor,
        device,
        kind,
        pci,
        presents: false,
    };
    let mut adapters = vec![
        adapter(
            0x8086,
            0x46a6,
            AdapterKind::Integrated,
            Some(PciAddress {
                domain: 0,
                bus: 0,
                device: 2,
                function: 0,
            }),
        ),
        adapter(
            0x10de,
            0x28e0,
            AdapterKind::Discrete,
            Some(PciAddress {
                domain: 0,
                bus: 1,
                device: 0,
                function: 0,
            }),
        ),
        adapter(0x10005, 0, AdapterKind::Cpu, None),
    ];
    if let Some(index) = presenting {
        adapters[index].presents = true;
    }
    adapters
}

fn selection(settings: &[(&str, &str)]) -> Selection {
    Selection::from_lookup(|name| {
        settings
            .iter()
            .find(|(setting, _)| *setting == name)
            .map(|(_, value)| (*value).to_owned())
    })
}

#[test]
fn chooses_the_device_each_setting_names() {
    let cases: &[Case] = &[
        (&[], Some(INTEL), Some(INTEL)),
        (&[], None, Some(NVIDIA)),
        (&[("DRI_PRIME", "1")], Some(INTEL), Some(NVIDIA)),
        (&[("DRI_PRIME", "1")], Some(NVIDIA), Some(INTEL)),
        (&[("DRI_PRIME", "0")], Some(INTEL), Some(INTEL)),
        (&[("DRI_PRIME", "2")], Some(INTEL), Some(INTEL)),
        (&[("DRI_PRIME", "2!")], Some(INTEL), None),
        (
            &[("DRI_PRIME", "pci-0000_01_00_0")],
            Some(INTEL),
            Some(NVIDIA),
        ),
        (&[("DRI_PRIME", "pci-0000_00_02_0")], None, Some(INTEL)),
        (&[("DRI_PRIME", "pci-0000_07_00_0!")], Some(INTEL), None),
        (&[("DRI_PRIME", "10de:28e0")], Some(INTEL), Some(NVIDIA)),
        (&[("DRI_PRIME", "10005:0")], Some(INTEL), Some(LLVMPIPE)),
        (&[("DRI_PRIME", "discrete")], Some(INTEL), Some(INTEL)),
        (
            &[("MESA_VK_DEVICE_SELECT", "10de:28e0")],
            Some(INTEL),
            Some(NVIDIA),
        ),
        (
            &[("MESA_VK_DEVICE_SELECT", "8086:46a6"), ("DRI_PRIME", "1")],
            Some(INTEL),
            Some(INTEL),
        ),
        (
            &[("MESA_VK_DEVICE_SELECT_FORCE_DEFAULT_DEVICE", "1")],
            None,
            Some(NVIDIA),
        ),
        (
            &[("__VK_LAYER_NV_optimus", "NVIDIA_only")],
            Some(INTEL),
            Some(NVIDIA),
        ),
        (
            &[("__VK_LAYER_NV_optimus", "non_NVIDIA_only")],
            None,
            Some(INTEL),
        ),
        (
            &[
                ("__VK_LAYER_NV_optimus", "NVIDIA_only"),
                ("DRI_PRIME", "8086:46a6!"),
            ],
            Some(INTEL),
            None,
        ),
    ];
    for (settings, presenting, expected) in cases {
        let chosen = choose(&hybrid_laptop(*presenting), &selection(settings));
        assert_eq!(
            chosen.as_ref().ok().map(|chosen| chosen.index),
            *expected,
            "{settings:?} with the compositor on {presenting:?} gave {chosen:?}"
        );
    }
}

#[test]
fn explains_the_choice() {
    let adapters = hybrid_laptop(Some(INTEL));
    assert_eq!(
        choose(&adapters, &Selection::default()).map(|chosen| chosen.reason),
        Ok(Reason::Presenting)
    );
    assert_eq!(
        choose(&adapters, &selection(&[("DRI_PRIME", "1")])).map(|chosen| chosen.reason),
        Ok(Reason::Selected("DRI_PRIME=1".to_owned()))
    );
    assert_eq!(
        choose(&adapters, &selection(&[("DRI_PRIME", "3")])).map(|chosen| chosen.reason),
        Ok(Reason::Unmatched("DRI_PRIME=3".to_owned()))
    );
    assert_eq!(
        choose(&adapters, &selection(&[("DRI_PRIME", "3!")])),
        Err(Refusal::Unmatched("DRI_PRIME=3!".to_owned()))
    );
    assert_eq!(choose(&[], &Selection::default()), Err(Refusal::NoAdapter));
}
