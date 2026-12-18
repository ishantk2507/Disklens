use crate::models::{FileRecord, ScanIndex};
use std::{
    collections::HashMap,
    fs::File,
    io::{self, Read},
    os::windows::io::AsRawHandle,
    sync::atomic::{AtomicBool, Ordering},
};
use windows::Win32::{Foundation::HANDLE, Storage::FileSystem::*};

pub struct Group {
    pub hash: blake3::Hash,
    pub files: Vec<(usize, u64)>,
}
#[derive(Default)]
pub struct Report {
    pub picks: Vec<crate::cleanup::Pick>,
    pub groups: Vec<Group>,
    pub linked: usize,
    pub errors: usize,
}

fn info(f: &File) -> io::Result<(u32, u64)> {
    let mut data = FILE_STANDARD_INFO::default();
    unsafe {
        GetFileInformationByHandleEx(
            HANDLE(f.as_raw_handle()),
            FileStandardInfo,
            (&mut data as *mut FILE_STANDARD_INFO).cast(),
            size_of::<FILE_STANDARD_INFO>() as u32,
        )
    }?;
    Ok((data.NumberOfLinks, data.AllocationSize.max(0) as u64))
}

pub(crate) fn digest(
    r: &FileRecord,
    partial: bool,
    cancel: &AtomicBool,
) -> io::Result<Option<(blake3::Hash, u64)>> {
    use std::os::windows::fs::OpenOptionsExt;
    let mut f = File::options()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(&r.path)?;
    let (links, allocated) = info(&f)?;
    if links != 1 {
        return Ok(None);
    }
    let m = f.metadata()?;
    if m.len() != r.size || Some(m.modified()?) != r.modified_at {
        return Err(io::Error::other("File changed"));
    }
    let mut hash = blake3::Hasher::new();
    let mut buf = [0u8; 65536];
    let mut remaining = if partial { r.size.min(4096) } else { r.size };
    while remaining > 0 {
        if cancel.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let n = remaining.min(buf.len() as u64) as usize;
        f.read_exact(&mut buf[..n])?;
        hash.update(&buf[..n]);
        remaining -= n as u64;
    }
    Ok(Some((hash.finalize(), allocated)))
}

pub fn find(index: &ScanIndex, cancel: &AtomicBool) -> Result<Report, String> {
    let mut report = Report::default();
    let records: Vec<_> = index.directories.iter().flat_map(|d| &d.files).collect();
    let mut sizes = HashMap::<u64, Vec<_>>::new();
    for (id, r) in index.directories.iter().flat_map(|d| &d.files).enumerate() {
        if r.size > 0 {
            sizes.entry(r.size).or_default().push((id, r));
        }
    }
    for bucket in sizes.into_values().filter(|b| b.len() > 1) {
        let mut partial = HashMap::<_, Vec<_>>::new();
        for (id, r) in bucket {
            if cancel.load(Ordering::Relaxed) {
                return Err("Cancelled".into());
            }
            match digest(r, true, cancel) {
                Ok(Some((key, _))) => partial.entry(key).or_default().push((id, r)),
                Ok(None) => report.linked += 1,
                Err(_) => report.errors += 1,
            }
        }
        for candidates in partial.into_values().filter(|v| v.len() > 1) {
            let mut full = HashMap::<_, Vec<_>>::new();
            for (id, r) in candidates {
                if cancel.load(Ordering::Relaxed) {
                    return Err("Cancelled".into());
                }
                match digest(r, false, cancel) {
                    Ok(Some((key, bytes))) => full.entry(key).or_default().push((id, bytes)),
                    Ok(None) => report.linked += 1,
                    Err(_) => report.errors += 1,
                }
            }
            for (hash, mut files) in full.into_iter().filter(|(_, v)| v.len() > 1) {
                files.sort_by_key(|(id, _)| {
                    let p = &records[*id].path;
                    crate::cleanup::retain_order(p)
                });
                report.groups.push(Group { hash, files });
            }
        }
    }
    report
        .groups
        .sort_by_key(|g| std::cmp::Reverse(g.files.iter().skip(1).map(|x| x.1).sum::<u64>()));
    report.picks = crate::cleanup::rank(&report.groups, &records);
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn verifies_full_content_and_skips_hard_links() {
        let root = std::env::temp_dir().join(format!("dl-hash-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        for (name, last) in [("a", 1), ("b", 1), ("c", 2), ("d", 3)] {
            let mut data = vec![0; 4097];
            data[4096] = last;
            std::fs::write(root.join(name), data).unwrap();
        }
        std::fs::hard_link(root.join("d"), root.join("link")).unwrap();
        for name in ["empty", "blank"] {
            std::fs::write(root.join(name), []).unwrap();
        }
        let index = crate::parallel::ScanJob::new(&root).0.run(2).unwrap();
        let report = find(&index, &AtomicBool::new(false)).unwrap();
        assert_eq!(report.groups.len(), 1);
        assert_eq!(report.groups[0].files.len(), 2);
        assert_eq!(report.linked, 2);
        for name in ["a", "b", "c", "d", "link", "empty", "blank"] {
            std::fs::remove_file(root.join(name)).unwrap();
        }
        std::fs::remove_dir(root).unwrap();
    }
}
