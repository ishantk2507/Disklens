use crate::models::{DirectoryResult, FileRecord, ScanStats};
use std::path::{Path, PathBuf};
use std::{fs, io};

fn should_skip(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Includes junctions, mount points and cloud placeholders.
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    {
        metadata.is_symlink()
    }
}

fn check_directory(path: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if should_skip(&metadata) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "links and reparse points are excluded from scans",
        ));
    }
    if !metadata.is_dir() {
        return Err(io::ErrorKind::NotADirectory.into());
    }
    Ok(())
}

pub fn validate_root(path: &Path) -> io::Result<()> {
    let absolute = std::path::absolute(path)?;
    let mut current = PathBuf::new();
    for component in absolute.components() {
        current.push(component);
        if matches!(component, std::path::Component::Normal(_)) {
            check_directory(&current)?;
        }
    }
    check_directory(&absolute)?;
    fs::read_dir(&absolute)?;
    Ok(())
}

pub fn scan(root: &Path) -> ScanStats {
    let mut stats = ScanStats::default();
    let mut stack: Vec<PathBuf> = Vec::new();

    stack.push(root.to_path_buf());

    while let Some(current_dir) = stack.pop() {
        let result = scan_directory(&current_dir);

        stats.merge(&result.stats);

        stack.extend(result.subdirectories);
    }

    stats
}

pub fn scan_directory(path: &Path) -> DirectoryResult {
    let mut result = DirectoryResult::default();

    // A queued directory may have been replaced since its parent was scanned.
    match fs::symlink_metadata(path) {
        Ok(metadata) if should_skip(&metadata) => {
            result.stats.skipped_links += 1;
            return result;
        }
        Ok(metadata) if metadata.is_dir() => {}
        _ => {
            result.stats.errors += 1;
            return result;
        }
    }

    let entries = match fs::read_dir(path) {
        Ok(entries) => entries,
        Err(_) => {
            result.stats.errors += 1;
            return result;
        }
    };

    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(_) => {
                result.stats.errors += 1;
                continue;
            }
        };

        let metadata = match entry.metadata() {
            Ok(metadata) => metadata,
            Err(_) => {
                result.stats.errors += 1;
                continue;
            }
        };

        if should_skip(&metadata) {
            result.stats.skipped_links += 1;
        } else if metadata.is_dir() {
            result.stats.directories += 1;
            result.subdirectories.push(entry.path());
        } else if metadata.is_file() {
            result.stats.files += 1;
            result.stats.total_bytes += metadata.len();

            result.records.push(FileRecord {
                path: entry.path(),
                size: metadata.len(),
                modified_at: metadata.modified().ok(),
            });
        }
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_roots_are_reported_without_traversal() {
        let file = std::env::current_exe().unwrap();
        assert_eq!(
            validate_root(&file).unwrap_err().kind(),
            io::ErrorKind::NotADirectory
        );
        let result = scan_directory(&file.join("missing"));
        assert_eq!(result.stats.errors, 1);
        assert!(result.subdirectories.is_empty());
        assert!(result.records.is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn junction_back_to_root_is_excluded() {
        let root = std::env::temp_dir().join(format!("disklens-junction-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let link = root.join("back");
        let status = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command",
                "New-Item -ItemType Junction -Path $env:DL_LINK -Target $env:DL_ROOT -ErrorAction Stop | Out-Null"])
            .env("DL_LINK", &link).env("DL_ROOT", &root).status().unwrap();
        assert!(status.success());
        let result = scan_directory(&root);
        let direct = scan_directory(&link);
        let rejected = validate_root(&link).is_err();
        let nested = validate_root(&link.join("back")).is_err();
        fs::remove_dir(&link).unwrap();
        fs::remove_dir(&root).unwrap();
        assert!(rejected && nested);
        assert_eq!(result.stats.skipped_links, 1);
        assert_eq!(direct.stats.skipped_links, 1);
        assert!(result.subdirectories.is_empty());
    }
}
