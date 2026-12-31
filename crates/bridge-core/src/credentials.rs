use zeroize::Zeroizing;

/// No Debug/Serialize implementation: the token must not enter diagnostics or renderer.
pub struct Secret(
    #[cfg_attr(not(any(windows, feature = "network", test)), allow(dead_code))] Zeroizing<String>,
);

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum CredentialError {
    RandomSource,
    InvalidSecret,
    Unavailable,
    Windows(u32),
}

impl Secret {
    pub fn generate() -> Result<Self, CredentialError> {
        let mut bytes = Zeroizing::new([0u8; 32]);
        getrandom::fill(&mut *bytes).map_err(|_| CredentialError::RandomSource)?;
        let mut hex = Zeroizing::new(String::with_capacity(64));
        const CHARS: &[u8] = b"0123456789abcdef";
        for b in bytes.iter() {
            hex.push(CHARS[(b >> 4) as usize] as char);
            hex.push(CHARS[(b & 15) as usize] as char);
        }
        Ok(Self(hex))
    }

    pub fn manual(value: String) -> Result<Self, CredentialError> {
        let token = Self::from_hex(Zeroizing::new(value))?;
        let bytes = token.0.as_bytes();
        if bytes
            .iter()
            .copied()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            < 12
            || (1..=32).any(|n| bytes[n..] == bytes[..64 - n])
            || bytes.windows(10).any(|w| w.iter().all(|b| *b == w[0]))
        {
            return Err(CredentialError::InvalidSecret);
        }
        Ok(token)
    }
    pub fn reveal(&self) -> String {
        self.0.to_string()
    }
    pub fn from_hex(mut value: Zeroizing<String>) -> Result<Self, CredentialError> {
        if value.len() != 64
            || !value
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(CredentialError::InvalidSecret);
        }
        // Move without duplicating secret memory.
        Ok(Self(Zeroizing::new(std::mem::take(&mut *value))))
    }

    #[cfg(any(windows, feature = "network", test))]
    pub(crate) fn expose(&self) -> &str {
        &self.0
    }
}

pub trait CredentialStore {
    fn load(&self) -> Result<Option<Secret>, CredentialError>;
    fn save(&self, secret: &Secret) -> Result<(), CredentialError>;
}

/// User-scoped Windows Credential Manager. No plaintext or non-Windows fallback.
pub struct OsCredentialStore;

#[cfg(not(windows))]
impl CredentialStore for OsCredentialStore {
    fn load(&self) -> Result<Option<Secret>, CredentialError> {
        Err(CredentialError::Unavailable)
    }
    fn save(&self, _secret: &Secret) -> Result<(), CredentialError> {
        Err(CredentialError::Unavailable)
    }
}

#[cfg(windows)]
mod platform {
    use super::*;
    use std::{ptr, slice};
    use windows_sys::Win32::Foundation::{ERROR_NOT_FOUND, GetLastError};
    use windows_sys::Win32::Security::Credentials::{
        CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredFree, CredReadW, CredWriteW,
    };
    const TARGET: &str = "RobloxMuseBridge/Persistent/v1";
    impl OsCredentialStore {
        pub fn delete(&self) -> Result<(), CredentialError> {
            let name = target(TARGET);
            if unsafe {
                windows_sys::Win32::Security::Credentials::CredDeleteW(
                    name.as_ptr(),
                    CRED_TYPE_GENERIC,
                    0,
                )
            } == 0
            {
                return Err(CredentialError::Windows(unsafe { GetLastError() }));
            }
            Ok(())
        }
    }

    fn target(name: &str) -> Vec<u16> {
        name.encode_utf16().chain([0]).collect()
    }

    impl CredentialStore for OsCredentialStore {
        fn load(&self) -> Result<Option<Secret>, CredentialError> {
            load(&target(TARGET))
        }

        fn save(&self, secret: &Secret) -> Result<(), CredentialError> {
            save(&mut target(TARGET), secret, CRED_PERSIST_LOCAL_MACHINE)
        }
    }

