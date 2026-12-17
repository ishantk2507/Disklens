mod models;
mod parallel;
mod scanner;

use std::env;
use std::path::PathBuf;
use std::process::ExitCode;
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

    if !path.is_dir() {
        eprintln!("Invalid directory");
        return ExitCode::FAILURE;
    }

    let start_time = Instant::now();
    let index = match parallel::scan_parallel(&path, num_workers) {
        Ok(index) => index,
        Err(error) => {
            eprintln!("Scan failed: {error}");
            return ExitCode::FAILURE;
        }
    };
    let elapsed = start_time.elapsed();
    let stats = &index.stats;

    println!("Scanning: {}", path.display());
    println!("Workers: {}", num_workers);
    println!("Files: {}", stats.files);
    println!("Directories: {}", stats.directories);
    println!("Total bytes: {}", stats.total_bytes);
    println!("Errors: {}", stats.errors);
    println!("Skipped links: {}", stats.skipped_links);

    println!(
        "Indexed directories (including root): {}",
        index.directories.len()
    );
    println!("Scan and merge elapsed: {:.2?}", elapsed);

    ExitCode::SUCCESS
}
