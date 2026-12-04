use crate::account::Account;
use crate::account_keys::AccountKeys;
use crate::address::Address;
use crate::address_key_creation::AddressKeyCreation;
use crate::error::{Error, Result};
use crate::identifier::{AddressId, KeyId};

impl Account {
    pub fn create_address_key<'a>(
        &self,
        keys: &'a AccountKeys,
        address: &AddressId,
    ) -> AddressKeyCreation<'a> {
        AddressKeyCreation::new(self.clone(), keys, address.clone())
    }

    pub(crate) async fn address_holding_key(
        &self,
        keys: &AccountKeys,
        key: &KeyId,
    ) -> Result<Address> {
        let address = keys
            .addresses()
            .iter()
            .find(|address| address.key(key).is_some())
            .ok_or_else(|| Error::NoSuchKey(key.clone()))?;

        self.address(address.id()).await
    }
}
