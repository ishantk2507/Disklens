use std::path::PathBuf;
use std::time::SystemTime;

#[derive(Debug, Default)]
pub struct ScanStats {
    pub files: u64,
    pub directories: u64,
    pub total_bytes: u64,
    pub errors: u64,
    pub skipped_links: u64,
}

#[derive(Debug, Default)]
pub struct DirectoryResult {
    pub subdirectories: Vec<PathBuf>,
    pub records: Vec<FileRecord>,
    pub stats: ScanStats,
}

impl ScanStats {
    pub fn merge(&mut self, other: &ScanStats) {
        self.files += other.files;
        self.directories += other.directories;
        self.total_bytes += other.total_bytes;
        self.errors += other.errors;
        self.skipped_links += other.skipped_links;
    }
}

#[derive(Debug)]
pub struct FileRecord {
    pub path: PathBuf,
    pub size: u64,
    pub modified_at: Option<SystemTime>,
}

/// A scanned directory and its immediate files. Empty directories are retained.
#[derive(Debug)]
pub struct DirectoryRecord {
    pub path: PathBuf,
    pub files: Vec<FileRecord>,
}

/// Workers build private indexes. The coordinator merges them after joining.
/// Directory order depends on scheduling. Stats count discovered children,
/// while the directory records also include the scan root.
#[derive(Debug, Default)]
pub struct ScanIndex {
    pub directories: Vec<DirectoryRecord>,
    pub stats: ScanStats,
}

impl ScanIndex {
    /// Keep the scanner's file buffer and return child paths for scheduling.
    pub fn add_directory(&mut self, path: PathBuf, result: DirectoryResult) -> Vec<PathBuf> {
        self.stats.merge(&result.stats);
        self.directories.push(DirectoryRecord {
            path,
            files: result.records,
        });
        result.subdirectories
    }

    pub fn merge(&mut self, other: Self) {
        self.stats.merge(&other.stats);
        self.directories.extend(other.directories);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_preserves_file_buffers_empty_directories_and_stats() {
        let root = PathBuf::from("root");
        let child = root.join("empty");
        let files = vec![FileRecord {
            path: root.join("example.txt"),
            size: 42,
            modified_at: None,
        }];
        let buffer = files.as_ptr();
        let mut first = ScanIndex::default();
        let pending = first.add_directory(
            root.clone(),
            DirectoryResult {
                subdirectories: vec![child.clone()],
                records: files,
                stats: ScanStats {
                    files: 1,
                    directories: 1,
                    total_bytes: 42,
                    ..Default::default()
                },
            },
        );
        assert_eq!(pending, [child.clone()]);

        let mut second = ScanIndex::default();
        second.add_directory(child.clone(), DirectoryResult::default());
        second.merge(first);

        assert_eq!(second.directories.len(), 2);
        assert_eq!(second.directories[0].path, child);
        assert!(second.directories[0].files.is_empty());
        assert_eq!(second.directories[1].path, root);
        assert_eq!(second.directories[1].files.as_ptr(), buffer);
        assert_eq!(second.stats.files, 1);
        assert_eq!(second.stats.directories, 1);
        assert_eq!(second.stats.total_bytes, 42);
    }
}
