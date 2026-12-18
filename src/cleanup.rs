//! Rank individual copies globally before pagination. A group always keeps one file.
use crate::{association, duplicates::Group, models::FileRecord};
use std::{
    cmp::Reverse,
    os::windows::fs::MetadataExt,
    path::{Component, Path},
};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Risk {
    Lower,
    Review,
}
pub struct Pick {
    pub group: usize,
    pub id: usize,
    pub bytes: u64,
    pub risk: Risk,
}
pub fn personal(path: &Path) -> bool {
    let Some(home) = std::env::var_os("USERPROFILE") else {
        return false;
    };
    let Ok(relative) = path.strip_prefix(&home) else {
        return false;
    };
    let mut parts = relative.components();
    let Some(Component::Normal(first)) = parts.next() else {
        return false;
    };
    [
        "Downloads",
        "Desktop",
        "Documents",
        "Pictures",
        "Videos",
        "Music",
    ]
    .iter()
    .any(|d| first.eq_ignore_ascii_case(d))
        && parts.all(|c| matches!(c,Component::Normal(n) if !n.to_string_lossy().starts_with('.')))
        && association::owner(path).is_none()
}

fn download(path: &Path) -> bool {
    std::env::var_os("USERPROFILE")
        .is_some_and(|p| path.starts_with(Path::new(&p).join("Downloads")))
}
fn numbered(stem: &str) -> Option<&str> {
    let (base, n) = stem.strip_suffix(')')?.rsplit_once(" (")?;
    (!base.is_empty() && !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit())).then_some(base)
}
pub fn retain_order(path: &Path) -> (bool, bool, bool, &Path) {
    let user = personal(path);
    (
        !user,
        user && download(path),
        path.file_stem()
            .and_then(|s| s.to_str())
            .and_then(numbered)
            .is_some(),
        path,
    )
}

pub fn classify(keep: &Path, copy: &Path) -> Option<Risk> {
    if keep == copy || !download(copy) || !personal(copy) || !personal(keep) {
        return None;
    }
    let ext = copy.extension()?.to_str()?.to_ascii_lowercase();
    if !matches!(
        ext.as_str(),
        "jpg"
            | "jpeg"
            | "png"
            | "webp"
            | "mp4"
            | "mkv"
            | "mp3"
            | "pdf"
            | "zip"
            | "7z"
            | "mov"
            | "wav"
    ) || !keep.extension()?.eq_ignore_ascii_case(&ext)
    {
        return None;
    }
    let stem = copy.file_stem()?.to_str()?;
    let original = keep.file_stem()?.to_str()?;
    let numbered_match = numbered(stem).is_some_and(|base| base.eq_ignore_ascii_case(original));
    let direct = std::env::var_os("USERPROFILE")
        .is_some_and(|p| copy.parent() == Some(Path::new(&p).join("Downloads").as_path()));
    Some(
        if direct && (numbered_match || (!download(keep) && stem.eq_ignore_ascii_case(original))) {
            Risk::Lower
        } else {
            Risk::Review
        },
    )
}

fn regular(path: &Path) -> bool {
    path.to_str().is_some()
        && path.symlink_metadata().is_ok_and(|m| {
            m.is_file() && m.file_attributes() & (0x400 | 0x4 | 0x2 | 0x1 | 0x1000) == 0
        })
}
fn sort(picks: &mut [Pick], records: &[&FileRecord]) {
    picks.sort_unstable_by_key(|p| (p.risk, Reverse(p.bytes), &records[p.id].path))
}
pub fn rank(groups: &[Group], records: &[&FileRecord]) -> Vec<Pick> {
    let mut picks = vec![];
    for (group, g) in groups.iter().enumerate() {
        let keep = &records[g.files[0].0].path;
        if !personal(keep) || !regular(keep) {
            continue;
        }
        for &(id, bytes) in &g.files[1..] {
            let copy = &records[id].path;
            if let Some(risk) = classify(keep, copy)
                && regular(copy)
            {
                picks.push(Pick {
                    group,
                    id,
                    bytes,
                    risk,
                })
            }
        }
    }
    sort(&mut picks, records);
    picks
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn risk_and_protection() {
        let home = std::path::PathBuf::from(std::env::var_os("USERPROFILE").unwrap());
        let keep = home.join("Documents/report.pdf");
        for (name, risk) in [
            ("Downloads/report (1).pdf", Some(Risk::Lower)),
            ("Downloads/report.pdf", Some(Risk::Lower)),
            ("Downloads/renamed.pdf", Some(Risk::Review)),
            ("Downloads/nested/report.pdf", Some(Risk::Review)),
            ("Downloads/SteamApps/report.pdf", None),
            ("Downloads/report.zip", None),
            ("Desktop/report.pdf", None),
            ("Downloads/../report.pdf", None),
        ] {
            assert_eq!(classify(&keep, &home.join(name)), risk, "{name}");
        }
        assert!(
            retain_order(&home.join("Downloads/report.pdf"))
                < retain_order(&home.join("Downloads/report (1).pdf"))
        );
    }
    #[test]
    fn priority_before_size_then_path() {
        let records = ["b", "a", "c", "d"].map(|name| FileRecord {
            path: name.into(),
            modified_at: None,
            size: 0,
        });
        let mut picks = [
            (Risk::Lower, 1),
            (Risk::Lower, 1),
            (Risk::Review, 1000),
            (Risk::Lower, 10),
        ]
        .into_iter()
        .enumerate()
        .map(|(id, (risk, bytes))| Pick {
            group: id,
            id,
            risk,
            bytes,
        })
        .collect::<Vec<_>>();
        sort(&mut picks, &records.iter().collect::<Vec<_>>());
        assert_eq!(picks.iter().map(|p| p.id).collect::<Vec<_>>(), [3, 1, 0, 2]);
    }
}
