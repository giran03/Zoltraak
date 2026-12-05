//! Windows "Mark of the Web": tells SmartScreen, Office and the shell that a
//! file came from the internet, as browsers do for their own downloads.

use std::path::Path;

/// Tag `path` as downloaded from the internet zone.
///
/// Best effort: FAT32, exFAT and some network shares have no alternate data
/// streams, and a finished download must not fail over that. The source URL is
/// deliberately left out, since download links often carry access tokens.
#[cfg(windows)]
pub fn mark_from_internet(path: &Path) {
    let mut stream = path.as_os_str().to_owned();
    stream.push(":Zone.Identifier");
    if let Err(error) = std::fs::write(stream, "[ZoneTransfer]\r\nZoneId=3\r\n") {
        tracing::debug!(path = %path.display(), %error, "could not mark file as downloaded");
    }
}

#[cfg(not(windows))]
pub fn mark_from_internet(_path: &Path) {}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn marks_a_file_without_changing_its_contents() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("setup.exe");
        std::fs::write(&file, b"payload").unwrap();

        mark_from_internet(&file);

        assert_eq!(std::fs::read(&file).unwrap(), b"payload");
        let mut stream = file.into_os_string();
        stream.push(":Zone.Identifier");
        assert!(std::fs::read_to_string(stream).unwrap().contains("ZoneId=3"));
    }

    #[test]
    fn a_missing_directory_is_ignored() {
        mark_from_internet(Path::new("Z:\\does\\not\\exist\\file.bin"));
    }
}
