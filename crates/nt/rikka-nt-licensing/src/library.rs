use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::SystemTime;

use rikka_nt_abi::Guid;
use rikka_nt_com::{HResult, Outcome, encoded, status_of};
use rikka_nt_kernel::subsystem::{
    Answer, DriverFunction, Library, LibraryFunction, Service as _, User, Width, call_function,
    copy_out, library_import, windows_file,
};
use rikka_nt_shared::{Mutex, Private};

use crate::license::{LicenseFile, Value};
use crate::results::Refusal;
use crate::store::{Kind, Standing, Store};

const NAME: &str = "sppc.dll";
const ALLOCATE: &str = "LocalAlloc";
const FOLDER: &str = "System32\\spp\\store\\licenses";

macro_rules! exports {
    ($($ordinal:literal $name:ident($($argument:tt $(: $kind:ty)?),*) => $work:expr,)*) => {
        vec![$(LibraryFunction {
            name: Some(stringify!($name)),
            ordinal: $ordinal,
            function: DriverFunction {
                name: stringify!($name),
                answer: Answer::Kernel(
                    (|$($argument $(: $kind)?),*| status_of($work)).c_entry(),
                ),
                floats: &[],
            },
        }),*]
    };
}

macro_rules! refused {
    ($($ordinal:literal $name:ident($($argument:tt)*) => $refusal:ident,)*) => {
        exports! {
            $($ordinal $name($($argument: u64),*) => Err(Refusal::$refusal.into()),)*
        }
    };
}

fn answered() -> Vec<LibraryFunction> {
    exports! {
        20 SLClose(handle) => close(handle),
        21 SLConsumeRight(handle, application, product, _: u64, _: u64) => consume(handle, application, product),
        26 SLFireEvent(handle, _: u64, _: u64) => keep_quiet(handle),
        33 SLGetApplicationPolicy(context, name, kind, len, to) => policy(context, name, &Place { kind, len, to }),
        38 SLGetLicense(handle, file, len, to) => bytes_of_file(handle, file, len, to),
        39 SLGetLicenseFileId(handle, len, bytes, to) => id_of_file(handle, len, bytes, to),
        40 SLGetLicenseInformation(handle, license, name, kind, len, to) => license_information(handle, license, name, &Place { kind, len, to }),
        41 SLGetLicensingStatusInformation(handle, application, product, _: u64, count, to) => standings(handle, application, product, count, to),
        44 SLGetPolicyInformation(handle, name, kind, len, to) => policy(handle, name, &Place { kind, len, to }),
        45 SLGetPolicyInformationDWORD(handle, name, to) => policy_number(handle, name, to),
        46 SLGetProductSkuInformation(handle, product, name, kind, len, to) => product_information(handle, product, name, &Place { kind, len, to }),
        47 SLGetSLIDList(handle, of, id, wanted, count, to) => related(handle, of, id, wanted, count, to),
        49 SLInstallLicense(handle, len, bytes, to) => install(handle, len, bytes, to),
        53 SLLoadApplicationPolicies(application, product, _: u32, to) => load_policies(application, product, to),
        54 SLOpen(to) => open(to),
        55 SLPersistApplicationPolicies(_: u64, _: u64, _: u32) => Ok(HResult::OK),
        58 SLRegisterEvent(handle, _: u64, _: u64, _: u64) => keep_quiet(handle),
        63 SLUninstallLicense(handle, file) => uninstall(handle, file),
        65 SLUnloadApplicationPolicies(context, _: u32) => close(context),
        66 SLUnregisterEvent(handle, _: u64, _: u64, _: u64) => keep_quiet(handle),
    }
}

