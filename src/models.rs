use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, HashMap};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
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
    /// Logical bytes in immediate files, excluding child folders.
    pub direct_bytes: u64,
    /// Includes descendants after ScanIndex::aggregate_sizes.
    pub subtree_bytes: u64,
}

/// Workers build private indexes. The coordinator merges them after joining.
/// Directory order depends on scheduling. Stats count discovered children,
/// while the directory records also include the scan root.
#[derive(Debug, Default)]
pub struct ScanIndex {
    pub directories: Vec<DirectoryRecord>,
    pub stats: ScanStats,
}

// The largest heap key is the worst retained result: smallest size,
// then lexicographically last path. Only the retained entries are sorted.
fn largest<'a>(
    entries: impl Iterator<Item = (u64, &'a Path)>,
    limit: usize,
) -> Vec<(u64, &'a Path)> {
    let mut heap = BinaryHeap::new();
    if limit == 0 {
        return Vec::new();
    }
    for (size, path) in entries {
        let candidate = (Reverse(size), path);
        if heap.len() < limit {
            heap.push(candidate);
        } else if let Some(mut worst) = heap.peek_mut()
            && candidate < *worst
        {
            *worst = candidate;
        }
    }
    heap.into_sorted_vec()
        .into_iter()
        .map(|(Reverse(size), path)| (size, path))
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Category {
    Video,
    Images,
    Audio,
    Documents,
    Archives,
    Applications,
    SourceCode,
    DevelopmentArtifacts,
    Other,
}

impl Category {
    // The caller normalizes ASCII case once per extension.
    fn from_extension(ext: &str) -> Self {
        match ext {
            "mp4" | "mkv" | "mov" | "avi" | "webm" | "wmv" | "m4v" | "mpeg" => Self::Video,
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "heic" | "avif" | "tif"
            | "tiff" | "ico" => Self::Images,
            "mp3" | "flac" | "wav" | "aac" | "ogg" | "m4a" | "opus" | "wma" => Self::Audio,
            "pdf" | "txt" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "odt" | "csv"
            | "md" | "rtf" | "epub" => Self::Documents,
            "zip" | "rar" | "7z" | "tar" | "gz" | "xz" | "bz2" | "zst" | "cab" => Self::Archives,
            "exe" | "msi" | "msix" | "appx" | "dll" | "com" => Self::Applications,
            "rs" | "py" | "c" | "cpp" | "h" | "hpp" | "cs" | "java" | "js" | "jsx" | "ts"
            | "tsx" | "go" | "html" | "css" | "ps1" | "sh" | "rb" | "php" | "swift" | "kt" => {
                Self::SourceCode
            }
            "obj" | "o" | "pdb" | "rlib" | "rmeta" | "lib" | "class" | "pyc" | "exp" | "ilk" => {
                Self::DevelopmentArtifacts
            }
            _ => Self::Other,
        }
    }
}

#[derive(Debug, Default)]
pub struct Usage {
    pub files: u64,
    pub bytes: u64,
}

#[derive(Debug, Default)]
pub struct Breakdown {
    pub categories: BTreeMap<Category, Usage>,
    pub extensions: HashMap<OsString, Usage>,
}

impl ScanIndex {
    pub fn breakdown(&self) -> Breakdown {
        let mut result = Breakdown::default();
        // Reuse the buffer, allocating map keys only for distinct extensions.
        let mut ext = OsString::new();
        for file in self.directories.iter().flat_map(|dir| &dir.files) {
            ext.clear();
            ext.push(file.path.extension().unwrap_or_default());
            ext.make_ascii_lowercase();
            let usage = match result.extensions.get_mut(&ext) {
                Some(usage) => usage,
                None => result.extensions.entry(ext.clone()).or_default(),
            };
            usage.files += 1;
            usage.bytes += file.size;
        }
        for (ext, usage) in &result.extensions {
            let category = Category::from_extension(ext.to_str().unwrap_or_default());
            let total = result.categories.entry(category).or_default();
            total.files += usage.files;
            total.bytes += usage.bytes;
        }
        result
    }

    pub fn largest_files(&self, limit: usize) -> Vec<(u64, &Path)> {
        largest(
            self.directories
                .iter()
                .flat_map(|dir| &dir.files)
                .map(|file| (file.size, file.path.as_path())),
            limit,
        )
    }

    /// Call after aggregate_sizes, which puts the scan root first.
    pub fn largest_directories(&self, limit: usize) -> Vec<(u64, &Path)> {
        largest(
            self.directories
                .iter()
                .skip(1)
                .map(|dir| (dir.subtree_bytes, dir.path.as_path())),
            limit,
        )
    }

    /// Keep the scanner's file buffer and return child paths for scheduling.
    pub fn add_directory(&mut self, path: PathBuf, result: DirectoryResult) -> Vec<PathBuf> {
        self.stats.merge(&result.stats);
        self.directories.push(DirectoryRecord {
            path,
            files: result.records,
            direct_bytes: result.stats.total_bytes,
            subtree_bytes: result.stats.total_bytes,
        });
        result.subdirectories
    }

    /// Run after all worker indexes have been merged. Path ordering places
    /// a directory before its descendants, even when workers finish out of order.
    pub fn aggregate_sizes(&mut self) {
        let dirs = &mut self.directories;
        dirs.sort_unstable_by(|a, b| a.path.cmp(&b.path));
        for dir in dirs.iter_mut() {
            dir.subtree_bytes = dir.direct_bytes;
        }

        // Visit children first. By the time we reach a parent, its total is final.
        for i in (1..dirs.len()).rev() {
            let (earlier, rest) = dirs.split_at_mut(i);
            let child = &rest[0];
            if let Some(parent) = child.path.parent()
                && let Ok(id) = earlier.binary_search_by(|dir| dir.path.as_path().cmp(parent))
            {
                earlier[id].subtree_bytes += child.subtree_bytes;
            }
        }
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
    fn breakdown_counts_each_file_once_and_preserves_unknowns() {
        let mut index = ScanIndex::default();
        assert!(index.breakdown().categories.is_empty());
        for (folder, names) in [
            (
                "root",
                ["a.JPG", "b.jpg", "c.MP4", "d.wav", "e.pdf", "f.tar.GZ"],
            ),
            (
                "root/sub",
                ["g.EXE", "h.rs", "i.pdb", "README", ".env", "j.weird"],
            ),
        ] {
            let mut result = DirectoryResult::default();
            for (i, name) in names.into_iter().enumerate() {
                let size = i as u64;
                result.stats.files += 1;
                result.stats.total_bytes += size;
                result.records.push(FileRecord {
                    path: Path::new(folder).join(name),
                    size,
                    modified_at: None,
                });
            }
            index.add_directory(folder.into(), result);
        }
        let report = index.breakdown();
        assert_eq!(report.categories.len(), 9);
        assert_eq!(report.categories[&Category::Other].files, 3);
        assert_eq!(report.categories[&Category::Archives].bytes, 5);
        assert_eq!(report.categories[&Category::Images].files, 2);
        assert_eq!(report.extensions[std::ffi::OsStr::new("jpg")].bytes, 1);
        assert_eq!(report.extensions[std::ffi::OsStr::new("")].files, 2);
        for totals in [
            report.categories.values().collect::<Vec<_>>(),
            report.extensions.values().collect(),
        ] {
            assert_eq!(
                totals.iter().map(|u| u.files).sum::<u64>(),
                index.stats.files
            );
            assert_eq!(
                totals.iter().map(|u| u.bytes).sum::<u64>(),
                index.stats.total_bytes
            );
        }
    }

    #[test]
    fn rankings_use_recursive_sizes_and_break_ties_at_the_cutoff() {
        let mut index = ScanIndex::default();
        assert!(index.largest_files(5).is_empty());
        assert!(index.largest_directories(5).is_empty());
        for (folder, files) in [
            ("root/b", vec![("z", 10)]),
            ("root", vec![("z", 10), ("aa", 10), ("tiny", 1)]),
            ("root/a", vec![("small", 2)]),
            ("root/a/deep", vec![("big", 20)]),
        ] {
            let mut result = DirectoryResult::default();
            for (name, size) in files {
                result.stats.total_bytes += size;
                result.records.push(FileRecord {
                    path: Path::new(folder).join(name),
                    size,
                    modified_at: None,
                });
            }
            index.add_directory(folder.into(), result);
        }
        index.aggregate_sizes();
        assert_eq!(
            index.largest_files(2),
            [
                (20, Path::new("root/a/deep/big")),
                (10, Path::new("root/aa"))
            ]
        );
        assert_eq!(
            index.largest_directories(2),
            [(22, Path::new("root/a")), (20, Path::new("root/a/deep"))]
        );
        assert_eq!(index.largest_files(usize::MAX).len(), 6);
        assert_eq!(index.largest_directories(usize::MAX).len(), 3);
        assert!(index.largest_files(0).is_empty());
        assert!(index.largest_directories(0).is_empty());
    }

    #[test]
    fn recursive_sizes_handle_unordered_siblings_and_repeated_aggregation() {
        let mut index = ScanIndex::default();
        for (path, bytes) in [
            ("root/a/deep", 50),
            ("root/ab", 20),
            ("root", 5),
            ("root/a/empty", 0),
            ("root/a", 25),
        ] {
            let mut result = DirectoryResult::default();
            result.stats.total_bytes = bytes;
            index.add_directory(PathBuf::from(path), result);
        }
        for _ in 0..2 {
            index.aggregate_sizes();
            let totals: Vec<_> = index
                .directories
                .iter()
                .map(|d| (d.direct_bytes, d.subtree_bytes))
                .collect();
            assert_eq!(totals, [(5, 100), (25, 75), (50, 50), (0, 0), (20, 20)]);
            assert_eq!(index.directories[0].subtree_bytes, index.stats.total_bytes);
        }
    }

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
        assert_eq!(pending.as_slice(), std::slice::from_ref(&child));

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
