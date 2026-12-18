//! Path evidence and Windows file associations have different meanings.
//! Neither one proves a running process is using the file.
use serde_json::{Value, json};
use std::path::Path;
use windows::{
    Win32::UI::Shell::{ASSOCF_NONE, ASSOCSTR_FRIENDLYAPPNAME, AssocQueryStringW},
    core::{HSTRING, PWSTR},
};

pub fn owner(path: &Path) -> Option<(String, &'static str)> {
    let parent = path.parent()?.to_string_lossy().replace('/', "\\");
    let lower = format!("{}\\", parent.to_ascii_lowercase());
    let filename = path.file_name()?.to_string_lossy().to_ascii_lowercase();
    if path.parent()?.parent().is_none()
        && path.is_absolute()
        && matches!(
            filename.as_str(),
            "pagefile.sys" | "hiberfil.sys" | "swapfile.sys"
        )
    {
        return Some((
            "Windows".into(),
            "System memory or hibernation file. Removing it can affect Windows.",
        ));
    }
    let folders: Vec<_> = parent.split('\\').collect();
    if folders
        .get(1)
        .is_some_and(|f| f.eq_ignore_ascii_case("windows"))
    {
        return Some((
            "Windows".into(),
            "Inside the Windows system directory. Use Windows storage settings.",
        ));
    }
    if lower.contains("\\steamapps\\") {
        let game = folders
            .windows(3)
            .find(|w| w[0].eq_ignore_ascii_case("steamapps") && w[1].eq_ignore_ascii_case("common"))
            .map(|w| w[2]);
        return Some((
            game.map_or("Steam".into(), |g| format!("Steam · {g}")),
            "Steam library or download. Manage it through Steam to avoid damaging the installation.",
        ));
    }
    for (part, app, why) in [
        (
            "\\appdata\\local\\docker\\",
            "Docker Desktop",
            "Docker data directory. Virtual disks may contain containers, images and volumes.",
        ),
        (
            "\\appdata\\local\\google\\chrome\\",
            "Google Chrome",
            "Browser profile data can include sessions, settings and bookmarks.",
        ),
        (
            "\\appdata\\local\\microsoft\\edge\\",
            "Microsoft Edge",
            "Edge profile folder. Removing data may reset the browser.",
        ),
        (
            "\\appdata\\roaming\\mozilla\\firefox\\",
            "Firefox",
            "Firefox profile folder. Removing data may reset the browser.",
        ),
        (
            "\\appdata\\roaming\\code\\",
            "Visual Studio Code",
            "Editor settings, extensions or session data.",
        ),
        (
            "\\appdata\\roaming\\discord\\",
            "Discord",
            "Discord application data. Manage it through the app.",
        ),
        (
            "\\node_modules\\",
            "Node.js",
            "Project dependency. Removal may break a project.",
        ),
        (
            "\\.cargo\\",
            "Rust / Cargo",
            "Rust toolchain or package data.",
        ),
        (
            "\\target\\debug\\",
            "Build output",
            "Debug build directory. Check the associated project.",
        ),
        (
            "\\target\\release\\",
            "Build output",
            "Release build directory. Check for packaged applications.",
        ),
        (
            "\\$recycle.bin\\",
            "Windows Recycle Bin",
            "Items already in the Recycle Bin.",
        ),
        (
            "\\windowsapps\\",
            "Microsoft Store",
            "Installed Store application. Use Windows app settings.",
        ),
        (
            "\\system volume information\\",
            "Windows",
            "Protected volume metadata.",
        ),
    ] {
        if lower.contains(part) {
            return Some((app.into(), why));
        }
    }
    if let Some(root) = folders.get(1)
        && matches!(
            root.to_ascii_lowercase().as_str(),
            "program files" | "program files (x86)" | "programdata"
        )
    {
        return Some((
            folders.get(2).unwrap_or(root).to_string(),
            "In an installation or shared data directory. The folder name suggests the app or publisher.",
        ));
    }
    for w in folders.windows(3) {
        if w[0].eq_ignore_ascii_case("appdata")
            && matches!(
                w[1].to_ascii_lowercase().as_str(),
                "local" | "locallow" | "roaming"
            )
        {
            return Some((
                w[2].to_string(),
                "Under AppData. The folder name suggests the app or publisher. It may store working data.",
            ));
        }
    }
    None
}

pub fn describe(path: &Path) -> Value {
    match owner(path) {
        Some((app, reason)) => json!({"app":app,"reason":reason}),
        None => Value::Null,
    }
}

/// Query only a simple extension, never open the item or start the handler.
pub fn opener(path: &Path) -> Option<String> {
    let ext = path.extension()?.to_str()?;
    if ext.is_empty() || ext.len() > 32 || !ext.bytes().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    let ext = HSTRING::from(format!(".{ext}"));
    let mut buf = [0u16; 512];
    let mut len = buf.len() as u32;
    let hr = unsafe {
        AssocQueryStringW(
            ASSOCF_NONE,
            ASSOCSTR_FRIENDLYAPPNAME,
            &ext,
            None,
            Some(PWSTR(buf.as_mut_ptr())),
            &mut len,
        )
    };
    if hr.0 != 0 || len < 2 || len as usize > buf.len() {
        return None;
    }
    String::from_utf16(&buf[..len as usize - 1]).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn identifies_paths_without_guessing_from_file_names() {
        for (p, app) in [
            (r"C:\pagefile.sys", "Windows"),
            (
                r"D:\SteamLibrary\SteamApps\common\Demo\data.bin",
                "Steam · Demo",
            ),
            (
                r"C:\Users\a\AppData\Local\Docker\wsl\disk.vhdx",
                "Docker Desktop",
            ),
            (r"C:\Program Files\Acme\plugin.dat", "Acme"),
        ] {
            assert_eq!(owner(Path::new(p)).unwrap().0, app)
        }
        assert!(owner(Path::new(r"C:\Users\a\Downloads\chrome.pdf")).is_none());
        assert!(owner(Path::new(r"D:\notsteamapps\game.zip")).is_none());
        assert!(opener(Path::new("README")).is_none());
    }
}
