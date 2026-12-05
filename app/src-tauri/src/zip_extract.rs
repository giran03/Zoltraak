//! Opt-in extraction of finished `.zip` downloads.
//!
//! The archive is untrusted. It is unpacked into a folder created for it, so
//! nothing already on disk is overwritten, within a size budget taken from the
//! free space, and every file it yields is marked as downloaded.

use std::io::Read;
use std::path::{Component, Path, PathBuf};

pub const EXTRACT_EVENT: &str = "zoltraak://zip-extracted";

/// Free space that extraction must leave on the destination volume.
const SPACE_RESERVE: u64 = 512 * 1024 * 1024;
const MAX_ENTRIES: usize = 100_000;

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractReport {
    pub ok: bool,
    pub title: String,
    pub message: String,
}

#[derive(Debug)]
pub struct Extracted {
    pub directory: PathBuf,
    pub files: usize,
    pub skipped: usize,
}

pub fn extract_and_report(archive: &Path) -> ExtractReport {
    let name = archive.file_name().and_then(|n| n.to_str()).unwrap_or("archive.zip");
    let parent = archive.parent().unwrap_or_else(|| Path::new("."));
    let budget = fs2::available_space(parent)
        .map(|free| free.saturating_sub(SPACE_RESERVE))
        .map_err(|e| format!("Could not read the free disk space: {e}"));
    match budget.and_then(|budget| extract(archive, budget)) {
        Ok(done) => {
            let folder = done.directory.file_name().and_then(|n| n.to_str()).unwrap_or_default();
            let mut message = format!("{} file(s) extracted to \"{folder}\".", done.files);
            if done.skipped > 0 {
                message.push_str(&format!(" {} unsafe entry(ies) skipped.", done.skipped));
            }
            ExtractReport { ok: done.skipped == 0, title: format!("Extracted {name}"), message }
        }
        Err(message) => {
            tracing::warn!(archive = %archive.display(), %message, "zip extraction failed");
            ExtractReport { ok: false, title: format!("Could not extract {name}"), message }
        }
    }
}

/// Unpack `archive` beside itself, writing at most `budget` bytes. On failure
/// the folder created for this run is removed again.
pub fn extract(archive: &Path, budget: u64) -> Result<Extracted, String> {
    let file = std::fs::File::open(archive).map_err(|e| format!("Could not open the archive: {e}"))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("Not a readable zip file: {e}"))?;
    if zip.len() > MAX_ENTRIES {
        return Err(format!("The archive holds more than {MAX_ENTRIES} entries."));
    }
    let directory = create_destination(archive)?;
    match unpack(&mut zip, &directory, budget) {
        Ok((files, skipped)) => Ok(Extracted { directory, files, skipped }),
        Err(message) => {
            let _ = std::fs::remove_dir_all(&directory);
            Err(message)
        }
    }
}

/// `name`, or `name (2)` and so on: always a folder that did not exist before.
fn create_destination(archive: &Path) -> Result<PathBuf, String> {
    let parent = archive.parent().unwrap_or_else(|| Path::new("."));
    let stem = archive.file_stem().and_then(|s| s.to_str()).unwrap_or("extracted");
    for attempt in 1..1000 {
        let name = if attempt == 1 { stem.to_string() } else { format!("{stem} ({attempt})") };
        let candidate = parent.join(name);
        match std::fs::create_dir(&candidate) {
            Ok(()) => return Ok(candidate),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("Could not create the destination folder: {e}")),
        }
    }
    Err("Could not find an unused destination folder name.".into())
}

/// A relative path that stays inside the destination. Colons are refused
/// because NTFS reads `file:stream` as an alternate data stream.
fn is_safe(path: &Path) -> bool {
    path.components().all(|part| match part {
        Component::Normal(name) => !name.to_string_lossy().contains(':'),
        Component::CurDir => true,
        _ => false,
    })
}

fn unpack(
    zip: &mut zip::ZipArchive<std::fs::File>,
    directory: &Path,
    mut budget: u64,
) -> Result<(usize, usize), String> {
    let (mut files, mut skipped) = (0, 0);
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).map_err(|e| format!("Could not read an entry: {e}"))?;
        let Some(relative) = entry.enclosed_name().filter(|path| is_safe(path)) else {
            skipped += 1;
            continue;
        };
        let label = relative.display().to_string();
        let target = directory.join(relative);
        if entry.is_dir() {
            std::fs::create_dir_all(&target).map_err(|e| format!("Could not create a folder: {e}"))?;
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("Could not create a folder: {e}"))?;
        }
        let mut output = std::fs::File::create_new(&target)
            .map_err(|e| format!("Could not create {label}: {e}"))?;
        // The declared size is the archive's own claim, so count real bytes.
        let written = std::io::copy(&mut (&mut entry).take(budget.saturating_add(1)), &mut output)
            .map_err(|e| format!("Could not extract {label}: {e}"))?;
        if written > budget {
            return Err("The archive is too large for the free disk space.".into());
        }
        budget -= written;
        drop(output);
        zoltraak_core::motw::mark_from_internet(&target);
        files += 1;
    }
    Ok((files, skipped))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("zoltraak-zip-{name}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn archive(dir: &Path, entries: &[(&str, &[u8])]) -> PathBuf {
        let path = dir.join("bundle.zip");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        for (name, data) in entries {
            zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap();
        path
    }

    #[test]
    fn never_reuses_an_existing_folder() {
        let dir = scratch("existing");
        std::fs::create_dir(dir.join("bundle")).unwrap();
        std::fs::write(dir.join("bundle").join("a.txt"), b"mine").unwrap();

        let done = extract(&archive(&dir, &[("a.txt", b"theirs")]), 1024).unwrap();

        assert_eq!(done.directory, dir.join("bundle (2)"));
        assert_eq!(std::fs::read(dir.join("bundle").join("a.txt")).unwrap(), b"mine");
        assert_eq!(std::fs::read(done.directory.join("a.txt")).unwrap(), b"theirs");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn over_budget_fails_and_cleans_up() {
        let dir = scratch("budget");
        let path = archive(&dir, &[("a.bin", &[0; 64]), ("b.bin", &[0; 64])]);

        assert!(extract(&path, 100).is_err());
        assert!(!dir.join("bundle").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn skips_traversal_and_stream_names() {
        let dir = scratch("unsafe");
        let path = archive(&dir, &[("../escape.txt", b"x"), ("a.exe:Zone.Identifier", b"x"), ("ok.txt", b"y")]);

        let done = extract(&path, 1024).unwrap();

        assert_eq!((done.files, done.skipped), (1, 2));
        assert!(!dir.join("escape.txt").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn extracted_files_are_marked_as_downloaded() {
        let dir = scratch("motw");
        let done = extract(&archive(&dir, &[("setup.exe", b"x")]), 1024).unwrap();

        let mut stream = done.directory.join("setup.exe").into_os_string();
        stream.push(":Zone.Identifier");
        assert!(std::fs::read_to_string(stream).unwrap().contains("ZoneId=3"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
