use crate::models::ScanStats;
use crate::scanner::scan_directory;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;

struct WorkState {
    stack: Vec<PathBuf>,
    active_workers: usize,
}

type SharedState = Arc<(Mutex<WorkState>, Condvar)>;

pub fn scan_parallel(root: &Path, num_workers: usize) -> ScanStats {
    let work_state = WorkState {
        stack: vec![root.to_path_buf()],
        active_workers: 0,
    };

    assert!(
        num_workers > 0,
        "Number of workers must be greater than zero."
    );

    let shared = SharedState::new((Mutex::new(work_state), Condvar::new()));

    let mut handles = Vec::new();

    for worker_id in 0..num_workers {
        let worker_shared = Arc::clone(&shared);

        let handle = thread::spawn(move || {
            println!("Worker {} started ", worker_id);

            worker(worker_shared)
        });

        handles.push(handle);
    }

    let mut total_stats = ScanStats::default();

    for handle in handles {
        let local_stats = handle.join().unwrap();
        total_stats.merge(&local_stats);
    }

    total_stats
}

fn worker(shared: SharedState) -> ScanStats {
    let mut stats = ScanStats::default();

    while let Some(path) = acquire_work(&shared) {
        let result = scan_directory(&path);

        stats.merge(&result.stats);

        complete_work(&shared, result.subdirectories);
    }

    stats
}

fn acquire_work(shared: &SharedState) -> Option<PathBuf> {
    let (mutex, cvar) = shared.as_ref();

    let mut state = mutex.lock().unwrap();

    loop {
        if let Some(path) = state.stack.pop() {
            state.active_workers += 1;
            return Some(path);
        }

        if state.active_workers == 0 {
            return None;
        }
        state = cvar.wait(state).unwrap();
    }
}

fn complete_work(shared: &SharedState, subdirs: Vec<PathBuf>) {
    let (mutex, cvar) = shared.as_ref();

    let mut state = mutex.lock().unwrap();

    state.stack.extend(subdirs);
    state.active_workers -= 1;

    cvar.notify_all();
}