fn refused() -> Vec<LibraryFunction> {
    refused! {
        1 SLCallServer(_ _ _ _ _) => NotSupported,
        2 SLpAuthenticateGenuineTicketResponse(_ _ _ _ _ _ _ _) => NotSupported,
        3 SLpBeginGenuineTicketTransaction(_ _ _ _) => NotSupported,
        4 SLpClearActivationInProgress(_ _) => NotSupported,
        5 SLpDepositDownlevelGenuineTicket(_ _ _ _) => NotSupported,
        6 SLpDepositTokenActivationResponse(_ _ _ _ _ _) => NotSupported,
        7 SLpGenerateTokenActivationChallenge(_ _ _ _) => NotSupported,
        8 SLpGetGenuineBlob(_ _ _ _ _) => NotSupported,
        9 SLpGetGenuineLocal(_ _ _) => NotSupported,
        10 SLpGetLicenseAcquisitionInfo(_ _ _ _ _ _ _) => NotSupported,
        11 SLpGetMSPidInformation(_ _ _ _ _ _ _ _ _ _) => NotSupported,
        12 SLpGetMachineUGUID(_ _) => NotSupported,
        13 SLpGetTokenActivationGrantInfo(_ _ _ _ _ _) => NotSupported,
        14 SLpIAActivateProduct(_ _) => NotSupported,
        15 SLpIsCurrentInstalledProductKeyDefaultKey(_ _) => NotSupported,
        16 SLpProcessVMPipeMessage(_ _ _ _ _) => NotSupported,
        17 SLpSetActivationInProgress(_ _) => NotSupported,
        18 SLpTriggerServiceWorker(_ _ _ _) => NotSupported,
        19 SLpVLActivateProduct(_ _) => NotSupported,
        22 SLDepositMigrationBlob(_) => NotSupported,
        23 SLDepositOfflineConfirmationId(_ _ _ _) => NotSupported,
        24 SLDepositOfflineConfirmationIdEx(_ _ _ _ _) => NotSupported,
        25 SLDepositStoreToken(_ _ _) => NotSupported,
        27 SLGatherMigrationBlob(_ _ _) => NotSupported,
        28 SLGatherMigrationBlobEx(_ _ _) => NotSupported,
        29 SLGenerateOfflineInstallationId(_ _ _) => NotSupported,
        30 SLGenerateOfflineInstallationIdEx(_ _ _ _) => NotSupported,
        31 SLGetActiveLicenseInfo(_ _ _ _) => NotSupported,
        32 SLGetApplicationInformation(_ _ _ _ _ _) => NoSuchValue,
        34 SLGetAuthenticationResult(_ _ _) => NotSupported,
        35 SLGetEncryptedPIDEx(_ _ _ _) => NotSupported,
        36 SLGetGenuineInformation(_ _ _ _ _) => NoSuchValue,
        37 SLGetInstalledProductKeyIds(_ _ _ _) => NoSuchValue,
        42 SLGetPKeyId(_ _ _ _ _ _) => KeyNotInstalled,
        43 SLGetPKeyInformation(_ _ _ _ _ _) => KeyNotInstalled,
        48 SLGetServiceInformation(_ _ _ _ _) => NoSuchValue,
        50 SLInstallProofOfPurchase(_ _ _ _ _ _) => NotSupported,
        51 SLInstallProofOfPurchaseEx(_ _ _ _ _ _ _ _) => NotSupported,
        52 SLIsGenuineLocalEx(_ _ _) => NotSupported,
        56 SLPersistRTSPayloadOverride(_ _ _ _ _) => NotSupported,
        57 SLReArm(_ _ _ _) => NotSupported,
        59 SLRegisterPlugin(_ _ _) => NotSupported,
        60 SLSetAuthenticationData(_ _ _) => NotSupported,
        61 SLSetCurrentProductKey(_ _ _) => NotSupported,
        62 SLSetGenuineInformation(_ _ _ _ _) => NotSupported,
        64 SLUninstallProofOfPurchase(_ _) => KeyNotInstalled,
        67 SLUnregisterPlugin(_ _) => NotSupported,
    }
}

/// What takes the place of the licensing client of Windows, whose service
/// cannot run here.
#[must_use]
pub fn licensing_library() -> Library {
    Library {
        name: NAME,
        exports: answered().into_iter().chain(refused()).collect(),
        imports: vec![("kernel32.dll", &[ALLOCATE])],
        version: None,
    }
}

#[derive(Debug, Default)]
struct Licensing {
    known: Option<(SystemTime, Arc<Store>)>,
    consumed: BTreeMap<u64, Vec<Guid>>,
}

