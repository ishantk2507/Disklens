use crate::{cleanup::classify, duplicates::digest, models::FileRecord};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use windows::{
    Win32::{System::Com::*, UI::Shell::*},
    core::HSTRING,
};
// Refuse shell operations that lack the recycle transfer flag.
#[windows::core::implement(IFileOperationProgressSink)]
struct RecycleOnly {
    path: PathBuf,
    check: Arc<dyn Fn(&std::path::Path) -> bool + Send + Sync>,
    done: Arc<AtomicBool>,
}
#[allow(unused_variables, non_snake_case)]
impl IFileOperationProgressSink_Impl for RecycleOnly_Impl {
    fn StartOperations(&self) -> windows_core::Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, hrresult: windows_core::HRESULT) -> windows_core::Result<()> {
        Ok(())
    }
    fn PreRenameItem(
        &self,
        dwflags: u32,
        psiitem: windows_core::Ref<'_, IShellItem>,
        psznewname: &windows_core::PCWSTR,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn PostRenameItem(
        &self,
        dwflags: u32,
        psiitem: windows_core::Ref<'_, IShellItem>,
        psznewname: &windows_core::PCWSTR,
        hrrename: windows_core::HRESULT,
        psinewlycreated: windows_core::Ref<'_, IShellItem>,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn PreMoveItem(
        &self,
        dwflags: u32,
        psiitem: windows_core::Ref<'_, IShellItem>,
        psidestinationfolder: windows_core::Ref<'_, IShellItem>,
        psznewname: &windows_core::PCWSTR,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn PostMoveItem(
        &self,
        dwflags: u32,
        psiitem: windows_core::Ref<'_, IShellItem>,
        psidestinationfolder: windows_core::Ref<'_, IShellItem>,
        psznewname: &windows_core::PCWSTR,
        hrmove: windows_core::HRESULT,
        psinewlycreated: windows_core::Ref<'_, IShellItem>,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn PreCopyItem(
        &self,
        dwflags: u32,
        psiitem: windows_core::Ref<'_, IShellItem>,
        psidestinationfolder: windows_core::Ref<'_, IShellItem>,
        psznewname: &windows_core::PCWSTR,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn PostCopyItem(
        &self,
        dwflags: u32,
        psiitem: windows_core::Ref<'_, IShellItem>,
        psidestinationfolder: windows_core::Ref<'_, IShellItem>,
        psznewname: &windows_core::PCWSTR,
        hrcopy: windows_core::HRESULT,
        psinewlycreated: windows_core::Ref<'_, IShellItem>,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn PreDeleteItem(
        &self,
        dwflags: u32,
        psiitem: windows_core::Ref<'_, IShellItem>,
    ) -> windows_core::Result<()> {
        if dwflags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 || !(self.check)(&self.path) {
            return Err(windows::Win32::Foundation::E_ABORT.into());
        }
        Ok(())
    }
    fn PostDeleteItem(
        &self,
        dwflags: u32,
        psiitem: windows_core::Ref<'_, IShellItem>,
        hrdelete: windows_core::HRESULT,
        psinewlycreated: windows_core::Ref<'_, IShellItem>,
    ) -> windows_core::Result<()> {
        if hrdelete.is_ok() && psinewlycreated.as_ref().is_some() {
            self.done.store(true, Ordering::Release);
        }
        Ok(())
    }
    fn PreNewItem(
        &self,
        dwflags: u32,
        psidestinationfolder: windows_core::Ref<'_, IShellItem>,
        psznewname: &windows_core::PCWSTR,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn PostNewItem(
        &self,
        dwflags: u32,
        psidestinationfolder: windows_core::Ref<'_, IShellItem>,
        psznewname: &windows_core::PCWSTR,
        psztemplatename: &windows_core::PCWSTR,
        dwfileattributes: u32,
        hrnew: windows_core::HRESULT,
        psinewitem: windows_core::Ref<'_, IShellItem>,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn UpdateProgress(&self, iworktotal: u32, iworksofar: u32) -> windows_core::Result<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> windows_core::Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> windows_core::Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> windows_core::Result<()> {
        Ok(())
    }
}
pub fn recycle(keep: &FileRecord, copy: &FileRecord, hash: blake3::Hash) -> Result<(), String> {
    if classify(&keep.path, &copy.path).is_none() {
        return Err("Protected".into());
    }
    for r in [keep, copy] {
        crate::scanner::validate_root(r.path.parent().ok_or("Missing parent")?)
            .map_err(|e| e.to_string())?;
        use std::os::windows::fs::MetadataExt;
        let m = r.path.symlink_metadata().map_err(|e| e.to_string())?;
        if !m.is_file()
            || m.file_attributes() & (0x1000 | 0x400 | 0x4 | 0x2 | 0x1) != 0
            || digest(r, false, &AtomicBool::new(false))
                .ok()
                .flatten()
                .map(|v| v.0)
                != Some(hash)
        {
            return Err("File changed or protected".into());
        }
    }
    if batch(&[(
        copy.path.clone(),
        Arc::new(|p| {
            p.symlink_metadata()
                .is_ok_and(|m| m.is_file() && !m.is_symlink())
        }),
    )])? == 1
    {
        Ok(())
    } else {
        Err("Move not verified".into())
    }
}

pub type Check = Arc<dyn Fn(&std::path::Path) -> bool + Send + Sync>;

// No fallback to unlink, remove_dir_all, or non-recycling Shell operations.
// Each item has its own veto and completion flag, including partially aborted batches.
pub fn batch(items: &[(PathBuf, Check)]) -> Result<usize, String> {
    if items.is_empty() {
        return Ok(0);
    }
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED)
            .ok()
            .map_err(|e| e.to_string())?;
        let result = (|| -> windows::core::Result<usize> {
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)?;
            op.SetOperationFlags(
                FOFX_RECYCLEONDELETE
                    | FOF_ALLOWUNDO
                    | FOF_WANTNUKEWARNING
                    | FOF_NOERRORUI
                    | FOF_NOCONFIRMATION
                    | FOF_SILENT,
            )?;
            let mut results = Vec::new();
            for (path, check) in items {
                let Some(name) = path.to_str() else { continue };
                let Ok(item): windows::core::Result<IShellItem> =
                    SHCreateItemFromParsingName(&HSTRING::from(name), None)
                else {
                    continue;
                };
                let done = Arc::new(AtomicBool::new(false));
                let guard: IFileOperationProgressSink = RecycleOnly {
                    path: path.clone(),
                    check: check.clone(),
                    done: done.clone(),
                }
                .into();
                if op.DeleteItem(&item, &guard).is_ok() {
                    results.push((path, done, guard))
                }
            }
            if !results.is_empty() {
                let _ = op.PerformOperations();
            }
            Ok(results
                .iter()
                .filter(|(path, done, _)| {
                    done.load(Ordering::Acquire) && matches!(path.try_exists(), Ok(false))
                })
                .count())
        })();
        CoUninitialize();
        result.map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "uses the real Windows Recycle Bin for a newly created test file"]
    fn real_shell_dummy() {
        let dir = std::env::current_dir().unwrap().join("target");
        let name = format!(
            "DiskLensDummy-{}-{}.tmp",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let path = dir.join(name);
        use std::io::Write;
        let mut f = std::fs::File::create_new(&path).unwrap();
        f.write_all(b"DiskLens v2.3 recycle probe").unwrap();
        drop(f);
        println!("Probe {}", path.display());
        let result = batch(&[(
            path.clone(),
            Arc::new(|p| std::fs::read(p).is_ok_and(|v| v == b"DiskLens v2.3 recycle probe")),
        )])
        .unwrap();
        println!("Shell verified {result}, original exists {}", path.exists());
        assert_eq!(result, 1);
    }
}