    fn load(target: &[u16]) -> Result<Option<Secret>, CredentialError> {
        let mut raw: *mut CREDENTIALW = ptr::null_mut();
        // SAFETY: target NUL terminated; API initializes credential pointer on success.
        if unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut raw) } == 0 {
            let code = unsafe { GetLastError() };
            return if code == ERROR_NOT_FOUND {
                Ok(None)
            } else {
                Err(CredentialError::Windows(code))
            };
        }
        struct Guard(*mut CREDENTIALW);
        impl Drop for Guard {
            fn drop(&mut self) {
                unsafe { CredFree(self.0.cast()) }
            }
        }
        let guard = Guard(raw);
        if guard.0.is_null() {
            return Err(CredentialError::Unavailable);
        }
        let cred = unsafe { &*guard.0 };
        if cred.CredentialBlobSize != 64 || cred.CredentialBlob.is_null() {
            return Err(CredentialError::InvalidSecret);
        }
        let bytes = unsafe { slice::from_raw_parts(cred.CredentialBlob, 64) };
        let text = std::str::from_utf8(bytes).map_err(|_| CredentialError::InvalidSecret)?;
        Secret::from_hex(Zeroizing::new(text.to_owned())).map(Some)
    }

    fn save(target: &mut [u16], secret: &Secret, persistence: u32) -> Result<(), CredentialError> {
        let mut bytes = Zeroizing::new(secret.expose().as_bytes().to_vec());
        let mut cred: CREDENTIALW = unsafe { std::mem::zeroed() };
        cred.Type = CRED_TYPE_GENERIC;
        cred.TargetName = target.as_mut_ptr();
        cred.CredentialBlobSize = bytes.len() as u32;
        cred.CredentialBlob = bytes.as_mut_ptr();
        cred.Persist = persistence;
        // SAFETY: all passed buffers live until API returns; Windows stores under current user.
        if unsafe { CredWriteW(&cred, 0) } == 0 {
            return Err(CredentialError::Windows(unsafe { GetLastError() }));
        }
        Ok(())
    }
    #[cfg(test)]
    #[test]
    #[ignore]
    fn restart_reader() {
        let name = std::env::var("BRIDGE_TEST_TARGET").unwrap();
        assert!(name.starts_with("RobloxMuseBridge/test/"));
        assert!(load(&target(&name)).unwrap().is_some());
    }

    #[test]
    fn session_credential_round_trip_and_rotation() {
        use windows_sys::Win32::Security::Credentials::{CRED_PERSIST_SESSION, CredDeleteW};
        let mut id = [0u8; 16];
        getrandom::fill(&mut id).unwrap();
        let mut name = target(&format!(
            "RobloxMuseBridge/test/{:032x}",
            u128::from_le_bytes(id)
        ));
        assert!(load(&name).unwrap().is_none());
        let first = Secret::generate().unwrap();
        let next = Secret::generate().unwrap();
        save(&mut name, &first, CRED_PERSIST_LOCAL_MACHINE).unwrap();
        let restart = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--ignored",
                "--exact",
                "credentials::platform::restart_reader",
            ])
            .env(
                "BRIDGE_TEST_TARGET",
                String::from_utf16(&name[..name.len() - 1]).unwrap(),
            )
            .output();
        let initial = load(&name);
        let rotation = save(&mut name, &next, CRED_PERSIST_SESSION);
        let updated = load(&name);
        // Delete only the newly created, randomly named session fixture.
        assert_ne!(
            unsafe { CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0) },
            0
        );
        assert!(load(&name).unwrap().is_none());
        assert!(initial.unwrap().unwrap().expose() == first.expose());
        let child = restart.unwrap();
        assert!(
            child.status.success() && String::from_utf8_lossy(&child.stdout).contains("1 passed")
        );
        rotation.unwrap();
        assert!(updated.unwrap().unwrap().expose() == next.expose());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn random_token_format() {
        assert!(Secret::manual("0123456789abcdef".repeat(4)).is_err());
        assert!(Secret::manual("a".repeat(64)).is_err());
        let a = Secret::generate().unwrap();
        let b = Secret::generate().unwrap();
        assert!(a.expose() != b.expose());
        assert_eq!(a.expose().len(), 64);
        assert!(Secret::from_hex(Zeroizing::new("no".into())).is_err());
    }

    #[cfg(not(windows))]
    #[test]
    fn no_plaintext_fallback() {
        assert!(matches!(
            OsCredentialStore.load(),
            Err(CredentialError::Unavailable)
        ));
        assert!(matches!(
            OsCredentialStore.save(&Secret::generate().unwrap()),
            Err(CredentialError::Unavailable)
        ));
    }
}
