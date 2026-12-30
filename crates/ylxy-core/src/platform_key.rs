use std::path::Path;

use crate::error::CoreResult;

/// Load or create a 32-byte database master key protected by the OS credential boundary.
///
/// Returns `(key, key_was_reset)`. When `key_was_reset` is `true`, any previously
/// stored encrypted session cookies are unreadable and must be wiped.
#[cfg(windows)]
pub fn load_or_create_dpapi_key(key_file: &Path) -> CoreResult<([u8; 32], bool)> {
    use rand::RngCore;
    if let Ok(blob) = std::fs::read(key_file) {
        if !blob.is_empty() {
            if let Ok(raw) = dpapi_unprotect(&blob) {
                if raw.len() == 32 {
                    let mut key = [0u8; 32];
                    key.copy_from_slice(&raw);
                    return Ok((key, false));
                }
            }
            // Existing DPAPI blob is corrupted or belongs to another Windows account: rotate & reset sessions.
            let mut key = [0u8; 32];
            rand::thread_rng().fill_bytes(&mut key);
            write_dpapi_file(key_file, &key)?;
            return Ok((key, true));
        }
    }
    let mut key = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut key);
    write_dpapi_file(key_file, &key)?;
    Ok((key, false))
}

#[cfg(windows)]
fn write_dpapi_file(key_file: &Path, key: &[u8; 32]) -> CoreResult<()> {
    if let Some(parent) = key_file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let protected = dpapi_protect(key)?;
    let tmp = key_file.with_extension("dpapi.tmp");
    std::fs::write(&tmp, protected)?;
    std::fs::rename(&tmp, key_file)?;
    Ok(())
}

#[cfg(windows)]
pub fn dpapi_protect(plaintext: &[u8]) -> CoreResult<Vec<u8>> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let input = CRYPT_INTEGER_BLOB {
        cbData: plaintext.len() as u32,
        pbData: plaintext.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: null_mut(),
    };
    let ok = unsafe {
        CryptProtectData(
            &input,
            null(),
            null(),
            null_mut(),
            null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if ok == 0 {
        return Err(crate::error::CoreError::Crypto(
            "Windows DPAPI 加密主密钥失败".to_string(),
        ));
    }
    let slice = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) };
    let out = slice.to_vec();
    unsafe {
        LocalFree(output.pbData as _);
    }
    Ok(out)
}

#[cfg(windows)]
pub fn dpapi_unprotect(ciphertext: &[u8]) -> CoreResult<Vec<u8>> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let input = CRYPT_INTEGER_BLOB {
        cbData: ciphertext.len() as u32,
        pbData: ciphertext.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: null_mut(),
    };
    let ok = unsafe {
        CryptUnprotectData(
            &input,
            null_mut(),
            null(),
            null_mut(),
            null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if ok == 0 {
        return Err(crate::error::CoreError::Crypto(
            "Windows DPAPI 解密主密钥失败".to_string(),
        ));
    }
    let slice = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) };
    let out = slice.to_vec();
    unsafe {
        LocalFree(output.pbData as _);
    }
    Ok(out)
}

/// Non-Windows helper for CLI / desktop dev fallback (persists outside SQLite with 0600 perms).
/// On Android, the master key MUST be injected from `AndroidKeyStore` via JNI — never call this.
#[cfg(not(windows))]
pub fn load_or_create_file_key(key_file: &Path) -> CoreResult<([u8; 32], bool)> {
    use rand::RngCore;
    if let Ok(raw) = std::fs::read(key_file) {
        if raw.len() == 32 {
            let mut key = [0u8; 32];
            key.copy_from_slice(&raw);
            return Ok((key, false));
        }
    }
    if let Some(parent) = key_file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut key = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut key);
    std::fs::write(key_file, key)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(key_file, std::fs::Permissions::from_mode(0o600));
    }
    Ok((key, false))
}

#[cfg(windows)]
pub fn load_or_create_cli_key(key_file: &Path) -> CoreResult<([u8; 32], bool)> {
    load_or_create_dpapi_key(key_file)
}

#[cfg(not(windows))]
pub fn load_or_create_cli_key(key_file: &Path) -> CoreResult<([u8; 32], bool)> {
    load_or_create_file_key(key_file)
}
