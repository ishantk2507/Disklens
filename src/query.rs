use crate::{association, models::ScanIndex, name};
use serde_json::{Value as V, json};
use std::path::{Path, PathBuf};

pub fn list(index: &ScanIndex, path: &Path, a: &V, offset: usize) -> Result<V, String> {
    let dirs = &index.directories;

    let q = a["query"].as_str().unwrap_or("").to_lowercase();
    let max = a["max"].as_u64().unwrap_or(u64::MAX);
    let min = a["min"].as_u64().unwrap_or(0);
    let ext = a["ext"].as_str().unwrap_or("").trim_start_matches('.');
    // Partition out this page before sorting it. Paths break ties so pages stay stable.
    type Row<'a> = (&'a PathBuf, u64, bool, u64);
    let reverse = a["reverse"] == true;
    let sort = a["sort"].as_str();
    let order = |l: &Row<'_>, r: &Row<'_>| {
        let key = match sort {
            Some("Name") => l.0.file_name().cmp(&r.0.file_name()),
            Some("Modified") => r.3.cmp(&l.3),
            _ => r.1.cmp(&l.1),
        }
        .then_with(|| l.0.cmp(r.0));
        if reverse { key.reverse() } else { key }
    };

    // Keep only the best prefix plus one small batch, even on a full disk.
    let limit = offset.saturating_add(100);
    let mut rows = Vec::new();
    let mut count = 0usize;
    let mut push = |row| {
        count += 1;
        rows.push(row);
        if rows.len() >= limit.saturating_mul(2).max(2048) {
            rows.select_nth_unstable_by(limit, order);
            rows.truncate(limit);
        }
    };
    let scope = a["scope"].as_str().unwrap_or("");
    let mut buffer = String::new();
    let mut matches = |p: &Path, n: u64| {
        if n < min || n > max {
            return false;
        }
        if q.is_empty() {
            return true;
        }
        let text = p.to_string_lossy();
        if !text.is_ascii() {
            return text.to_lowercase().contains(&q);
        }
        buffer.clear();
        buffer.push_str(&text);
        buffer.make_ascii_lowercase();
        buffer.contains(&q)
    };
    let app = a["app"].as_str().filter(|k| !k.is_empty());
    for d in dirs {
        if scope != "files"
            && ext.is_empty()
            && (scope == "dirs" || d.path.parent() == Some(path))
            && d.path != dirs[0].path
            && matches(&d.path, d.subtree_bytes)
        {
            push((&d.path, d.subtree_bytes, true, 0));
        }
        if scope == "dirs" || (scope != "files" && d.path != path) {
            continue;
        }
        if let Some(key) = app
            && d.path.parent().is_some()
            && d.files
                .first()
                .is_some_and(|f| crate::insights::app(f) != key)
        {
            continue;
        }
        for f in &d.files {
            if let Some(key) = app
                && d.path.parent().is_none()
                && crate::insights::app(f) != key
            {
                continue;
            }
            if matches(&f.path, f.size)
                && (ext.is_empty()
                    || if ext == "(none)" {
                        f.path.extension().is_none_or(|e| e.is_empty())
                    } else {
                        f.path
                            .extension()
                            .is_some_and(|e| e.eq_ignore_ascii_case(ext))
                    })
            {
                push((
                    &f.path,
                    f.size,
                    false,
                    f.modified_at
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map_or(0, |t| t.as_secs()),
                ));
            }
        }
    }

    let end = offset.saturating_add(100).min(count);
    if end < rows.len() {
        rows.select_nth_unstable_by(end, order);
    }
    rows.truncate(end);
    let start = offset.min(end);
    if start > 0 && start < end {
        rows.select_nth_unstable_by(start, order);
    }
    rows[start..].sort_unstable_by(order);
    let rows:Vec<_>=rows.into_iter().skip(start).map(|(p,n,d,t)|{
                json!({"path":p.to_string_lossy(),"name":name(p),"size":n,"dir":d,"modified":t,"owner":association::describe(p)})
            }).collect();
    Ok(
        json!({"count":count,"rows":rows,"parent":if path==dirs[0].path{None}else{path.parent().and_then(Path::to_str)}}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{DirectoryRecord, FileRecord};
    fn sample(n: u64) -> ScanIndex {
        let files = (0..n)
            .map(|i| FileRecord {
                path: PathBuf::from(format!(r"C:\sample\entry-{i:06}.bin")),
                size: i * 7919 % n,
                modified_at: None,
            })
            .collect();
        ScanIndex {
            directories: vec![DirectoryRecord {
                path: PathBuf::from(r"C:\sample"),
                files,
                direct_bytes: 0,
                subtree_bytes: 0,
            }],
            ..Default::default()
        }
    }
    #[test]
    fn pages_match_full_sort() {
        let index = sample(5021);
        for reverse in [false, true] {
            for offset in [0, 100, 4300, 5000, 5021] {
                let v = list(
                    &index,
                    Path::new(""),
                    &json!({"scope":"files","reverse":reverse}),
                    offset,
                )
                .unwrap();
                let rows = v["rows"].as_array().unwrap();
                assert_eq!(rows.len(), 100.min(5021 - offset));
                for (i, r) in rows.iter().enumerate() {
                    assert_eq!(
                        r["size"],
                        if reverse {
                            offset + i
                        } else {
                            5020 - offset - i
                        }
                    )
                }
            }
        }
    }
    #[test]
    #[ignore = "local query timing"]
    fn query_benchmark() {
        let index = sample(700000);
        for query in ["", "ENTRY-123"] {
            let mut times = vec![];
            for _ in 0..9 {
                let t = std::time::Instant::now();
                let v = list(
                    &index,
                    Path::new(""),
                    &json!({"scope":"files","query":query}),
                    0,
                )
                .unwrap();
                times.push(t.elapsed());
                assert_eq!(v["count"], if query.is_empty() { 700000 } else { 1000 });
            }
            times.sort();
            println!("query {query:?} median {:?}", times[4]);
        }
    }
}
