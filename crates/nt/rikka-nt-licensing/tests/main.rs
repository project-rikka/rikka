use std::fs;

use rikka_nt_abi::Guid;
use rikka_nt_licensing::{Kind, LicenseFile, Refusal, Standing, Store, Value};
use tempfile::TempDir;

const OFFICE: Guid = Guid::new("0ff1ce15-a989-479d-af46-f275c6370663");
const OTHER: Guid = Guid::new("55c92734-d682-4d71-983e-d6ec3f16059f");
const STARTING: Guid = Guid::new("d7279dd0-e175-49fe-a623-8fc2fc00afc4");
const SUBSCRIBED: Guid = Guid::new("537ea5b5-7d50-4876-bd38-a53a77caca32");
const STARTING_LICENSE: Guid = Guid::new("b010417e-6c9c-4c7e-84d6-af5ed11bc48e");
const STARTING_POLICIES: Guid = Guid::new("4ff34008-cee3-1b24-ba4b-823b1f88a1f4");
const SUBSCRIBED_LICENSE: Guid = Guid::new("0bb4a687-9508-4b58-8203-80de94cb05f9");

fn product(id: Guid, product: Guid, edition: &str, channel: &str) -> String {
    format!(
        r##"<?xml version="1.0" encoding="utf-8"?><rg:licenseGroup xmlns:rg="urn:g">
<r:license xmlns:r="urn:r" xmlns:sl="urn:sl" xmlns:tm="urn:tm" licenseId="{{{id}}}">
<r:grant><sl:productPolicies><sl:priority>151</sl:priority>
<sl:policyInt name="office-DisplayEULA">0</sl:policyInt></sl:productPolicies></r:grant>
<r:otherInfo><tm:infoTables><tm:infoList tag="#global">
<tm:infoStr name="applicationId">{{{OFFICE}}}</tm:infoStr>
<tm:infoStr name="productSkuId">{{{product}}}</tm:infoStr>
<tm:infoStr name="productName">Office 16, {edition} edition</tm:infoStr>
<tm:infoStr name="UXDifferentiator">{channel}</tm:infoStr>
<tm:infoStr name="Family">{edition}</tm:infoStr>
<tm:infoStr name="EnableNotificationMode">1</tm:infoStr>
</tm:infoList></tm:infoTables></r:otherInfo></r:license></rg:licenseGroup>"##
    )
}

fn policies(id: Guid, edition: &str) -> String {
    format!(
        r#"<r:license xmlns:r="urn:r" xmlns:sl="urn:sl" xmlns:tm="urn:tm" licenseId="{{{id}}}">
<r:grant><sl:appId><sl:guid>{{{OFFICE}}}</sl:guid></sl:appId>
<tm:application><editionId value="{edition}"/></tm:application>
<sl:productPolicies><sl:priority>200</sl:priority>
<sl:policyInt name="office-DisplayEULA">1</sl:policyInt>
<sl:policyStr name="office-LicenseType">Grace</sl:policyStr>
<sl:policyBin name="office-Key">AQ
ID</sl:policyBin></sl:productPolicies></r:grant></r:license>"#
    )
}

fn in_utf16(text: &str) -> Vec<u8> {
    let units = [0xfeff].into_iter().chain(text.encode_utf16());
    units.flat_map(u16::to_le_bytes).collect()
}

struct Installed {
    folder: TempDir,
    files: [Guid; 3],
}

impl Installed {
    fn new() -> Self {
        let folder = TempDir::new().unwrap();
        let at = folder.path().join("licenses");
        let texts = [
            product(STARTING_LICENSE, STARTING, "Home_Grace", "RETAIL(Grace)"),
            policies(STARTING_POLICIES, "Home_Grace"),
            product(SUBSCRIBED_LICENSE, SUBSCRIBED, "Home_Paid", "TIMEBASED_SUB"),
        ];
        let files = texts.map(|text| Store::install(&at, text.as_bytes()).unwrap());
        Self { folder, files }
    }

    fn store(&self) -> Store {
        Store::open(&self.folder.path().join("licenses")).unwrap()
    }
}

fn sorted(mut ids: Vec<Guid>) -> Vec<[u8; 16]> {
    ids.sort_by_key(|id| id.0);
    ids.into_iter().map(|id| id.0).collect()
}

#[test]
fn nothing_is_licensed() {
    let store = Installed::new().store();
    let cases = [
        (STARTING, Standing::NotActivated),
        (SUBSCRIBED, Standing::Unlicensed),
        (OTHER, Standing::Unlicensed),
    ];
    for (product, standing) in cases {
        assert_eq!(store.standing(product), standing, "{product}");
    }
}

