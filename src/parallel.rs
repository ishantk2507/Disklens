use crate::models::{DirectoryResult, ScanIndex};
use crate::scanner::scan_directory;
use std::io;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;

struct WorkState {
    stack: Vec<PathBuf>,
    active_workers: usize,
    stopped: bool,
}

type SharedState = Arc<(Mutex<WorkState>, Condvar)>;

pub fn scan_parallel(root: &Path, num_workers: usize) -> io::Result<ScanIndex> {
    run_workers(root, num_workers, scan_directory)
}

fn run_workers(
    root: &Path,
    num_workers: usize,
    scan: fn(&Path) -> DirectoryResult,
) -> io::Result<ScanIndex> {
    if num_workers == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "worker count must be positive",
        ));
    }

    let work_state = WorkState {
        stack: vec![root.to_path_buf()],
        active_workers: 0,
        stopped: false,
    };

    let shared = SharedState::new((Mutex::new(work_state), Condvar::new()));

    let mut handles = Vec::new();
    let mut failure = None;

    for _ in 0..num_workers {
        let worker_shared = Arc::clone(&shared);
        match thread::Builder::new().spawn(move || worker(worker_shared, scan)) {
            Ok(handle) => handles.push(handle),
            Err(error) => {
                stop(&shared);
                failure = Some(error);
                break;
            }
        }
    }

    let mut index = ScanIndex::default();

    for handle in handles {
        match handle.join() {
            Ok(local_index) => index.merge(local_index),
            Err(_) => failure = Some(io::Error::other("scanner worker panicked")),
        }
    }

    match failure {
        Some(error) => Err(error),
        None => Ok(index),
    }
}

fn stop(shared: &SharedState) {
    let (mutex, cvar) = shared.as_ref();
    let mut state = mutex.lock().unwrap_or_else(|error| error.into_inner());
    state.stopped = true;
    cvar.notify_all();
}

// Signal failure during unwinding. Waiting for join() could block on a sleeping peer.
struct StopOnPanic<'a>(&'a SharedState);

impl Drop for StopOnPanic<'_> {
    fn drop(&mut self) {
        if thread::panicking() {
            stop(self.0);
        }
    }
}

fn worker(shared: SharedState, scan: fn(&Path) -> DirectoryResult) -> ScanIndex {
    let _guard = StopOnPanic(&shared);
    let mut index = ScanIndex::default();

    while let Some(path) = acquire_work(&shared) {
        let result = scan(&path);
        let subdirectories = index.add_directory(path, result);
        complete_work(&shared, subdirectories);
    }

    index
}

fn acquire_work(shared: &SharedState) -> Option<PathBuf> {
    let (mutex, cvar) = shared.as_ref();

    let mut state = mutex.lock().ok()?;

    loop {
        if state.stopped {
            return None;
        }
        if let Some(path) = state.stack.pop() {
            state.active_workers += 1;
            return Some(path);
        }

        if state.active_workers == 0 {
            return None;
        }
        state = cvar.wait(state).ok()?;
    }
}

fn complete_work(shared: &SharedState, subdirs: Vec<PathBuf>) {
    let (mutex, cvar) = shared.as_ref();

    let Ok(mut state) = mutex.lock() else { return };
    if state.stopped {
        return;
    }

    state.stack.extend(subdirs);
    state.active_workers -= 1;

    cvar.notify_all();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scanner;
    use std::fs;

    #[test]
    fn worker_panic_stops_peers_and_rejects_partial_results() {
        let (tx, rx) = std::sync::mpsc::channel();
        let coordinator = thread::spawn(move || {
            let result = run_workers(Path::new("root"), 4, |_| panic!("injected failure"));
            tx.send(result).unwrap();
        });
        let error = rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("scan failed to shut down")
            .unwrap_err();
        coordinator.join().unwrap();
        assert_eq!(error.to_string(), "scanner worker panicked");
    }

    #[test]
    fn parallel_index_matches_sequential_scan() {
        let root = std::env::temp_dir().join(format!("disklens-test-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        fs::create_dir(root.join("empty")).unwrap();
        fs::create_dir(root.join("nested")).unwrap();
        fs::write(root.join("a.txt"), b"abc").unwrap();
        fs::write(root.join("nested/b.txt"), b"hello").unwrap();

        let expected = scanner::scan(&root);
        assert_eq!(
            (expected.files, expected.directories, expected.total_bytes),
            (2, 2, 8)
        );

        for workers in [1, 12] {
            let index = scan_parallel(&root, workers).unwrap();
            let stats = &index.stats;
            assert_eq!(stats.files, expected.files);
            assert_eq!(stats.directories, expected.directories);
            assert_eq!(stats.total_bytes, expected.total_bytes);
            assert_eq!(stats.errors, expected.errors);
            assert_eq!(stats.skipped_links, expected.skipped_links);

            // Worker scheduling can change the order of directory records.
            assert_eq!(index.directories.len(), 3);
            for (folder, file, size) in [("", "a.txt", 3), ("nested", "b.txt", 5), ("empty", "", 0)]
            {
                let path = root.join(folder);
                let dir = index.directories.iter().find(|d| d.path == path).unwrap();
                if file.is_empty() {
                    assert!(dir.files.is_empty());
                } else {
                    assert_eq!(dir.files.len(), 1);
                    let record = &dir.files[0];
                    assert_eq!(record.path, path.join(file));
                    assert_eq!(record.size, size);
                    assert_eq!(
                        record.modified_at,
                        fs::metadata(&record.path).unwrap().modified().ok()
                    );
                }
            }
        }

        fs::remove_file(root.join("a.txt")).unwrap();
        fs::remove_file(root.join("nested/b.txt")).unwrap();
        fs::remove_dir(root.join("nested")).unwrap();
        fs::remove_dir(root.join("empty")).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
