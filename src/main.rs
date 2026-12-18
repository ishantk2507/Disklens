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
            eprintln!("Usage: disklens <directory> [workers] [limit]");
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

    let limit = match args.next() {
        Some(value) => match value.to_str().and_then(|v| v.parse::<usize>().ok()) {
            Some(n) => n,
            None => {
                eprintln!("Expected a nonnegative result limit");
                return ExitCode::FAILURE;
            }
        },
        None => 10,
    };
    if args.next().is_some() {
        eprintln!("Usage: disklens <directory> [workers] [limit]");
        return ExitCode::FAILURE;
    }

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
    let mut index = match result {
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
    let aggregation_start = Instant::now();
    index.aggregate_sizes();
    let aggregation_elapsed = aggregation_start.elapsed();
    let stats = &index.stats;
    if let Some(root) = index.directories.first() {
        println!("Root files only: {} logical bytes", root.direct_bytes);
        println!(
            "Root including subdirectories: {} logical bytes",
            root.subtree_bytes
        );
    }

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

    println!("Directory aggregation elapsed: {aggregation_elapsed:.2?}");
    let report = index.breakdown();
    println!("\nStorage by type (logical bytes)");
    for (category, usage) in report.categories {
        println!(
            "{:>15}  {:>8} files  {category:?}",
            usage.bytes, usage.files
        );
    }
    if limit > 0 {
        let mut extensions: Vec<_> = report.extensions.into_iter().collect();
        extensions.sort_unstable_by(|(a, left), (b, right)| {
            right.bytes.cmp(&left.bytes).then_with(|| a.cmp(b))
        });
        println!("\nLargest extensions (logical bytes)");
        for (ext, usage) in extensions.into_iter().take(limit) {
            let label = if ext.is_empty() {
                "(no extension)".to_owned()
            } else {
                format!(".{}", ext.to_string_lossy())
            };
            println!("{:>15}  {:>8} files  {label}", usage.bytes, usage.files);
        }

        println!("\nLargest files (logical bytes)");
        for (size, file) in index.largest_files(limit) {
            println!("{size:>15}  {}", file.display());
        }
        println!("\nLargest subdirectories (recursive logical bytes)");
        for (size, dir) in index.largest_directories(limit) {
            println!("{size:>15}  {}", dir.display());
        }
    }
    ExitCode::SUCCESS
}
