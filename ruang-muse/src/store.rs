use std::os::windows::ffi::OsStrExt;
use std::{fs, path::Path, ptr};
use windows_sys::Win32::{
    Foundation::LocalFree,
    Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    },
    Storage::FileSystem::{MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW},
};

pub type Result<T> = std::result::Result<T, &'static str>;
const IO: &str = "Penyimpanan lokal gagal. Periksa ruang disk dan izin folder.";

fn protect(bytes: &[u8], encrypt: bool) -> Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len().try_into().map_err(|_| IO)?,
        pbData: bytes.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    // DPAPI allocates the output and binds it to the current Windows user.
    unsafe {
        let ok = if encrypt {
            CryptProtectData(
                &input,
                ptr::null(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                ptr::null_mut(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 || output.pbData.is_null() {
            return Err("Data terenkripsi tidak dapat dibuka oleh pengguna Windows ini.");
        }
        let result = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(output.pbData.cast());
        Ok(result)
    }
}

pub fn load<T: serde::de::DeserializeOwned + Default>(path: &Path) -> Result<T> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&protect(&bytes, false)?)
            .map_err(|_| "Format data lokal tidak dikenali."),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(T::default()),
        Err(_) => Err(IO),
    }
}

pub fn save(path: &Path, data: &impl serde::Serialize) -> Result<()> {
    let bytes = protect(&serde_json::to_vec(data).map_err(|_| IO)?, true)?;
    let staging = path.with_extension("part");
    fs::write(&staging, bytes).map_err(|_| IO)?;
    let wide = |p: &Path| {
        p.as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect::<Vec<_>>()
    };
    // The paths are NUL-terminated and the replacement stays on the same volume.
    if unsafe {
        MoveFileExW(
            wide(&staging).as_ptr(),
            wide(path).as_ptr(),
            MOVEFILE_WRITE_THROUGH | MOVEFILE_REPLACE_EXISTING,
        )
    } == 0
    {
        return Err(IO);
    }
    Ok(())
}

#[test]
fn encrypted_round_trip() {
    let path = std::env::temp_dir().join(format!("{}.dat", uuid::Uuid::new_v4()));
    save(&path, &"contoh pribadi").unwrap();
    assert!(!fs::read(&path).unwrap().windows(7).any(|x| x == b"contoh"));
    assert_eq!(load::<String>(&path).unwrap(), "contoh pribadi");
    fs::remove_file(path).unwrap();
}
