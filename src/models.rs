use std::path::PathBuf;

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
