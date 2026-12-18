//! Read-only storage requests. All paths, control codes and request fields are local constants
//! or derived from the selected Windows volume. No raw command interface is exposed to the UI.
use serde_json::{Value, json};
use std::{
    fs::File,
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
};
use windows::Win32::{
    Foundation::HANDLE,
    System::{IO::DeviceIoControl, Ioctl::*},
};

fn open(path: String) -> Option<File> {
    File::options().access_mode(0).open(path).ok()
}
fn read(file: &File, code: u32, input: &[u32]) -> Option<Vec<u8>> {
    let mut out = vec![0u8; 4096];
    let mut bytes = 0;
    // Both buffers live through the synchronous call and the OS bounds the write by out.len().
    unsafe {
        DeviceIoControl(
            HANDLE(file.as_raw_handle()),
            code,
            (!input.is_empty()).then_some(input.as_ptr().cast()),
            std::mem::size_of_val(input) as u32,
            Some(out.as_mut_ptr().cast()),
            out.len() as u32,
            Some(&mut bytes),
            None,
        )
        .ok()?;
    }
    out.truncate(bytes as usize);
    Some(out)
}
fn word(b: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        b.get(offset..offset + 4)?.try_into().ok()?,
    ))
}
fn temperature(c: i32) -> Option<i32> {
    (-40..=150).contains(&c).then_some(c)
}
fn sensor(file: &File) -> Option<i32> {
    let b = read(
        file,
        IOCTL_STORAGE_QUERY_PROPERTY,
        &[StorageDeviceTemperatureProperty.0 as u32, 0, 0],
    )?;
    if b.len() < 40 || u16::from_le_bytes([b[12], b[13]]) == 0 {
        return None;
    }
    temperature(i16::from_le_bytes([b[26], b[27]]) as i32)
}
// NVMe SMART / Health Information log page 02h. Counters are 128-bit little endian.
fn parse(b: &[u8]) -> Option<Value> {
    if word(b, 0)? != 48
        || word(b, 4)? != 48
        || word(b, 8)? != 3
        || word(b, 12)? != 2
        || word(b, 28)? < 512
    {
        return None;
    }
    let offset = word(b, 24)? as usize;
    if offset < 40 {
        return None;
    }
    let log = b.get(8 + offset..8 + offset + 512)?;
    if log.iter().all(|&x| x == 0) || log[3] > 100 || log[4] > 100 {
        return None;
    }
    let counter = |i: usize| u128::from_le_bytes(log[i..i + 16].try_into().unwrap());
    let kelvin = u16::from_le_bytes([log[1], log[2]]);
    let written = counter(48) as f64 * 512000.0 / 1e12;
    Some(
        json!({"source":"NVMe SMART","warning":log[0],"temperature":temperature(kelvin as i32-273),
 "spare":log[3],"threshold":log[4],"wear":log[5],"hours":u64::try_from(counter(128)).ok(),
 "cycles":counter(112).to_string(),"unsafe":counter(144).to_string(),"errors":counter(160).to_string(),
 "written":written}),
    )
}
fn nvme(file: &File) -> Option<Value> {
    for prop in [
        StorageDeviceProtocolSpecificProperty,
        StorageAdapterProtocolSpecificProperty,
    ] {
        let mut query = [0u32; 140];
        query[..8].copy_from_slice(&[
            prop.0 as u32,
            0,
            ProtocolTypeNvme.0 as u32,
            NVMeDataTypeLogPage.0 as u32,
            2,
            0,
            40,
            512,
        ]);
        if let Some(v) = read(file, IOCTL_STORAGE_QUERY_PROPERTY, &query).and_then(|b| parse(&b)) {
            return Some(v);
        }
    }
    None
}
fn ata(file: &File) -> Option<Value> {
    let b = read(file, IOCTL_STORAGE_PREDICT_FAILURE, &[])?;
    parse_ata(&b)
}
fn parse_ata(b: &[u8]) -> Option<Value> {
    if b.len() < 516 {
        return None;
    }
    let mut v = json!({"source":"Windows failure prediction","failure":word(b,0)?!=0});
    let attributes = &b[4..516];
    if attributes.iter().fold(0u8, |a, &n| a.wrapping_add(n)) == 0
        && !matches!(&attributes[..2], [0, 0] | [255, 255])
    {
        for row in attributes[2..362].as_chunks::<12>().0 {
            // Vendor-defined SSD wear attributes are deliberately not interpreted.
            if row[0] == 194 && (1..=125).contains(&row[5]) {
                v["temperature"] = json!(row[5]);
            }
        }
    }
    Some(v)
}
pub fn sample(drive: char) -> Option<Value> {
    if !drive.is_ascii_alphabetic() {
        return None;
    }
    let volume = open(format!(r"\\.\{drive}:"))?;
    let mapping = read(&volume, IOCTL_STORAGE_GET_DEVICE_NUMBER, &[])?;
    if word(&mapping, 0)? != 7 {
        return None;
    }
    let number = word(&mapping, 4)?;
    if number == u32::MAX {
        return None;
    }
    let physical = open(format!(r"\\.\PhysicalDrive{number}"))?;
    let desc = read(&physical, IOCTL_STORAGE_QUERY_PROPERTY, &[0, 0, 0])?;
    let bus = word(&desc, 28)?;
    let mut v = match bus {
        17 => nvme(&physical),
        3 | 11 => ata(&physical),
        _ => None,
    }
    .unwrap_or_else(|| json!({}));
    if v["temperature"].is_null() {
        v["temperature"] = json!(sensor(&physical))
    }
    v["number"] = json!(number);
    v["bus"] = json!(bus);
    Some(v)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires a mapped system drive"]
    fn native_sample() {
        let drive = std::env::var("SystemDrive").unwrap();
        let v = sample(drive.chars().next().unwrap()).expect("missing drive");
        println!("{v}");
    }
    #[test]
    fn ata_temperature_needs_valid_checksum() {
        let mut b = [0u8; 516];
        b[0] = 1;
        b[4] = 1;
        b[6] = 194;
        b[11] = 40;
        b[515] = 21;
        let v = parse_ata(&b).unwrap();
        assert_eq!(v["failure"], true);
        assert_eq!(v["temperature"], 40);
        assert!(v["wear"].is_null());
        b[11] = 45;
        assert!(parse_ata(&b).unwrap()["temperature"].is_null());
        assert!(parse_ata(&b[..515]).is_none());
    }
    #[test]
    fn nvme_log_checks_bounds_and_counters() {
        let mut b = [0u8; 560];
        for (i, w) in [(0, 48u32), (4, 48), (8, 3), (12, 2), (24, 40), (28, 512)] {
            b[i..i + 4].copy_from_slice(&w.to_le_bytes())
        }
        assert!(parse(&b).is_none());
        b[48..54].copy_from_slice(&[4, 56, 1, 98, 10, 27]);
        b[176..192].copy_from_slice(&12345u128.to_le_bytes());
        let v = parse(&b).unwrap();
        assert_eq!(v["temperature"], 39);
        assert_eq!(v["wear"], 27);
        assert_eq!(v["hours"], 12345);
        assert_eq!(v["warning"], 4);
        assert!(parse(&b[..559]).is_none());
        b[24] = 39;
        assert!(parse(&b).is_none());
        b[24] = 40;
        b[49] = 0;
        b[50] = 0;
        assert!(parse(&b).unwrap()["temperature"].is_null());
    }
}
