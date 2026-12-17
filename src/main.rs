mod models;
mod parallel;
mod scanner;

use std::env;
use std::io::{self, IsTerminal};
use std::path::PathBuf;
use std::process::ExitCode;
use std::thread;
use std::time::Duration;
use std::time::Instant;

fn main() -> ExitCode {
    let mut args = env::args_os().skip(1);

    let path = match args.next() {
        Some(path) => PathBuf::from(path),
        None => {
            eprintln!("Usage: disklens <directory> [workers]");
            return ExitCode::FAILURE;
        }
    };

    let num_workers = match args.next() {
        Some(value) => match value.to_str().and_then(|v| v.parse::<usize>().ok()) {
            Some(n) if n > 0 => n,
            _ => {
                eprintln!("Invalid worker count");
                return ExitCode::FAILURE;
            }
        },
        None => 12,
    };

    if let Err(error) = scanner::validate_root(&path) {
        eprintln!("Cannot scan {}: {error}", path.display());
        return ExitCode::FAILURE;
    }

    let (job, control) = parallel::ScanJob::new(&path);
    if io::stdin().is_terminal() {
        eprintln!("Press Enter to cancel.");
        let input = control.clone();
        thread::spawn(move || {
            if matches!(io::stdin().read_line(&mut String::new()), Ok(n) if n > 0) {
                input.cancel();
            }
        });
    }
    let (done, receiver) = std::sync::mpsc::channel::<()>();
    let reporter = thread::spawn(move || {
        while let Err(std::sync::mpsc::RecvTimeoutError::Timeout) =
            receiver.recv_timeout(Duration::from_millis(500))
        {
            let p = control.progress();
            eprintln!(
                "Scanning... {} files, {} directories processed, {} logical bytes",
                p.files, p.directories_processed, p.logical_bytes
            );
        }
    });
    let start_time = Instant::now();
    let result = job.run(num_workers);
    let elapsed = start_time.elapsed();
    drop(done);
    let _ = reporter.join();
    let index = match result {
        Err(error) if error.kind() == io::ErrorKind::Interrupted => {
            eprintln!("Scan cancelled.");
            return ExitCode::FAILURE;
        }
        Ok(index) => index,
        Err(error) => {
            eprintln!("Scan failed: {error}");
            return ExitCode::FAILURE;
        }
    };
    let stats = &index.stats;

    println!("Scanning: {}", path.display());
    println!("Workers: {}", num_workers);
    println!("Files: {}", stats.files);
    println!("Directories: {}", stats.directories);
    println!("Total bytes: {}", stats.total_bytes);
    println!("Errors: {}", stats.errors);
    println!("Skipped links and reparse points: {}", stats.skipped_links);

    println!(
        "Indexed directories (including root): {}",
        index.directories.len()
    );
    println!("Scan and merge elapsed: {:.2?}", elapsed);

    ExitCode::SUCCESS
}
