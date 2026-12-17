mod models;
mod parallel;
mod scanner;

use std::env;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

fn main() -> ExitCode {
    let path = match env::args_os().nth(1) {
        Some(path) => PathBuf::from(path),
        None => {
            eprintln!("Usage: disklens <directory>");
            return ExitCode::FAILURE;
        }
    };

    if !path.is_dir() {
        eprintln!("Error: Invalid or inaccessible directory.");
        return ExitCode::FAILURE;
    }

    let start_time = Instant::now();
    let stats = parallel::scan_parallel(
        &path,
        env::args()
            .nth(2)
            .and_then(|arg| arg.parse::<usize>().ok())
            .unwrap_or(4),
    );
    let duration = start_time.elapsed();

    let total_entries = stats.files + stats.directories;

    println!("Scanning: {}", path.display());
    println!("Files: {}", stats.files);
    println!("Directories: {}", stats.directories);
    println!("Total bytes: {}", stats.total_bytes);
    println!("Errors: {}", stats.errors);
    println!("Skipped links: {}", stats.skipped_links);
    println!("Elapsed: {:.2?}", duration);

    println!(
        "Throughput: {:.0} entries/sec",
        total_entries as f64 / duration.as_secs_f64()
    );

    ExitCode::SUCCESS
}