static LICENSING: Mutex<Licensing> = Mutex::new(Licensing {
    known: None,
    consumed: BTreeMap::new(),
});

impl Licensing {
    fn open(&mut self, consumed: Vec<Guid>) -> u64 {
        const STEP: u64 = 0x10;
        let last = self.consumed.last_key_value();
        let handle = last.map_or(STEP, |(last, _)| last + STEP);
        self.consumed.insert(handle, consumed);
        handle
    }

    fn consumed(&mut self, handle: u64) -> Outcome<&mut Vec<Guid>> {
        let found = self.consumed.get_mut(&handle);
        found.ok_or(HResult::INVALID_ARGUMENT)
    }

    fn store(&mut self, folder: &Path) -> Outcome<Arc<Store>> {
        let Ok(changed) = fs::metadata(folder).and_then(|folder| folder.modified()) else {
            return Ok(Arc::default());
        };
        if let Some((known, store)) = &self.known
            && *known == changed
        {
            return Ok(store.clone());
        }
        let store = Store::open(folder).map(Arc::new).map_err(|error| {
            tracing::warn!(%error, "failed to read store of licenses");
            HResult::FAILED
        })?;
        self.known = Some((changed, store.clone()));
        Ok(store)
    }
}

fn privately<T>(work: impl FnOnce(&mut Licensing, &Path) -> Outcome<T>) -> Outcome<T> {
    let folder = windows_file(FOLDER);
    let _private = Private::enter();
    work(&mut LICENSING.lock(), &folder)
}

fn with<T>(handle: u64, work: impl FnOnce(&mut Vec<Guid>, &Store) -> Outcome<T>) -> Outcome<T> {
    privately(|licensing, folder| {
        let store = licensing.store(folder)?;
        work(licensing.consumed(handle)?, &store)
    })
}

fn change<T>(handle: u64, work: impl FnOnce(&Path) -> Result<T, Refusal>) -> Outcome<T> {
    privately(|licensing, folder| {
        licensing.consumed(handle)?;
        licensing.known = None;
        Ok(work(folder)?)
    })
}

struct Place {
    kind: User<u32>,
    len: User<u32>,
    to: User<u64>,
}

fn hand_over(bytes: &[u8], to: User<u64>) -> Outcome<()> {
    const FIXED: u64 = 0;
    let allocate = library_import(NAME, ALLOCATE).ok_or(HResult::FAILED)?;
    let at = call_function(allocate, &[FIXED, bytes.len() as u64])?;
    if at == 0 {
        return Err(HResult::OUT_OF_MEMORY);
    }
    copy_out(at, bytes)?;
    Ok(Width::of_process().write(to.address(), at)?)
}

fn hand_over_list(items: &[impl AsRef<[u8]>], count: User<u32>, to: User<u64>) -> Outcome {
    let bytes: Vec<_> = items.iter().flat_map(AsRef::as_ref).copied().collect();
    hand_over(&bytes, to)?;
    count.write(items.len() as u32)?;
    Ok(HResult::OK)
}

impl Place {
    fn give(&self, value: &Value) -> Outcome {
        const TEXT: u32 = 1;
        const BYTES: u32 = 3;
        const NUMBER: u32 = 4;
        let (kind, bytes) = match value {
            Value::Text(text) => (TEXT, encoded(text)),
            Value::Number(number) => (NUMBER, number.to_le_bytes().to_vec()),
            Value::Bytes(bytes) => (BYTES, bytes.clone()),
        };
        hand_over(&bytes, self.to)?;
        self.len.write(bytes.len() as u32)?;
        if let Some(to) = self.kind.given() {
            to.write(kind)?;
        }
        Ok(HResult::OK)
    }
}

fn given(id: User<Guid>) -> Outcome<Option<Guid>> {
    Ok(id.given().map(User::read).transpose()?)
}

fn needed(id: User<Guid>) -> Outcome<Guid> {
    given(id)?.ok_or(HResult::INVALID_ARGUMENT)
}

