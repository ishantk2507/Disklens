//! Suggest only recognized generated files and aged local temp files.
//! A plan is server-side. The UI selects indexes, never file paths.
use crate::{models::ScanIndex, recycle, scanner};
use serde_json::{Value, json};
use std::{
    fs::File,
    io::Read,
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, SystemTime},
};
use windows::Win32::{
    Foundation::{CloseHandle, ERROR_NO_MORE_FILES, HANDLE},
    Storage::FileSystem::*,
    System::Diagnostics::ToolHelp::*,
};

#[derive(Default, Copy, Clone)]
struct Active {
    chrome: bool,
    edge: bool,
    cargo: bool,
}
impl Active {
    fn detect() -> Self {
        Self::query().unwrap_or(Self {
            chrome: true,
            edge: true,
            cargo: true,
        })
    }
    fn query() -> windows_core::Result<Self> {
        let mut active = Self::default();
        unsafe {
            let handle = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)?;
            let mut entry = PROCESSENTRY32W {
                dwSize: size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            let mut next = Process32FirstW(handle, &mut entry);
            while next.is_ok() {
                let end = entry
                    .szExeFile
                    .iter()
                    .position(|x| *x == 0)
                    .unwrap_or(entry.szExeFile.len());
                match String::from_utf16_lossy(&entry.szExeFile[..end])
                    .to_ascii_lowercase()
                    .as_str()
                {
                    "chrome.exe" => active.chrome = true,
                    "msedge.exe" => active.edge = true,
                    "cargo.exe" | "rustc.exe" => active.cargo = true,
                    _ => {}
                }
                next = Process32NextW(handle, &mut entry);
            }
            CloseHandle(handle)?;
            if let Err(e) = next
                && e.code() != ERROR_NO_MORE_FILES.to_hresult()
            {
                return Err(e);
            }
        }
        Ok(active)
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, Ord, PartialOrd)]
enum Kind {
    Chrome,
    Edge,
    Cargo,
    Python,
    Temp,
}
impl Kind {
    fn label(self) -> &'static str {
        match self {
            Self::Chrome => "Chrome cache",
            Self::Edge => "Edge cache",
            Self::Cargo => "Rust build cache",
            Self::Python => "Python bytecode",
            Self::Temp => "Temporary files",
        }
    }
    fn blocked(self, a: Active) -> bool {
        match self {
            Self::Chrome => a.chrome,
            Self::Edge => a.edge,
            Self::Cargo => a.cargo,
            _ => false,
        }
    }
}
fn marker(path: &Path) -> bool {
    path.symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.file_attributes() & 0x400 == 0)
}
fn kind(home: &Path, path: &Path) -> Option<Kind> {
    let rel = path.strip_prefix(home).ok()?;
    let raw = rel.to_str()?.to_ascii_lowercase();
    let parts: Vec<_> = raw.split('\\').collect();
    if parts
        .iter()
        .any(|s| s.starts_with('.') || s.is_empty() || s.contains(':'))
    {
        return None;
    }
    let name = *parts.last()?;
    match parts.as_slice() {
        ["appdata", "local", "temp", f] if f.ends_with(".tmp") => return Some(Kind::Temp),
        [
            "appdata",
            "local",
            vendor,
            browser,
            "user data",
            profile,
            "cache",
            "cache_data",
            file,
        ] => {
            if *profile != "default"
                && !profile
                    .strip_prefix("profile ")
                    .is_some_and(|v| v.parse::<u32>().is_ok())
            {
                return None;
            }
            let (key, suffix) = file.split_once('_')?;
            if key.len() != 16
                || !key.bytes().all(|b| b.is_ascii_hexdigit())
                || !matches!(suffix, "0" | "1" | "s")
            {
                return None;
            }
            return match (*vendor, *browser) {
                ("google", "chrome") => Some(Kind::Chrome),
                ("microsoft", "edge") => Some(Kind::Edge),
                _ => None,
            };
        }
        _ => {}
    }
    if !matches!(
        parts[0],
        "documents" | "desktop" | "projects" | "source" | "repos" | "code" | "dev"
    ) || parts.iter().any(|p| {
        matches!(
            *p,
            "node_modules"
                | "appdata"
                | "steamapps"
                | "site-packages"
                | "venv"
                | "windows"
                | "program files"
        )
    }) {
        return None;
    }
    let parent = path.parent()?;
    if parts.ends_with(&["__pycache__", name]) && name.ends_with(".pyc") {
        scanner::validate_root(parent).ok()?;
        let (stem, tag) = name.strip_suffix(".pyc")?.rsplit_once(".cpython-")?;
        if !stem.is_empty()
            && tag.parse::<u16>().is_ok()
            && marker(&parent.parent()?.join(format!("{stem}.py")))
        {
            return Some(Kind::Python);
        }
    }
    if parts.len() < 7 {
        return None;
    }
    let tail = &parts[parts.len() - 6..];
    if !matches!(
        tail,
        ["target", "debug" | "release", "incremental", _, _, _]
    ) || !tail[4].starts_with("s-")
    {
        return None;
    }
    if !matches!(
        name,
        "query-cache.bin" | "dep-graph.bin" | "work-products.bin"
    ) && !name
        .strip_suffix(".o")
        .is_some_and(|s| s.len() >= 16 && s.bytes().all(|c| c.is_ascii_alphanumeric()))
    {
        return None;
    }
    scanner::validate_root(parent).ok()?;
    let target = path.ancestors().nth(5)?;
    let tag = target.join("CACHEDIR.TAG");
    if !marker(&target.parent()?.join("Cargo.toml")) || !marker(&tag) {
        return None;
    }
    let mut head = [0; 43];
    File::options()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(tag)
        .ok()?
        .read_exact(&mut head)
        .ok()?;
    (head == *b"Signature: 8a477f597d28d172789f06886806bc55").then_some(Kind::Cargo)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Stamp {
    volume: u32,
    id: u64,
    created: u64,
    modified: SystemTime,
    size: u64,
    allocated: u64,
}
fn stamp(path: &Path, kind: Kind) -> Option<Stamp> {
    scanner::validate_root(path.parent()?).ok()?;
    let f = File::options()
        .read(true)
        .share_mode(0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(path)
        .ok()?;
    let m = f.metadata().ok()?;
    if !m.is_file()
        || m.len() == 0
        || m.file_attributes() & (0x1 | 0x2 | 0x4 | 0x400 | 0x1000 | 0x4000) != 0
    {
        return None;
    }
    let modified = m.modified().ok()?;
    let days = if kind == Kind::Temp { 14 } else { 1 };
    if modified.elapsed().ok()? < Duration::from_secs(days * 86400) {
        return None;
    }
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    let mut stdinfo = FILE_STANDARD_INFO::default();
    unsafe {
        let h = HANDLE(f.as_raw_handle());
        GetFileInformationByHandle(h, &mut info).ok()?;
        GetFileInformationByHandleEx(
            h,
            FileStandardInfo,
            (&mut stdinfo as *mut FILE_STANDARD_INFO).cast(),
            size_of::<FILE_STANDARD_INFO>() as u32,
        )
        .ok()?;
    }
    let id = ((info.nFileIndexHigh as u64) << 32) | info.nFileIndexLow as u64;
    if info.nNumberOfLinks != 1 || id == 0 || stdinfo.AllocationSize <= 0 {
        return None;
    }
    Some(Stamp {
        volume: info.dwVolumeSerialNumber,
        id,
        created: m.creation_time(),
        modified,
        size: m.len(),
        allocated: stdinfo.AllocationSize as u64,
    })
}
struct Candidate {
    path: PathBuf,
    stamp: Stamp,
    kind: Kind,
}
static NEXT: AtomicU64 = AtomicU64::new(1);
pub struct Plan {
    token: u64,
    home: PathBuf,
    files: Vec<Candidate>,
    blocked: usize,
    active: Active,
}
impl Plan {
    pub fn prepare(index: &ScanIndex) -> Result<Self, String> {
        let home = std::env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .ok_or("No Windows profile")?;
        scanner::validate_root(&home).map_err(|e| e.to_string())?;
        Ok(Self::build(index, home, Active::detect()))
    }
    fn build(index: &ScanIndex, home: PathBuf, active: Active) -> Self {
        let mut files = vec![];
        let mut blocked = 0;
        let mut blocked_apps = Active::default();
        for dir in &index.directories {
            // Avoid allocating and parsing a relative path per ordinary user file.
            // kind() still validates the entire path for every potential match.
            let Some(leaf) = dir.path.file_name().and_then(|v| v.to_str()) else {
                continue;
            };
            if !(leaf.eq_ignore_ascii_case("temp")
                || leaf.eq_ignore_ascii_case("cache_data")
                || leaf.eq_ignore_ascii_case("__pycache__")
                || leaf.get(..2).is_some_and(|s| s.eq_ignore_ascii_case("s-")))
                || !dir.path.starts_with(&home)
            {
                continue;
            }
            for f in &dir.files {
                if f.size == 0
                    || !f
                        .modified_at
                        .and_then(|t| t.elapsed().ok())
                        .is_some_and(|a| a.as_secs() >= 86400)
                {
                    continue;
                }
                let Some(k) = kind(&home, &f.path) else {
                    continue;
                };
                if k.blocked(active) {
                    match k {
                        Kind::Chrome => blocked_apps.chrome = true,
                        Kind::Edge => blocked_apps.edge = true,
                        Kind::Cargo => blocked_apps.cargo = true,
                        _ => {}
                    }
                    blocked += 1;
                    continue;
                }
                if let Some(current) = stamp(&f.path, k)
                    && current.size == f.size
                    && Some(current.modified) == f.modified_at
                {
                    files.push(Candidate {
                        path: f.path.clone(),
                        stamp: current,
                        kind: k,
                    })
                }
            }
        }
        files
            .sort_unstable_by_key(|f| (f.kind == Kind::Temp, std::cmp::Reverse(f.stamp.allocated)));
        Self {
            token: NEXT.fetch_add(1, Ordering::Relaxed),
            home,
            files,
            blocked,
            active: blocked_apps,
        }
    }
    pub fn preview(&self) -> Value {
        let rows:Vec<_>=self.files.iter().enumerate().map(|(id,f)|json!({"id":id,"path":f.path.to_string_lossy(),"kind":f.kind.label(),"bytes":f.stamp.allocated})).collect();
        let active = [
            (self.active.chrome, "Chrome"),
            (self.active.edge, "Edge"),
            (self.active.cargo, "Rust builds"),
        ]
        .into_iter()
        .filter_map(|(on, label)| on.then_some(label))
        .collect::<Vec<_>>();
        json!({"token":self.token,"files":rows,"blocked":self.blocked,"active":active})
    }
    fn selection(&self, a: &Value) -> Result<Vec<usize>, String> {
        if a["token"].as_u64() != Some(self.token) {
            return Err("Refresh the cleanup preview".into());
        }
        let ids = a["ids"].as_array().ok_or("Missing selection")?;
        let mut selected = ids
            .iter()
            .map(|v| {
                v.as_u64()
                    .and_then(|n| usize::try_from(n).ok())
                    .filter(|&i| i < self.files.len())
                    .ok_or("Invalid selection")
            })
            .collect::<Result<Vec<_>, _>>()?;
        selected.sort_unstable();
        selected.dedup();
        if selected.is_empty() || selected.len() != ids.len() {
            return Err("Invalid selection".into());
        }
        Ok(selected)
    }
    pub fn confirm(&self, a: &Value) -> Result<Value, String> {
        let ids = self.selection(a)?;
        let bytes: u64 = ids.iter().map(|&i| self.files[i].stamp.allocated).sum();
        let labels = ids
            .iter()
            .map(|&i| self.files[i].kind.label())
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>()
            .join(", ");
        let accepted=rfd::MessageDialog::new().set_title("DiskLens · Confirm cleanup")
 .set_description(format!("Move {} files ({:.1} MiB) to the Windows Recycle Bin?\n\n{}\n\nCaches may regenerate. Builds may take longer. Old temporary files can still be needed. Space stays occupied until you empty the bin separately.",ids.len(),bytes as f64/1048576.,labels))
 .set_buttons(rfd::MessageButtons::YesNo).show();
        if accepted != rfd::MessageDialogResult::Yes {
            return Ok(json!({"cancelled":true}));
        }
        Ok(self.apply(&ids, Active::detect))
    }
    fn apply(&self, ids: &[usize], active: fn() -> Active) -> Value {
        let mut moved = 0;
        for chunk in ids.chunks(64) {
            let running = active();
            let mut tasks = vec![];
            for &id in chunk {
                let f = &self.files[id];
                let home = self.home.clone();
                let k = f.kind;
                let expected = f.stamp;
                if k.blocked(running) {
                    continue;
                }
                let check: recycle::Check =
                    Arc::new(move |p| stamp(p, k) == Some(expected) && kind(&home, p) == Some(k));
                if check(&f.path) {
                    tasks.push((f.path.clone(), check))
                }
            }
            moved += recycle::batch(&tasks).unwrap_or(0);
        }
        json!({"moved":moved,"skipped":ids.len()-moved})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    fn write(path: &Path, old: bool) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut f = File::create_new(path).unwrap();
        use std::io::Write;
        f.write_all(&[0x53; 8192]).unwrap();
        if old {
            f.set_modified(SystemTime::now() - Duration::from_secs(86400 * 20))
                .unwrap()
        }
    }
    fn fixture() -> (PathBuf, Vec<PathBuf>, ScanIndex) {
        let root = std::env::current_dir()
            .unwrap()
            .join("target")
            .join(format!(
                "DL23-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(SystemTime::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
        fs::create_dir(&root).unwrap();
        let paths: Vec<_> = [
            r"AppData\Local\Temp\probe.tmp",
            r"AppData\Local\Google\Chrome\User Data\Default\Cache\Cache_Data\a0b1c2d3e4f5a6b7_0",
            r"Documents\Example\target\debug\incremental\demo-123\s-probe\dep-graph.bin",
            r"Projects\hello\__pycache__\main.cpython-312.pyc",
            r"AppData\Local\Temp\changed.tmp",
            r"AppData\Local\Temp\locked.tmp",
            r"AppData\Local\Temp\unselected.tmp",
            r"AppData\Local\Temp\important.pdf",
            r"AppData\Local\Temp\sub\file.tmp",
            r"AppData\Local\Google\Chrome\User Data\Default\Cache\Cache_Data\index",
            r"AppData\Local\Google\Chrome\User Data\Default\Cookies",
            r"Documents\Example\target\release\product.exe",
            r"Projects\hello\__pycache__\only.cpython-312.pyc",
            r"Projects\hello\main.py",
            r"Documents\Example\Cargo.toml",
            r"AppData\Local\Temp\linked.tmp",
            r"AppData\Local\Temp\recent.tmp",
        ]
        .map(|s| root.join(s))
        .into_iter()
        .collect();
        for (i, p) in paths.iter().enumerate() {
            write(p, i != 16)
        }
        fs::hard_link(&paths[15], root.join("second.tmp")).unwrap();
        fs::write(
            root.join(r"Documents\Example\target\CACHEDIR.TAG"),
            b"Signature: 8a477f597d28d172789f06886806bc55",
        )
        .unwrap();
        let index = crate::parallel::ScanJob::new(&root).0.run(3).unwrap();
        (root, paths, index)
    }
    #[test]
    fn preview_rules_and_stale_selections() {
        let (root, _, index) = fixture();
        let plan = Plan::build(
            &index,
            root.clone(),
            Active {
                chrome: true,
                cargo: true,
                edge: true,
            },
        );
        assert_eq!(plan.blocked, 2);
        assert_eq!(plan.preview()["active"], json!(["Chrome", "Rust builds"]));
        assert_eq!(plan.files.len(), 5);
        assert!(
            plan.selection(&json!({"token":plan.token,"ids":[1,1]}))
                .is_err()
        );
        assert!(
            plan.selection(&json!({"token":plan.token+1,"ids":[0]}))
                .is_err()
        );
        assert!(
            plan.selection(&json!({"token":plan.token,"ids":[50]}))
                .is_err()
        );
        assert!(
            root.starts_with(std::env::current_dir().unwrap().join("target"))
                && root
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("DL23-")
        );
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    #[ignore = "moves four generated fixtures into the real Windows Recycle Bin"]
    fn live_mixed_batch() {
        let (root, paths, index) = fixture();
        println!("Fixture {}", root.display());
        let plan = Plan::build(&index, root, Active::default());
        assert_eq!(plan.files.len(), 7);
        let ids: Vec<_> = plan
            .files
            .iter()
            .enumerate()
            .filter(|(_, f)| f.path != paths[6])
            .map(|(i, _)| i)
            .collect();
        fs::write(&paths[4], b"changed").unwrap();
        let _locked = File::options()
            .read(true)
            .share_mode(0)
            .open(&paths[5])
            .unwrap();
        let result = plan.apply(&ids, Active::default);
        println!("Batch {result}");
        for (i, p) in paths.iter().enumerate() {
            assert_eq!(p.exists(), i >= 4, "{}", p.display())
        }
        assert_eq!(result["moved"], 4);
        assert_eq!(result["skipped"], 2);
    }
}