#[test]
fn identifiers_lead_to_others() {
    let installed = Installed::new();
    let store = installed.store();
    let [starting, policies, subscribed] = installed.files;
    let cases = [
        (Kind::Application, None, Kind::Application, vec![OFFICE]),
        (
            Kind::Application,
            Some(OFFICE),
            Kind::Product,
            vec![STARTING, SUBSCRIBED],
        ),
        (
            Kind::Product,
            Some(STARTING),
            Kind::File,
            vec![starting, policies],
        ),
        (
            Kind::Product,
            Some(SUBSCRIBED),
            Kind::License,
            vec![SUBSCRIBED_LICENSE],
        ),
        (
            Kind::Product,
            Some(SUBSCRIBED),
            Kind::Application,
            vec![OFFICE],
        ),
        (
            Kind::File,
            Some(policies),
            Kind::License,
            vec![STARTING_POLICIES],
        ),
        (
            Kind::License,
            Some(SUBSCRIBED_LICENSE),
            Kind::File,
            vec![subscribed],
        ),
    ];
    for (of, id, wanted, expected) in cases {
        let found = store.related(of, id, wanted).unwrap();
        assert_eq!(sorted(found), sorted(expected), "{of:?} {id:?} {wanted:?}");
    }
    let refused = [
        (
            Kind::Application,
            Some(OTHER),
            Kind::Product,
            Refusal::NoSuchValue,
        ),
        (
            Kind::Product,
            Some(STARTING),
            Kind::Key,
            Refusal::NoSuchValue,
        ),
        (
            Kind::License,
            Some(STARTING_LICENSE),
            Kind::Product,
            Refusal::NotSupported,
        ),
    ];
    for (of, id, wanted, refusal) in refused {
        assert_eq!(store.related(of, id, wanted), Err(refusal));
    }
}

#[test]
fn licenses_tell_of_their_product_and_edition() {
    let store = Installed::new().store();
    let text = |text: &str| Some(Value::Text(text.to_owned()));
    let information = |name| store.information(STARTING, name).cloned();
    assert_eq!(information("Name"), text("Office 16, Home_Grace edition"));
    assert_eq!(information("family"), text("Home_Grace"));
    assert_eq!(information("office-LicenseType"), None);
    let policy = |product, name| store.policy(product, name).cloned();
    assert_eq!(policy(STARTING, "office-LicenseType"), text("Grace"));
    assert_eq!(
        policy(STARTING, "office-DisplayEULA"),
        Some(Value::Number(1))
    );
    assert_eq!(
        policy(STARTING, "office-Key"),
        Some(Value::Bytes(vec![1, 2, 3]))
    );
    assert_eq!(
        policy(SUBSCRIBED, "office-DisplayEULA"),
        Some(Value::Number(0))
    );
    assert_eq!(policy(SUBSCRIBED, "office-LicenseType"), None);
}

#[test]
fn files_come_back_as_they_were_and_go() {
    let folder = TempDir::new().unwrap();
    let text = in_utf16(&policies(STARTING_POLICIES, "Home_Grace"));
    let id = Store::install(folder.path(), &text).unwrap();
    assert_eq!(id, LicenseFile::id_of(&text));
    assert_eq!(Store::install(folder.path(), &text), Ok(id));
    assert_eq!(Store::bytes_of(folder.path(), id), Ok(text));
    assert!(
        Store::open(folder.path())
            .unwrap()
            .license(STARTING_POLICIES)
            .is_some()
    );
    assert_eq!(Store::uninstall(folder.path(), id), Ok(()));
    assert_eq!(Store::uninstall(folder.path(), id), Err(Refusal::NotStored));
    assert_eq!(Store::bytes_of(folder.path(), id), Err(Refusal::NotStored));
}

#[test]
fn what_is_no_license_is_refused_or_left_out() {
    let folder = TempDir::new().unwrap();
    for bytes in [&b"not xml"[..], b"<license/>", b"\xff\xfe\x00"] {
        let refused = Store::install(folder.path(), bytes);
        assert_eq!(refused, Err(Refusal::InvalidLicense));
    }
    fs::write(folder.path().join("broken.xrm-ms"), "<license").unwrap();
    assert_eq!(Store::open(folder.path()).unwrap().products(None), []);
    let missing = folder.path().join("missing");
    assert_eq!(Store::open(&missing).unwrap().products(None), []);
}
