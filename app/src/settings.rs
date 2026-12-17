use crate::engine::Model;
use std::{
    fs, io,
    path::{Path, PathBuf},
};
use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::{LocalFree, HLOCAL},
        Security::Cryptography::*,
    },
};
fn protect(bytes: &[u8], seal: bool) -> io::Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB {
        pbData: bytes.as_ptr().cast_mut(),
        cbData: bytes
            .len()
            .try_into()
            .map_err(|_| io::ErrorKind::InvalidData)?,
    };
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        let result = if seal {
            CryptProtectData(
                &input,
                PCWSTR::null(),
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &input,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        result.map_err(|_| io::ErrorKind::InvalidData)?;
        if out.pbData.is_null() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let data = std::slice::from_raw_parts_mut(out.pbData, out.cbData as usize);
        let buf = data.to_vec();
        data.fill(0);
        let _ = LocalFree(HLOCAL(out.pbData.cast()));
        Ok(buf)
    }
}
fn path() -> io::Result<PathBuf> {
    Ok(
        PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or(io::ErrorKind::Unsupported)?)
            .join("QuietWrite/model.dat"),
    )
}
fn store(p: &Path, m: &Model) -> io::Result<()> {
    let data = serde_json::to_vec(&(&m.base, &m.name, &m.key, m.tone))?;
    let encrypted = protect(&data, true)?;
    fs::create_dir_all(p.parent().unwrap())?;
    let tmp = p.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&tmp, encrypted)?;
    fs::rename(tmp, p)
}
fn read(p: &Path) -> io::Result<Model> {
    let bytes = match fs::read(p) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Model::default()),
        other => other?,
    };
    let (base, name, key, tone): (String, String, String, usize) =
        serde_json::from_slice(&protect(&bytes, false)?)?;
    Ok(Model {
        base,
        name,
        key,
        tone: tone.min(3),
    })
}
pub fn load() -> io::Result<Model> {
    read(&path()?)
}
pub fn save(m: &Model) -> io::Result<()> {
    store(&path()?, m)
}
#[test]
fn encrypted_settings() {
    let p = PathBuf::from(format!("target/test-{}.dat", std::process::id()));
    let mut m = Model::default();
    assert_eq!(m.base, "http://127.0.0.1:3425/v1");
    m.key = "test-token-123".into();
    m.name = "测试".into();
    store(&p, &m).unwrap();
    assert!(!fs::read(&p)
        .unwrap()
        .windows(m.key.len())
        .any(|b| b == m.key.as_bytes()));
    let saved = read(&p).unwrap();
    assert_eq!(
        (saved.key, saved.base, saved.name),
        (m.key.clone(), m.base.clone(), m.name.clone())
    );
    m.key.clear();
    store(&p, &m).unwrap();
    assert!(read(&p).unwrap().key.is_empty());
    fs::remove_file(p).unwrap();
}
