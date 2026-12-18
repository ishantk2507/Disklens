use crate::{Session, association, cleanup::Risk, recycle};
use serde_json::{Value as V, json};
use std::collections::HashSet;

pub fn page(s: &mut Session, action: &str, a: &V, offset: usize) -> Result<V, String> {
    let files: Vec<_> = s.index.directories.iter().flat_map(|d| &d.files).collect();
    let report = &s.report;
    let groups = &report.groups;
    if action == "recycle" {
        let ids = a["ids"].as_array().ok_or("Select copies")?;
        let selected: HashSet<_> = ids
            .iter()
            .filter_map(V::as_u64)
            .map(|id| id as usize)
            .collect();
        let targets: Vec<_> = report
            .picks
            .iter()
            .filter(|p| selected.contains(&p.id))
            .collect();
        if targets.is_empty() || targets.len() != ids.len() || targets.len() > 30 {
            return Err("Invalid selection".into());
        }
        let confirmation=rfd::MessageDialog::new()
    .set_title("DiskLens")
    .set_description(format!("Move {} selected copies to the Windows Recycle Bin? The originals will be checked again.",targets.len()))
    .set_buttons(rfd::MessageButtons::YesNo).show();
        if confirmation != rfd::MessageDialogResult::Yes {
            return Err("Cancelled".into());
        }
        let mut moved = 0;
        for p in targets {
            let g = &groups[p.group];
            if recycle::recycle(files[g.files[0].0], files[p.id], g.hash).is_ok() {
                moved += 1
            }
        }
        s.maintenance = None;
        s.index = Default::default();
        s.report = Default::default();
        return Ok(json!({"moved":moved,"skipped":ids.len()-moved}));
    }
    let row = |id: usize| {
        let f = files[id];
        json!({"id":id,"name":f.path.file_name().unwrap_or_default().to_string_lossy(),"path":f.path.to_string_lossy(),"size":f.size,"owner":association::describe(&f.path)})
    };
    let mut page = vec![];
    let mut picks = vec![];
    if a["all"] == true || report.picks.is_empty() {
        for g in groups.iter().skip(offset).take(30) {
            page.push(
                g.files
                    .iter()
                    .map(|&(id, _)| {
                        let mut r = row(id);
                        r["allowed"] = json!(false);
                        r
                    })
                    .collect::<Vec<_>>(),
            );
        }
    } else {
        for p in report.picks.iter().skip(offset).take(30) {
            let g = &groups[p.group];
            let mut r = row(p.id);
            r["keep"] = row(g.files[0].0);
            r["lower"] = json!(p.risk == Risk::Lower);
            r["allocated"] = json!(p.bytes);
            picks.push(r);
        }
    }
    Ok(
        json!({"groups":page,"picks":picks,"total":report.picks.len(),"count":groups.len(),"linked":report.linked,"errors":report.errors}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{duplicates, parallel::ScanJob};
    use std::{fs, sync::atomic::AtomicBool};

    // Isolate USERPROFILE in a child test process. Never touch the user's Downloads.
    #[test]
    fn realistic_review_page() {
        let root = std::env::current_dir()
            .unwrap()
            .join(format!("disklens-review-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let docs = root.join("Documents");
        let downloads = root.join("Downloads");
        fs::create_dir(&docs).unwrap();
        fs::create_dir(&downloads).unwrap();
        let pairs = [
            ("a.pdf", "a (1).pdf", 8192),
            ("b.pdf", "b.pdf", 32768),
            ("c.pdf", "renamed.pdf", 65536),
        ];
        for (keep, copy, size) in pairs {
            let buf = vec![4; size];
            fs::write(docs.join(keep), &buf).unwrap();
            fs::write(downloads.join(copy), &buf).unwrap();
        }
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .env("USERPROFILE", &root)
            .env("DL_FIXTURE", &root)
            .args(["--exact", "cleaner::tests::child_review", "--nocapture"])
            .output()
            .unwrap();
        for (keep, copy, _) in pairs {
            fs::remove_file(docs.join(keep)).unwrap();
            fs::remove_file(downloads.join(copy)).unwrap();
        }
        for folder in [&docs, &downloads, &root] {
            fs::remove_dir(folder).unwrap();
        }
        assert!(
            result.status.success(),
            "{} {}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
        assert!(String::from_utf8_lossy(&result.stdout).contains("1 passed"));
    }

    #[test]
    fn child_review() {
        let Some(root) = std::env::var_os("DL_FIXTURE") else {
            return;
        };
        let index = ScanJob::new(std::path::Path::new(&root)).0.run(3).unwrap();
        let report = duplicates::find(&index, &AtomicBool::new(false)).unwrap();
        let mut s = Session {
            index,
            report,
            generation: 1,
            maintenance: None,
        };
        let r = page(&mut s, "groups", &json!({}), 0).unwrap();
        assert_eq!(r["total"], 3);
        assert_eq!(r["picks"][0]["name"], "b.pdf");
        assert_eq!(r["picks"][1]["name"], "a (1).pdf");
        assert_eq!(r["picks"][2]["lower"], false);
        assert_eq!(r["picks"][2]["keep"]["name"], "c.pdf");
        let tail = page(&mut s, "groups", &json!({}), 2).unwrap();
        assert_eq!(tail["picks"].as_array().unwrap().len(), 1);
    }
}
