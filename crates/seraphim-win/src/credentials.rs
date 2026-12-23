//! Passwords in Windows Credential Manager, on this PC only (projectors' PJLink ones).
//!
//! Generic credentials of this Windows user, which don't roam to their other PCs. Any
//! program running as the same user can read them, as every app's saved passwords.

use std::io;

use seraphim_core::projector::{Secret, Vault};
use windows::Win32::Foundation::ERROR_NOT_FOUND;
use windows::Win32::Security::Credentials::{
    CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW,
    CredWriteW,
};
use windows::core::{HSTRING, PWSTR};

/// The user name shown beside each password in Credential Manager.
const USER: &str = "PJLink";

/// Windows Credential Manager.
#[derive(Debug, Clone, Copy, Default)]
pub struct CredentialManager;

fn not_found(e: &windows::core::Error) -> bool {
    e.code() == ERROR_NOT_FOUND.to_hresult()
}

/// Logs an error (never which credential) and hands it on.
fn logged(what: &str, e: windows::core::Error) -> io::Error {
    tracing::warn!("Credential Manager: a password couldn't be {what}: {e}");
    io::Error::other(e)
}

impl Vault for CredentialManager {
    fn load(&self, name: &str) -> io::Result<Option<Secret>> {
        let name = HSTRING::from(name);
        let mut found: *mut CREDENTIALW = std::ptr::null_mut();
        // SAFETY: a NUL-terminated name, and an out-pointer Windows fills on success.
        match unsafe { CredReadW(&name, CRED_TYPE_GENERIC, None, &raw mut found) } {
            Ok(()) => {}
            Err(e) if not_found(&e) => return Ok(None),
            Err(e) => return Err(logged("read", e)),
        }
        // SAFETY: on success `found` points at a credential, ours until CredFree below.
        let c = unsafe { &*found };
        let text = if c.CredentialBlob.is_null() || c.CredentialBlobSize == 0 {
            Some(String::new())
        } else {
            // SAFETY: the blob is CredentialBlobSize bytes, writable memory Windows
            // allocated for this call; nothing else refers to it.
            let blob = unsafe {
                std::slice::from_raw_parts_mut(c.CredentialBlob, c.CredentialBlobSize as usize)
            };
            let text = std::str::from_utf8(blob).ok().map(str::to_owned);
            blob.fill(0);
            std::hint::black_box(&blob);
            text
        };
        // SAFETY: allocated by CredReadW, let go once, not used after.
        unsafe { CredFree(found.cast_const().cast()) };
        Ok(text.filter(|t| !t.is_empty()).map(Secret::new))
    }

    fn save(&self, name: &str, password: &Secret) -> io::Result<()> {
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let mut target = wide(name);
        let mut user = wide(USER);
        let mut blob = password.expose().as_bytes().to_vec();
        let credential = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: PWSTR(target.as_mut_ptr()),
            UserName: PWSTR(user.as_mut_ptr()),
            CredentialBlob: blob.as_mut_ptr(),
            CredentialBlobSize: u32::try_from(blob.len()).map_err(io::Error::other)?,
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            ..Default::default()
        };
        // SAFETY: the strings are NUL-terminated and, with the blob, outlive the call,
        // which only reads them.
        let written = unsafe { CredWriteW(&raw const credential, 0) };
        blob.fill(0);
        std::hint::black_box(&blob);
        written.map_err(|e| logged("stored", e))
    }

    fn forget(&self, name: &str) -> io::Result<()> {
        // SAFETY: a NUL-terminated name.
        match unsafe { CredDeleteW(&HSTRING::from(name), CRED_TYPE_GENERIC, None) } {
            Err(e) if !not_found(&e) => Err(logged("deleted", e)),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes to the real Credential Manager, under a name of its own.
    #[test]
    #[ignore = "writes, reads and deletes a credential of this Windows user"]
    fn a_password_is_stored_read_replaced_and_forgotten() {
        let name = format!("Seraphim test {}", std::process::id());
        let v = CredentialManager;
        assert_eq!(v.load(&name).expect("readable"), None);
        for p in ["first", "second"] {
            v.save(&name, &Secret::new(p.into())).expect("stored");
            let back = v.load(&name).expect("readable").expect("there");
            assert_eq!(back.expose(), p);
        }
        v.forget(&name).expect("deleted");
        assert_eq!(v.load(&name).expect("readable"), None);
        v.forget(&name).expect("none there is fine");
    }
}
