//! Read-only storage reports. These rows are never accepted as cleanup IDs.
use crate::{
    association,
    models::{FileRecord, ScanIndex},
};
use serde_json::{Value, json};
use std::{collections::HashMap, path::Path, time::Duration};

pub fn app(f: &FileRecord) -> String {
    association::owner(&f.path).map_or_else(|| "Unidentified".into(), |v| v.0)
}

fn advice(f: &FileRecord, home: &Path) -> Option<(&'static str, &'static str)> {
    let p = f
        .path
        .strip_prefix(home)
        .ok()?
        .to_string_lossy()
        .to_ascii_lowercase();
    let old = |days: u64| {
        f.modified_at
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age >= Duration::from_secs(days * 86400))
    };
    if p.starts_with(r"appdata\local\temp\") && old(14) {
        return Some((
            "Temporary files · 14+ days",
            "Use Windows Storage settings to review temporary files. Some may still be in use.",
        ));
    }
    if (p.starts_with(r"appdata\local\google\chrome\user data\")
        || p.starts_with(r"appdata\local\microsoft\edge\user data\"))
        && p.contains(r"\cache\cache_data\")
    {
        return Some((
            "Browser caches",
            "Clear cached images and files in the browser. Keep passwords and cookies.",
        ));
    }
    if p.contains(r"\target\debug\")
        || p.contains(r"\target\release\")
        || p.contains(r"\__pycache__\")
        || p.contains(r"\.next\cache\")
    {
        return Some((
            "Possible build output",
            "Check the project and keep any published builds. Use the project's clean tools.",
        ));
    }
    if p.contains(r"\node_modules\") {
        return Some((
            "Node.js dependencies",
            "Review inactive projects. Check the package manifest, lockfile and access to dependencies before rebuilding.",
        ));
    }
    if p.starts_with(r"downloads\") && old(90) {
        if matches!(
            f.path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase()
                .as_str(),
            "exe" | "msi" | "msix"
        ) {
            return Some((
                "Older installers",
                "Check that you can reinstall the software and still have its license.",
            ));
        }
        return Some((
            "Older downloads",
            "Last modified at least 90 days ago. Age does not show when you last used a file.",
        ));
    }
    if f.size >= 1024 * 1024 * 1024 && crate::cleanup::personal(&f.path) && old(180) {
        return Some((
            "Large personal files",
            "At least 1 GiB and unchanged for 180 days. Check for backups before archiving.",
        ));
    }
    None
}

pub fn summary(index: &ScanIndex) -> Value {
    let mut apps = HashMap::<String, (u64, usize)>::new();
    let mut advice_groups = HashMap::new();
    let home = std::env::var_os("USERPROFILE");
    for d in &index.directories {
        // All non-root files in a directory share the same folder-based rule.
        let owner = d
            .files
            .first()
            .filter(|_| d.path.parent().is_some())
            .map(app);
        if let Some(key) = owner {
            let total = apps.entry(key).or_default();
            total.0 += d.direct_bytes;
            total.1 += d.files.len();
        } else {
            for f in &d.files {
                let total = apps.entry(app(f)).or_default();
                total.0 += f.size;
                total.1 += 1;
            }
        }
        if let Some(ref home) = home
            && d.path.starts_with(home)
        {
            for f in &d.files {
                if let Some((key, reason)) = advice(f, Path::new(home)) {
                    let total = advice_groups
                        .entry(key)
                        .or_insert((0u64, 0usize, reason, f));
                    total.0 += f.size;
                    total.1 += 1;
                    if total.3.size < f.size {
                        total.3 = f
                    }
                }
            }
        }
    }
    let mut apps: Vec<_> = apps
        .into_iter()
        .map(|(key, (size, n))| (key, size, n))
        .collect();
    apps.sort_unstable_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let mut buckets: Vec<_> = advice_groups.into_iter().collect();
    buckets.sort_unstable_by_key(|(key, v)| (std::cmp::Reverse(v.0), *key));
    let reviews:Vec<_>=buckets.into_iter().map(|(key,(size,n,reason,f))|json!({
 "key":key,"bytes":size,"count":n,"reason":reason,"sample":{"path":f.path.to_string_lossy(),"name":crate::name(&f.path),"size":f.size,"owner":association::describe(&f.path)}
 })).collect();
    let largest: Vec<_> = index
        .largest_files(5)
        .into_iter()
        .filter(|(size, _)| *size > 0)
        .map(|(size, path)| {
            json!({
                "name": crate::name(path),
                "path": path.to_string_lossy(),
                "size": size,
                "owner": association::describe(path)
            })
        })
        .collect();
    json!({"apps":apps,"reviews":reviews,"largest":largest})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn age_and_scope_are_required() {
        let home = Path::new(r"C:\Users\Example");
        let mut f = FileRecord {
            path: home.join(r"Downloads\setup.msi"),
            size: 200,
            modified_at: None,
        };
        assert!(advice(&f, home).is_none());
        f.modified_at = Some(std::time::UNIX_EPOCH);
        assert_eq!(advice(&f, home).unwrap().0, "Older installers");
        f.path = home.join(r"AppData\Local\Google\Chrome\User Data\Default\Cache\Cache_Data\x");
        assert_eq!(advice(&f, home).unwrap().0, "Browser caches");
        f.path = home.join(r"AppData\Local\Google\Chrome\User Data\Default\Passwords");
        assert!(advice(&f, home).is_none());
        f.path = r"C:\Windows\Temp\setup.msi".into();
        assert!(advice(&f, home).is_none());
    }
}
