#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod association;
mod cleaner;
mod cleanup;
mod duplicates;
mod health;
mod insights;
mod maintenance;
mod models;
mod parallel;
mod placement;
mod query;
mod recycle;
mod scanner;
mod smart;
use models::ScanIndex;
use serde_json::{Value as V, json};
use std::{
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};
use windows::{Win32::Storage::FileSystem::*, core::HSTRING};

#[derive(Default)]
struct Session {
    maintenance: Option<maintenance::Plan>,
    index: ScanIndex,
    report: duplicates::Report,
    generation: u64,
}
static DATA: Mutex<Option<Session>> = Mutex::new(None);
static CONTROL: Mutex<Option<parallel::ScanControl>> = Mutex::new(None);
static CANCEL: AtomicBool = AtomicBool::new(false);
fn drives() -> V {
    let mut out = vec![];
    for i in 0..26 {
        if unsafe { GetLogicalDrives() } & (1 << i) == 0 {
            continue;
        }
        let path = format!("{}:\\", (b'A' + i) as char);
        let s = HSTRING::from(&path);
        let (mut total, mut free) = (0, 0);
        unsafe {
            if matches!(GetDriveTypeW(&s), 2 | 3)
                && GetDiskFreeSpaceExW(&s, None, Some(&mut total), Some(&mut free)).is_ok()
            {
                let system = std::env::var("SystemDrive")
                    .is_ok_and(|drive| path[..2].eq_ignore_ascii_case(&drive));
                out.push(json!({"path":path,"total":total,"free":free,"system":system}));
            }
        }
    }
    json!(out)
}
fn name(p: &Path) -> String {
    p.file_name()
        .unwrap_or(p.as_os_str())
        .to_string_lossy()
        .into_owned()
}
fn handle(action: &str, a: V) -> Result<V, String> {
    match action {
        "opener" => {
            return Ok(json!(association::opener(Path::new(
                a["path"].as_str().unwrap_or("")
            ))));
        }
        "drives" => return Ok(drives()),
        "smart" => {
            let drive = a["drive"].as_str().unwrap_or("");
            return Ok(if drive.len() == 1 {
                smart::sample(drive.as_bytes()[0] as char).unwrap_or(V::Null)
            } else {
                V::Null
            });
        }
        "health" => return Ok(health::query(a["drive"].as_str().unwrap_or("")).unwrap_or(V::Null)),
        "location" => {
            let raw = a["path"]
                .as_str()
                .unwrap_or("")
                .trim()
                .trim_matches('"')
                .replace('/', "\\");
            let path = PathBuf::from(&raw);
            if !matches!(path.components().next(),Some(std::path::Component::Prefix(p)) if matches!(p.kind(),std::path::Prefix::Disk(_)))
                || !path.is_absolute()
                || raw[2..].contains(':')
                || raw.split('\\').any(|v| matches!(v, "." | ".."))
            {
                return Err("Enter a full local drive or folder path.".into());
            }
            if !drives().as_array().unwrap().iter().any(|d| {
                d["path"]
                    .as_str()
                    .is_some_and(|p| p.eq_ignore_ascii_case(&raw[..3]))
            }) {
                return Err("Connect a local drive first.".into());
            }
            scanner::validate_root(&path).map_err(|e| e.to_string())?;
            return Ok(json!(path.components().collect::<PathBuf>()));
        }
        "folder" => return Ok(json!(rfd::FileDialog::new().pick_folder())),
        "cancel" => {
            CANCEL.store(true, Ordering::Relaxed);
            if let Some(c) = CONTROL.lock().unwrap().as_ref() {
                c.cancel()
            }
            return Ok(V::Null);
        }
        "progress" => {
            return Ok(CONTROL
                .lock()
                .unwrap()
                .as_ref()
                .map(|c| {
                    let p = c.progress();
                    json!([p.files, p.directories_processed, p.logical_bytes])
                })
                .unwrap_or_default());
        }
        _ => (),
    }
    let mut lock = DATA.lock().map_err(|_| "Restart DiskLens")?;
    let s = lock.get_or_insert_with(Session::default);
    if action == "scan" {
        CANCEL.store(false, Ordering::Relaxed);
        let path = PathBuf::from(a["path"].as_str().ok_or("Choose a folder")?);
        if !path.is_absolute()
            || path
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return Err("Choose an absolute path".into());
        }
        scanner::validate_root(&path).map_err(|e| e.to_string())?;
        s.maintenance = None;
        s.index = ScanIndex::default();
        s.report = Default::default();
        let (job, control) = parallel::ScanJob::new(&path);
        *CONTROL.lock().unwrap() = Some(control);
        let start = Instant::now();
        let result = job.run(a["workers"].as_u64().unwrap_or(12).clamp(1, 64) as usize);
        *CONTROL.lock().unwrap() = None;
        let mut index = result.map_err(|e| e.to_string())?;
        index.aggregate_sizes();
        let elapsed = start.elapsed().as_millis();
        let stats = &index.stats;
        let breakdown = index.breakdown();
        let mut ext: Vec<_> = breakdown.extensions.into_iter().collect();
        ext.sort_unstable_by(|a, b| b.1.bytes.cmp(&a.1.bytes).then_with(|| a.0.cmp(&b.0)));
        let extensions: Vec<_> = ext
            .iter()
            .take(9)
            .map(|(k, v)| json!([k.to_string_lossy(), v.bytes, v.files]))
            .collect();
        let types: Vec<_> = breakdown
            .categories
            .into_iter()
            .map(|(k, v)| json!([format!("{k:?}"), v.bytes, v.files]))
            .collect();
        let insight = insights::summary(&index);
        let answer = json!({"apps":insight["apps"],"reviews":insight["reviews"],"largest":insight["largest"],"path":path,"bytes":stats.total_bytes,"files":stats.files,"dirs":stats.directories,"errors":stats.errors,"links":stats.skipped_links,"types":types,"extensions":extensions,"ms":elapsed,"generation":s.generation+1});
        *s = Session {
            index,
            maintenance: None,
            report: Default::default(),
            generation: s.generation + 1,
        };
        return Ok(answer);
    }
    if s.index.directories.is_empty() || a["generation"].as_u64() != Some(s.generation) {
        return Err("Scan again to refresh results".into());
    }
    let dirs = &s.index.directories;
    let path = Path::new(a["path"].as_str().unwrap_or(""));
    let offset = a["offset"].as_u64().unwrap_or(0) as usize;
    match action {
        "prepare" => {
            let plan = maintenance::Plan::prepare(&s.index)?;
            let v = plan.preview();
            s.maintenance = Some(plan);
            Ok(v)
        }
        "maintain" => {
            let v = s
                .maintenance
                .as_ref()
                .ok_or("Refresh the preview")?
                .confirm(&a)?;
            if v["cancelled"] != true {
                s.index = Default::default();
                s.report = Default::default();
                s.maintenance = None;
            }
            Ok(v)
        }
        "list" => query::list(&s.index, path, &a, offset),
        "reveal" => {
            if !dirs.iter().any(|d| {
                d.path == path
                    || (Some(d.path.as_path()) == path.parent()
                        && d.files.iter().any(|f| f.path == path))
            }) {
                return Err("File is outside this scan".into());
            }
            let parent = path.parent().unwrap_or(path);
            scanner::validate_root(parent).map_err(|e| e.to_string())?;
            if path.symlink_metadata().is_err() {
                return Err("File no longer exists".into());
            }
            let windows = std::env::var_os("SystemRoot").ok_or("Cannot find Explorer")?;
            std::process::Command::new(PathBuf::from(windows).join("explorer.exe"))
                .arg("/select,")
                .arg(path)
                .spawn()
                .map_err(|e| e.to_string())?;
            Ok(V::Null)
        }
        "duplicates" | "groups" | "recycle" => {
            if action == "duplicates" {
                CANCEL.store(false, Ordering::Relaxed);
                s.report = duplicates::find(&s.index, &CANCEL)?;
            }
            cleaner::page(s, action, &a, offset)
        }
        _ => Err("Unknown command".into()),
    }
}
#[tauri::command]
async fn request(action: String, args: V) -> Result<V, String> {
    tauri::async_runtime::spawn_blocking(move || handle(&action, args))
        .await
        .map_err(|e| e.to_string())?
}
fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![request, placement::notch])
        .run(tauri::generate_context!())
        .expect("Desktop startup failed");
}