fn named(name: User<u16>) -> Outcome<String> {
    let name = name.given().ok_or(HResult::INVALID_ARGUMENT)?;
    Ok(name.read_text()?)
}

fn handed_over(len: u32, bytes: User<u8>) -> Outcome<Vec<u8>> {
    const MOST: u32 = 16 << 20;
    if bytes.is_null() || !(1..=MOST).contains(&len) {
        return Err(HResult::INVALID_ARGUMENT);
    }
    Ok(bytes.read_all(len as usize)?)
}

fn found<'a>(value: Option<&'a Value>, name: &str) -> Outcome<&'a Value> {
    value.ok_or_else(|| {
        tracing::debug!(name, "no license tells");
        Refusal::NoSuchValue.into()
    })
}

fn open(to: User<u64>) -> Outcome {
    let handle = privately(|licensing, _| Ok(licensing.open(Vec::new())))?;
    Width::of_process().write(to.address(), handle)?;
    Ok(HResult::OK)
}

fn close(handle: u64) -> Outcome {
    privately(|licensing, _| {
        let closed = licensing.consumed.remove(&handle);
        closed.map(|_| HResult::OK).ok_or(HResult::INVALID_ARGUMENT)
    })
}

fn keep_quiet(handle: u64) -> Outcome {
    privately(|licensing, _| licensing.consumed(handle).map(|_| HResult::OK))
}

fn install(handle: u64, len: u32, bytes: User<u8>, to: User<Guid>) -> Outcome {
    let bytes = handed_over(len, bytes)?;
    let id = change(handle, |folder| Store::install(folder, &bytes))?;
    if let Some(to) = to.given() {
        to.write(id)?;
    }
    Ok(HResult::OK)
}

fn uninstall(handle: u64, file: User<Guid>) -> Outcome {
    let file = needed(file)?;
    change(handle, |folder| Store::uninstall(folder, file))?;
    Ok(HResult::OK)
}

fn bytes_of_file(handle: u64, file: User<Guid>, len: User<u32>, to: User<u64>) -> Outcome {
    let file = needed(file)?;
    let bytes = privately(|licensing, folder| {
        licensing.consumed(handle)?;
        Ok(Store::bytes_of(folder, file)?)
    })?;
    hand_over(&bytes, to)?;
    len.write(bytes.len() as u32)?;
    Ok(HResult::OK)
}

fn id_of_file(handle: u64, len: u32, bytes: User<u8>, to: User<Guid>) -> Outcome {
    let id = LicenseFile::id_of(&handed_over(len, bytes)?);
    with(handle, |_, store| {
        store
            .related(Kind::File, Some(id), Kind::License)
            .map_err(|_| Refusal::NotStored.into())
    })?;
    to.write(id)?;
    Ok(HResult::OK)
}

fn kind_of(number: u32) -> Outcome<Kind> {
    Ok(match number {
        0 => Kind::Application,
        1 => Kind::Product,
        2 | 6 => Kind::File,
        3 | 5 => Kind::License,
        4 => Kind::Key,
        7 => Kind::Token,
        _ => return Err(HResult::INVALID_ARGUMENT),
    })
}

fn related(
    handle: u64,
    of: u32,
    id: User<Guid>,
    wanted: u32,
    count: User<u32>,
    to: User<u64>,
) -> Outcome {
    let (of, id, wanted) = (kind_of(of)?, given(id)?, kind_of(wanted)?);
    let ids = with(handle, |_, store| Ok(store.related(of, id, wanted)?));
    tracing::debug!(?of, ?id, ?wanted, found = ?ids.as_ref().map(Vec::len), "licenses asked for");
    let ids: Vec<_> = ids?.into_iter().map(|id| id.0).collect();
    hand_over_list(&ids, count, to)
}

fn license_information(
    handle: u64,
    license: User<Guid>,
    name: User<u16>,
    place: &Place,
) -> Outcome {
    let (license, name) = (needed(license)?, named(name)?);
    let value = with(handle, |_, store| {
        let license = store.license(license).ok_or(Refusal::NoSuchValue)?;
        found(license.information(&name), &name).cloned()
    })?;
    place.give(&value)
}

