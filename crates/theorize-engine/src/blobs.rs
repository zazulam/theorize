//! Content-addressed blobs in `.theorize/blobs/sha256/ab/cd…` (data model §6.6).

use crate::error::Result;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// Store `bytes` under `dir` (the `.theorize/blobs` folder); returns `blob:sha256:<hex>`.
pub fn put(dir: &Path, bytes: &[u8]) -> Result<String> {
    let hex = hex::encode(Sha256::digest(bytes));
    let path = path_for(dir, &hex);
    if !path.exists() {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(tmp, &path)?;
    }
    Ok(format!("blob:sha256:{hex}"))
}

pub fn get(dir: &Path, id: &str) -> Result<Vec<u8>> {
    let hex = id.strip_prefix("blob:sha256:").unwrap_or(id);
    if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(crate::Error::Workspace(format!("not a blob id: {id}")));
    }
    Ok(std::fs::read(path_for(dir, hex))?)
}

pub fn path_for(dir: &Path, hex: &str) -> PathBuf {
    dir.join("sha256")
        .join(&hex[..2])
        .join(&hex[2..4])
        .join(hex)
}

#[cfg(test)]
mod tests {
    #[test]
    fn round_trip() {
        let tmp = tempfile::tempdir().unwrap();
        let id = super::put(tmp.path(), b"hello").unwrap();
        assert!(id.starts_with("blob:sha256:2cf24d"));
        assert_eq!(super::get(tmp.path(), &id).unwrap(), b"hello");
        assert_eq!(super::put(tmp.path(), b"hello").unwrap(), id);
        assert!(super::get(tmp.path(), "blob:sha256:../x").is_err());
    }
}
