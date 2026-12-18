//! Read a Windows disk status snapshot independently from the index lock.
use serde_json::Value;
use std::{
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
fn letter(input: &str) -> Option<char> {
    let b = input.as_bytes();
    (b.len() == 1 && b[0].is_ascii_alphabetic()).then(|| (b[0] as char).to_ascii_uppercase())
}
pub fn query(input: &str) -> Option<Value> {
    let drive = letter(input)?;
    let shell = PathBuf::from(std::env::var_os("SystemRoot")?)
        .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    // Only the validated drive letter is passed, through an environment variable.
    let script = r#"
$ErrorActionPreference='Stop'
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
$disk=@(Storage\Get-Partition -DriveLetter $env:DL_VOLUME | Storage\Get-Disk)
if ($disk.Count -eq 1) {
 $result=$disk[0] | Select-Object Number,HealthStatus,BusType,OperationalStatus,FriendlyName
 if ($result.BusType -ne 'NVMe' -and $disk[0].UniqueId) {
  try {
   $physical=@(Storage\Get-PhysicalDisk | Where-Object { $_.UniqueId -eq $disk[0].UniqueId })
   if ($physical.Count -eq 1) {
    $stats=$physical[0] | Storage\Get-StorageReliabilityCounter
    $result | Add-Member NoteProperty Temperature $stats.Temperature
    if ($physical[0].MediaType -eq 'SSD') {
     $result | Add-Member NoteProperty Wear $stats.Wear
     $result | Add-Member NoteProperty Hours $stats.PowerOnHours
    }
   }
  } catch {}
 }
 $result | ConvertTo-Json -Compress
}"#;
    let mut child = Command::new(shell)
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            script,
        ])
        .env("DL_VOLUME", drive.to_string())
        .creation_flags(0x08000000)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .stdin(Stdio::null())
        .spawn()
        .ok()?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(None) if start.elapsed() < Duration::from_secs(12) => {
                std::thread::sleep(Duration::from_millis(80))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let value: Value = serde_json::from_slice(&child.wait_with_output().ok()?.stdout).ok()?;
    value["HealthStatus"].as_str()?;
    Some(value)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn requires_one_ascii_letter() {
        assert_eq!(letter("d"), Some('D'));
        for invalid in ["", "ä", "D:", "C;exit", "1"] {
            assert_eq!(letter(invalid), None)
        }
    }
    #[test]
    #[ignore = "requires Windows Storage provider"]
    fn local_status() {
        let drive = std::env::var("SystemDrive").unwrap();
        let v = query(&drive[..1]).expect("no disk status");
        println!(
            "{} {} {}",
            v["HealthStatus"], v["OperationalStatus"], v["BusType"]
        );
    }
}