fn product_information(
    handle: u64,
    product: User<Guid>,
    name: User<u16>,
    place: &Place,
) -> Outcome {
    let (product, name) = (needed(product)?, named(name)?);
    let value = with(handle, |_, store| {
        found(store.information(product, &name), &name).cloned()
    })?;
    place.give(&value)
}

fn usable(store: &Store, application: Option<Guid>, product: Option<Guid>) -> Outcome<Vec<Guid>> {
    let mut products = store.products(application);
    products.retain(|known| product.is_none_or(|product| *known == product));
    if products.is_empty() {
        return Err(Refusal::ProductNotInstalled.into());
    }
    products.retain(|product| store.standing(*product) != Standing::Unlicensed);
    if products.is_empty() {
        return Err(Refusal::NotGranted.into());
    }
    Ok(products)
}

fn consume(handle: u64, application: User<Guid>, product: User<Guid>) -> Outcome {
    let (application, product) = (needed(application)?, given(product)?);
    with(handle, |consumed, store| {
        *consumed = usable(store, Some(application), product)?;
        tracing::debug!(%application, ?consumed, "runs without being activated");
        Ok(HResult::OK)
    })
}

fn load_policies(application: User<Guid>, product: User<Guid>, to: User<u64>) -> Outcome {
    let (application, product) = (needed(application)?, given(product)?);
    let context = privately(|licensing, folder| {
        let store = licensing.store(folder)?;
        let products = usable(&store, Some(application), product)?;
        Ok(licensing.open(products))
    })?;
    Width::of_process().write(to.address(), context)?;
    Ok(HResult::OK)
}

fn policy_of(handle: u64, name: User<u16>) -> Outcome<Value> {
    let name = named(name)?;
    with(handle, |consumed, store| {
        if consumed.is_empty() {
            return Err(Refusal::NotConsumed.into());
        }
        let mut products = consumed.iter();
        let value = products.find_map(|product| store.policy(*product, &name));
        found(value, &name).cloned()
    })
}

fn policy(handle: u64, name: User<u16>, place: &Place) -> Outcome {
    place.give(&policy_of(handle, name)?)
}

fn policy_number(handle: u64, name: User<u16>, to: User<u32>) -> Outcome {
    match policy_of(handle, name)? {
        Value::Number(number) => to.write(number)?,
        Value::Text(_) | Value::Bytes(_) => return Err(Refusal::OtherType.into()),
    }
    Ok(HResult::OK)
}

fn described(product: Guid, standing: Standing) -> Vec<u8> {
    const UNLICENSED: u32 = 0;
    const REMINDS: u32 = 3;
    const TIME_IS_OVER: HResult = HResult(0xc004_f009);
    let (number, reason) = match standing {
        Standing::Unlicensed => (UNLICENSED, Refusal::KeyNotInstalled.into()),
        Standing::NotActivated => (REMINDS, TIME_IS_OVER),
    };
    let (minutes_left, days_at_first, ends_at) = (0u32, 0u32, 0u64);
    let mut bytes = product.0.to_vec();
    for word in [number, minutes_left, days_at_first, reason.0] {
        bytes.extend(word.to_le_bytes());
    }
    bytes.extend(ends_at.to_le_bytes());
    bytes
}

fn standings(
    handle: u64,
    application: User<Guid>,
    product: User<Guid>,
    count: User<u32>,
    to: User<u64>,
) -> Outcome {
    let (application, product) = (given(application)?, given(product)?);
    let standings = with(handle, |consumed, store| {
        let products = if application.is_none() && product.is_none() {
            if consumed.is_empty() {
                return Err(Refusal::NotConsumed.into());
            }
            consumed.clone()
        } else {
            let mut products = store.products(application);
            products.retain(|known| product.is_none_or(|product| *known == product));
            products
        };
        if products.is_empty() {
            return Err(Refusal::ProductNotInstalled.into());
        }
        let described = products.into_iter().map(|product| {
            let standing = store.standing(product);
            described(product, standing)
        });
        Ok(described.collect::<Vec<_>>())
    })?;
    hand_over_list(&standings, count, to)
}
