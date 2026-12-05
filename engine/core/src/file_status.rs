//! File availability checks shared by the native UI and the download managers.
use std::path::Path;
use crate::{Error, Result};

pub async fn require_file(path: &Path) -> Result<()> {
    let meta = tokio::fs::metadata(path).await.map_err(|source| Error::Io { path: path.into(), source })?;
    if !meta.is_file() { return Err(Error::InvalidInput("Choose a file, not a folder.".into())); }
    Ok(())
}

// Permission failures and disconnected destinations must not authorize a restart.
pub async fn require_missing(path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        let meta = tokio::fs::metadata(parent).await.map_err(|source| Error::Io { path: parent.into(), source })?;
        if !meta.is_dir() { return Err(Error::InvalidInput("The destination folder is unavailable.".into())); }
    }
    match tokio::fs::metadata(path).await {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(source) => Err(Error::Io { path: path.into(), source }),
        Ok(_) => Err(Error::InvalidInput("The file is still on disk. Locate it or choose a new download instead.".into())),
    }
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChecksumResult {
    pub algorithm: String,
    pub actual: String,
    pub expected: Option<String>,
    pub matched: Option<bool>,
}

/// Compute SHA-256 or SHA-1 for `path` in a blocking thread using a 256 KiB
/// streaming buffer (zero full-file RAM allocation).
pub async fn verify_file_checksum(
    path: &Path,
    algorithm: &str,
    expected: Option<&str>,
) -> Result<ChecksumResult> {
    let algo = algorithm.trim().to_ascii_lowercase().replace('-', "");
    if algo != "sha256" && algo != "sha1" {
        return Err(Error::InvalidInput(format!(
            "Unsupported checksum algorithm '{algorithm}'. Use sha256 or sha1."
        )));
    }
    let expected_norm = expected
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    let path_buf = path.to_path_buf();
    let algo_clone = algo.clone();
    let actual = tokio::task::spawn_blocking(move || -> Result<String> {
        use sha1::Digest as _;
        use std::io::Read;

        let mut file = std::fs::File::open(&path_buf).map_err(|source| Error::Io {
            path: path_buf.clone(),
            source,
        })?;
        let mut buf = vec![0u8; 256 * 1024];
        if algo_clone == "sha256" {
            let mut hasher = sha2::Sha256::new();
            loop {
                let n = file.read(&mut buf).map_err(|source| Error::Io {
                    path: path_buf.clone(),
                    source,
                })?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
            }
            let digest = hasher.finalize();
            Ok(digest.iter().map(|b| format!("{b:02x}")).collect())
        } else {
            let mut hasher = sha1::Sha1::new();
            loop {
                let n = file.read(&mut buf).map_err(|source| Error::Io {
                    path: path_buf.clone(),
                    source,
                })?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
            }
            let digest = hasher.finalize();
            Ok(digest.iter().map(|b| format!("{b:02x}")).collect())
        }
    })
    .await
    .map_err(|e| Error::Io {
        path: path.into(),
        source: std::io::Error::other(e.to_string()),
    })??;

    let matched = expected_norm.as_ref().map(|exp| exp == &actual);
    Ok(ChecksumResult {
        algorithm: algo,
        actual,
        expected: expected_norm,
        matched,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn missing_and_regular_files_are_distinguished_from_directories() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("track.mp3");
        assert!(require_missing(&file).await.is_ok());
        assert!(require_file(&file).await.is_err());
        tokio::fs::write(&file, b"fixture").await.unwrap();
        assert!(require_file(&file).await.is_ok());
        assert!(require_missing(&file).await.is_err());
        assert!(require_file(dir.path()).await.is_err());
        assert!(require_missing(dir.path()).await.is_err());
        assert!(require_missing(&dir.path().join("disconnected-drive/file.mp3")).await.is_err());
    }

    #[tokio::test]
    async fn checksum_verifier_computes_and_compares_sha256_and_sha1() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("hello.bin");
        tokio::fs::write(&file, b"hello world").await.unwrap();
        let res = verify_file_checksum(
            &file,
            "sha256",
            Some("B94D27B9934D3E08A52E52D7DA7DABFAC484EFE37A5380EE9088F7ACE2EFCDE9"),
        )
        .await
        .unwrap();
        assert_eq!(res.matched, Some(true));
        let bad = verify_file_checksum(&file, "sha1", Some("0000")).await.unwrap();
        assert_eq!(bad.matched, Some(false));
        assert_eq!(bad.actual, "2aae6c35c94fcfb415dbe95f408b9ce91ee846ed");
    }
}
