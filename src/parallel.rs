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
    progress: Progress,
}

type SharedState = Arc<(Mutex<WorkState>, Condvar)>;

#[derive(Default, Clone, Copy, Debug)]
pub struct Progress {
    pub files: u64,
    pub directories_processed: u64,
    pub logical_bytes: u64,
}

#[derive(Clone)]
pub struct ScanControl(SharedState);

impl ScanControl {
    pub fn cancel(&self) {
        stop(&self.0);
    }

    pub fn progress(&self) -> Progress {
        self.0.0.lock().unwrap_or_else(|e| e.into_inner()).progress
    }
}

// Only the control handle is cloneable. Running a scan consumes its work queue.
pub struct ScanJob(SharedState);

impl ScanJob {
    pub fn new(root: &Path) -> (Self, ScanControl) {
        let state = WorkState {
            stack: vec![root.to_path_buf()],
            active_workers: 0,
            stopped: false,
            progress: Progress::default(),
        };
        let shared = Arc::new((Mutex::new(state), Condvar::new()));
        (Self(shared.clone()), ScanControl(shared))
    }

    pub fn run(self, num_workers: usize) -> io::Result<ScanIndex> {
        run_workers(self, num_workers, scan_directory)
    }
}

fn run_workers(
    job: ScanJob,
    num_workers: usize,
    scan: fn(&Path) -> DirectoryResult,
) -> io::Result<ScanIndex> {
    if num_workers == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "worker count must be positive",
        ));
    }

    let shared = job.0;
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
        None if shared.0.lock().unwrap_or_else(|e| e.into_inner()).stopped => {
            Err(io::Error::new(io::ErrorKind::Interrupted, "scan cancelled"))
        }
        None => Ok(index),
    }
}

fn stop(shared: &SharedState) {
    let (mutex, cvar) = shared.as_ref();
    let mut state = mutex.lock().unwrap_or_else(|error| error.into_inner());
    state.stopped = true;
    state.stack.clear();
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
        let files = result.stats.files;
        let bytes = result.stats.total_bytes;
        let subdirectories = index.add_directory(path, result);
        complete_work(&shared, subdirectories, files, bytes);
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

fn complete_work(shared: &SharedState, subdirs: Vec<PathBuf>, files: u64, bytes: u64) {
    let (mutex, cvar) = shared.as_ref();

    let Ok(mut state) = mutex.lock() else { return };
    if state.stopped {
        return;
    }

    state.progress.files += files;
    state.progress.logical_bytes += bytes;
    state.progress.directories_processed += 1;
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
    fn cancellation_wakes_waiters_and_discards_pending_work() {
        let (job, control) = ScanJob::new(Path::new("root"));
        let shared = job.0.clone();
        let root = acquire_work(&shared).unwrap();
        complete_work(&shared, vec![root], 2, 42);
        let active = acquire_work(&shared).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let waiter = thread::spawn(move || tx.send(acquire_work(&shared)).unwrap());
        control.cancel();
        assert!(
            rx.recv_timeout(std::time::Duration::from_secs(3))
                .unwrap()
                .is_none()
        );
        waiter.join().unwrap();
        complete_work(&job.0, vec![active], 1, 10);
        assert_eq!(control.progress().logical_bytes, 42);
        assert_eq!(job.run(2).unwrap_err().kind(), io::ErrorKind::Interrupted);
    }

    #[test]
    fn worker_panic_stops_peers_and_rejects_partial_results() {
        let (tx, rx) = std::sync::mpsc::channel();
        let coordinator = thread::spawn(move || {
            let result = run_workers(ScanJob::new(Path::new("root")).0, 4, |_| {
                panic!("injected failure")
            });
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
            let (job, control) = ScanJob::new(&root);
            let index = job.run(workers).unwrap();
            let progress = control.progress();
            assert_eq!(progress.files, 2);
            assert_eq!(progress.logical_bytes, 8);
            assert_eq!(progress.directories_processed, 3);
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
