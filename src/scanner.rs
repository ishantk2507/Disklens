use crate::models::{DirectoryResult, ScanStats};
use std::fs;
use std::path::{Path, PathBuf};

pub fn scan(root: &Path) -> ScanStats {
    let mut stats = ScanStats::default();
    let mut stack: Vec<PathBuf> = Vec::new();

    stack.push(root.to_path_buf());

    while let Some(current_dir) = stack.pop() {
        let result = scan_directory(&current_dir);

        stats.merge(&result.stats);

        stack.extend(result.subdirectories);

        let entries = match fs::read_dir(&current_dir) {
            Ok(entries) => entries,
            Err(_) => {
                stats.errors += 1;
                continue;
            }
        };

        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(_) => {
                    stats.errors += 1;
                    continue;
                }
            };

            let metadata = match entry.metadata() {
                Ok(metadata) => metadata,
                Err(_) => {
                    stats.errors += 1;
                    continue;
                }
            };

            if metadata.is_symlink() {
                stats.skipped_links += 1;
            } else if metadata.is_dir() {
                stats.directories += 1;
                stack.push(entry.path());
            } else if metadata.is_file() {
                stats.files += 1;
                stats.total_bytes += metadata.len();
            }
        }
    }

    stats
}

pub fn scan_directory(path: &Path) -> DirectoryResult {
    let mut result = DirectoryResult::default();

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

        if metadata.is_symlink() {
            result.stats.skipped_links += 1;
        } else if metadata.is_dir() {
            result.stats.directories += 1;
            result.subdirectories.push(entry.path());
        } else if metadata.is_file() {
            result.stats.files += 1;
            result.stats.total_bytes += metadata.len();
        }
    }

    result
}
