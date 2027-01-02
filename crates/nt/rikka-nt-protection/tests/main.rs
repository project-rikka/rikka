use rikka_nt_protection::{Protection, Signer, Strength, Trust, Withheld};
use rikka_nt_signature::SigningLevel;

const LICENSING: u8 = 0x52;
const SERVICES: u8 = 0x61;
const ANTIMALWARE: u8 = 0x31;
const WINDOWS_LIGHT: u8 = 0x51;
const AUTHORITY: u8 = 0x41;

const MEMORY: u32 = 0x8 | 0x10 | 0x20;
const TERMINATE: u32 = 0x1;
const QUERY_LIMITED: u32 = 0x1000;

fn protection(byte: u8) -> Protection {
    Protection::from_byte(byte).expect("a protection")
}

#[test]
fn bytes_are_those_of_windows() {
    let licensing = Protection {
        strength: Strength::Full,
        signer: Signer::Windows,
    };
    assert_eq!(protection(LICENSING), licensing);
    for byte in [LICENSING, SERVICES, ANTIMALWARE, WINDOWS_LIGHT, AUTHORITY] {
        assert_eq!(protection(byte).to_byte(), byte);
    }
    for nothing in [0x00, 0x50, 0x01, 0x53, 0xf2] {
        assert_eq!(Protection::from_byte(nothing), None, "{nothing:#x}");
    }
}

#[test]
fn only_equal_or_higher_ones_get_all_rights() {
    let cases = [
        (LICENSING, None, false),
        (LICENSING, Some(LICENSING), true),
        (LICENSING, Some(SERVICES), false),
        (WINDOWS_LIGHT, Some(SERVICES), true),
        (WINDOWS_LIGHT, Some(LICENSING), true),
        (SERVICES, Some(LICENSING), false),
        (ANTIMALWARE, Some(AUTHORITY), false),
        (AUTHORITY, Some(SERVICES), true),
    ];
    for (target, asker, gets_all) in cases {
        let withheld = protection(target).withheld_from(asker.map(protection));
        let is_free = withheld == Withheld::default();
        assert_eq!(is_free, gets_all, "{target:#x} for {asker:x?}");
    }
}

#[test]
fn trust_has_to_reach_both_parts_of_a_label() {
    let label = Trust::from_parts([0x200, 0x1000]);
    for (byte, reaches) in [
        (WINDOWS_LIGHT, true),
        (LICENSING, true),
        (SERVICES, true),
        (ANTIMALWARE, false),
        (AUTHORITY, false),
    ] {
        let trust = protection(byte).trust();
        assert_eq!(trust.reaches(label), reaches, "{byte:#x}");
    }
    assert!(!Trust::default().reaches(label));
    assert!(
        !protection(WINDOWS_LIGHT)
            .trust()
            .reaches(protection(LICENSING).trust())
    );
}

#[test]
fn others_may_ask_about_a_process_but_not_touch_it() {
    for target in [LICENSING, SERVICES, ANTIMALWARE] {
        let withheld = protection(target).withheld_from(None).process;
        assert_eq!(withheld & MEMORY, MEMORY, "{target:#x}");
        assert_eq!(withheld & QUERY_LIMITED, 0, "{target:#x}");
    }
    let can_end = |target| protection(target).withheld_from(None).process & TERMINATE == 0;
    assert!(can_end(LICENSING));
    assert!(!can_end(SERVICES));
    assert!(!can_end(ANTIMALWARE));
}

#[test]
fn programs_of_the_core_are_trusted_most() {
    let services = protection(SERVICES);
    assert_eq!(services.level_of_program(), SigningLevel::WindowsCore);
    assert_eq!(services.level_of_libraries(), SigningLevel::Windows);
    assert_eq!(
        protection(LICENSING).level_of_program(),
        SigningLevel::Windows
    );
}