#[cfg(test)]
mod desktop_tests {
    use super::*;

    #[test]
    fn location_validation() {
        for invalid in [
            "relative",
            r"C:\..\Windows",
            r"\\example\share",
            r"C:\file:stream",
        ] {
            assert!(handle("location", json!({"path":invalid})).is_err());
        }
        let here = std::env::current_dir().unwrap();
        assert_eq!(
            handle("location", json!({"path":here})).unwrap(),
            json!(here)
        );
    }

    #[test]
    fn query_and_duplicate_workflow() {
        let root = std::env::temp_dir().join(format!("dl-ui-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        for file in ["first.PDF", "second.pdf", "third.txt"] {
            std::fs::write(root.join(file), b"sample").unwrap();
        }
        let summary = handle("scan", json!({"path":root,"workers":2})).unwrap();
        let generation = &summary["generation"];
        assert_eq!(summary["bytes"], 18);
        assert_eq!(summary["largest"].as_array().unwrap().len(), 3);
        assert_eq!(summary["largest"][0]["size"], 6);
        assert_eq!(summary["apps"][0][1], 18);
        let empty = handle(
            "list",
            json!({"generation":generation,"scope":"files","app":"No match"}),
        )
        .unwrap();
        assert_eq!(empty["count"], 0);
        assert!(
            handle(
                "reveal",
                json!({"generation":generation,"path":"C:\\Windows\\System32"})
            )
            .is_err()
        );
        let list=handle("list",json!({"generation":generation,"scope":"files","query":"SECOND","ext":"pdf","min":5,"max":6})).unwrap();
        assert_eq!(list["count"], 1);
        let tail = handle(
            "list",
            json!({"generation":generation,"scope":"files","offset":2,"reverse":true}),
        )
        .unwrap();
        assert_eq!(tail["rows"][0]["name"], "first.PDF");
        let report = handle("duplicates", json!({"generation":generation})).unwrap();
        assert_eq!(report["count"], 1);
        assert_eq!(report["total"], 0);
        assert!(
            report["groups"][0]
                .as_array()
                .unwrap()
                .iter()
                .all(|r| r["allowed"] == false)
        );
        assert!(handle("recycle", json!({"generation":generation,"ids":[0]})).is_err());
        for file in ["first.PDF", "second.pdf", "third.txt"] {
            std::fs::remove_file(root.join(file)).unwrap();
        }
        std::fs::remove_dir(root).unwrap();
    }

    #[test]
    #[ignore = "run manually for a local benchmark"]
    fn benchmark_fixture() {
        let root = std::env::temp_dir().join(format!("dl-bench-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        for i in 0..512u32 {
            let mut bytes = vec![0u8; 65536];
            bytes[65532..].copy_from_slice(&(i / 2).to_le_bytes());
            std::fs::write(root.join(i.to_string()), bytes).unwrap();
        }
        let t = Instant::now();
        let mut idx = parallel::ScanJob::new(&root).0.run(12).unwrap();
        idx.aggregate_sizes();
        let scan = t.elapsed();
        let t = Instant::now();
        let report = duplicates::find(&idx, &AtomicBool::new(false)).unwrap();
        println!(
            "512 files, scan+aggregate {scan:?}, duplicate pass {:?}, {} groups",
            t.elapsed(),
            report.groups.len()
        );
        assert_eq!(report.groups.len(), 256);
        for i in 0..512u32 {
            std::fs::remove_file(root.join(i.to_string())).unwrap();
        }
        std::fs::remove_dir(root).unwrap();
    }
}
