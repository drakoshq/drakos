//! The Secret Key in the OS keychain (service `drakos`, account
//! `secret-key:<vault id hex>`), so unlocking on this device needs only the password.

use std::collections::HashMap;
use std::sync::Mutex;

use zeroize::Zeroizing;

pub trait KeyStore: Send + Sync {
    fn get(&self, vault_id: &str) -> Option<Zeroizing<String>>;
    /// `false` when the store is unavailable; the unlock screen then asks for the key.
    fn set(&self, vault_id: &str, sk: &str) -> bool;
    fn delete(&self, vault_id: &str);
}

/// Windows Credential Manager, macOS Keychain, or the Secret Service on Linux.
pub struct OsKeyStore {
    service: String,
}

impl OsKeyStore {
    /// Tests use their own service name, so they never touch real entries.
    pub fn with_service(service: &str) -> Self {
        OsKeyStore {
            service: service.to_string(),
        }
    }

    fn entry(&self, vault_id: &str) -> Option<keyring::Entry> {
        keyring::Entry::new(&self.service, &format!("secret-key:{vault_id}")).ok()
    }
}

impl Default for OsKeyStore {
    fn default() -> Self {
        Self::with_service(drakos_core::APP_ID)
    }
}

impl KeyStore for OsKeyStore {
    fn get(&self, vault_id: &str) -> Option<Zeroizing<String>> {
        self.entry(vault_id)?
            .get_password()
            .ok()
            .map(Zeroizing::new)
    }
    fn set(&self, vault_id: &str, sk: &str) -> bool {
        self.entry(vault_id)
            .is_some_and(|e| e.set_password(sk).is_ok())
    }
    fn delete(&self, vault_id: &str) {
        if let Some(e) = self.entry(vault_id) {
            let _ = e.delete_credential();
        }
    }
}

/// For tests and for systems without a keychain.
#[derive(Default)]
pub struct MemoryKeyStore(Mutex<HashMap<String, Zeroizing<String>>>);

impl MemoryKeyStore {
    fn map(&self) -> std::sync::MutexGuard<'_, HashMap<String, Zeroizing<String>>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl KeyStore for MemoryKeyStore {
    fn get(&self, vault_id: &str) -> Option<Zeroizing<String>> {
        self.map().get(vault_id).cloned()
    }
    fn set(&self, vault_id: &str, sk: &str) -> bool {
        self.map()
            .insert(vault_id.to_string(), Zeroizing::new(sk.to_string()));
        true
    }
    fn delete(&self, vault_id: &str) {
        self.map().remove(vault_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(store: &dyn KeyStore, id: &str) {
        assert!(store.get(id).is_none());
        assert!(store.set(id, "A3-AAAAAA-BBBBBB-CCCCCC-DDDDDD-EEEEEE"));
        assert_eq!(
            store.get(id).as_deref().map(String::as_str),
            Some("A3-AAAAAA-BBBBBB-CCCCCC-DDDDDD-EEEEEE")
        );
        assert!(
            store.set(id, "A3-ZZZZZZ-YYYYYY-XXXXXX-WWWWWW-VVVVVV"),
            "replacing works"
        );
        assert_eq!(
            store.get(id).as_deref().map(String::as_str),
            Some("A3-ZZZZZZ-YYYYYY-XXXXXX-WWWWWW-VVVVVV")
        );
        store.delete(id);
        assert!(store.get(id).is_none());
        store.delete(id); // deleting twice is fine
    }

    #[test]
    fn memory_keystore_round_trips() {
        round_trip(
            &MemoryKeyStore::default(),
            "00112233445566778899aabbccddeeff",
        );
    }

    #[test]
    #[cfg_attr(target_os = "linux", ignore = "needs a running Secret Service")]
    fn os_keystore_round_trips() {
        let mut b = [0u8; 8];
        getrandom::fill(&mut b).unwrap();
        let id: String = b.iter().map(|x| format!("{x:02x}")).collect();
        round_trip(
            &OsKeyStore::with_service("drakos-test"),
            &format!("test-{id}"),
        );
    }
}
