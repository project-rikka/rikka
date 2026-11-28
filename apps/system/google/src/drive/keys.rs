use std::path::Path;

use google_account::SavedAccount;
use google_locker::LockerKey;

const KIND: &str = "locker-";
const LABEL: &str = "Google Drive encrypted folder";

pub(super) async fn kept(
    folder: &Path,
    locker: &str,
) -> rikka_account_book::Result<Option<LockerKey>> {
    SavedAccount::secret(folder, &kind(locker)).kept().await
}

pub(super) async fn keep(folder: &Path, key: &LockerKey) -> rikka_account_book::Result<()> {
    SavedAccount::secret(folder, &kind(&key.id().to_string()))
        .keep(LABEL, key)
        .await
}

pub(super) async fn forget(folder: &Path, locker: &str) -> rikka_account_book::Result<()> {
    SavedAccount::secret(folder, &kind(locker)).forget().await
}

fn kind(locker: &str) -> String {
    format!("{KIND}{locker}")
}
