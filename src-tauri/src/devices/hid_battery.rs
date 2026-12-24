use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows::core::PCWSTR;
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW,
    SetupDiGetDeviceInterfaceDetailW, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT, HDEVINFO,
    SP_DEVICE_INTERFACE_DATA, SP_DEVICE_INTERFACE_DETAIL_DATA_W,
};
use windows::Win32::Devices::HumanInterfaceDevice::{
    HidD_FreePreparsedData, HidD_GetAttributes, HidD_GetHidGuid, HidD_GetPreparsedData,
    HidD_GetProductString, HidD_SetOutputReport, HidP_GetCaps, HIDD_ATTRIBUTES, HIDP_CAPS,
    PHIDP_PREPARSED_DATA,
};
use windows::Win32::Foundation::{
    CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, WAIT_OBJECT_0,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, ReadFile, WriteFile, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE,
    OPEN_EXISTING,
};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::Win32::System::IO::{CancelIo, GetOverlappedResult, OVERLAPPED};

use crate::models::DeviceKind;

const HIDPP_SHORT: u8 = 0x10;
const HIDPP_LONG: u8 = 0x11;
const SW_ID: u8 = 0x0A;
const G435_READ_EVERY: Duration = Duration::from_secs(10 * 60);

#[derive(Debug, Clone)]
pub struct HidBattery {
    pub vid: u16,
    pub pid: u16,
    pub name: Option<String>,
    pub kind: DeviceKind,
    pub percent: Option<u8>,
}

struct G435Cache {
    percent: Option<u8>,
    last_attempt: Option<Instant>,
}

static G435_CACHE: Mutex<G435Cache> = Mutex::new(G435Cache {
    percent: None,
    last_attempt: None,
});

pub fn read_hid_batteries() -> Vec<HidBattery> {
    let devices = enumerate_hid();
    let mut out = Vec::new();
    out.extend(read_hidpp_receivers(&devices));
    if let Some(g435) = read_g435(&devices) {
        out.push(g435);
    }
    out
}

pub fn vid_pid_from_id(id: &str) -> Option<(u16, u16)> {
    let upper = id.to_uppercase();
    let vid = parse_hex_after(&upper, "VID_")?;
    let pid = parse_hex_after(&upper, "PID_")?;
    Some((vid, pid))
}

fn parse_hex_after(text: &str, marker: &str) -> Option<u16> {
    let start = text.find(marker)? + marker.len();
    let hex: String = text[start..]
        .chars()
        .take_while(|c| c.is_ascii_hexdigit())
        .take(4)
        .collect();
    u16::from_str_radix(&hex, 16).ok()
}

struct HidDev {
    path: String,
    vid: u16,
    pid: u16,
    usage_page: u16,
    usage: u16,
    input_len: u16,
    output_len: u16,
    feature_len: u16,
    product: String,
}

fn enumerate_hid() -> Vec<HidDev> {
    let mut out = Vec::new();
    unsafe {
        let guid = HidD_GetHidGuid();
        let Ok(info) = SetupDiGetClassDevsW(
            Some(&guid),
            PCWSTR::null(),
            None,
            DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
        ) else {
            return out;
        };
        let mut index = 0u32;
        loop {
            let mut iface = SP_DEVICE_INTERFACE_DATA {
                cbSize: std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
                ..Default::default()
            };
            if SetupDiEnumDeviceInterfaces(info, None, &guid, index, &mut iface).is_err() {
                break;
            }
            index += 1;
            let Some(path) = interface_path(info, &iface) else {
                continue;
            };
            let Some(handle) = open_path(&path, false) else {
                continue;
            };
            if let Some(dev) = describe(handle, path) {
                out.push(dev);
            }
            let _ = CloseHandle(handle);
        }
        let _ = SetupDiDestroyDeviceInfoList(info);
    }
    out
}

fn interface_path(info: HDEVINFO, iface: &SP_DEVICE_INTERFACE_DATA) -> Option<String> {
    unsafe {
        let mut needed = 0u32;
        let _ = SetupDiGetDeviceInterfaceDetailW(info, iface, None, 0, Some(&mut needed), None);
        if needed == 0 {
            return None;
        }
        let mut buf = vec![0u8; needed as usize];
        let detail = buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
        (*detail).cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
        if SetupDiGetDeviceInterfaceDetailW(info, iface, Some(detail), needed, None, None).is_err() {
            return None;
        }
        let path_ptr = (*detail).DevicePath.as_ptr();
        Some(wide_ptr_to_string(path_ptr))
    }
}

fn describe(handle: HANDLE, path: String) -> Option<HidDev> {
    unsafe {
        let mut attr = HIDD_ATTRIBUTES {
            Size: std::mem::size_of::<HIDD_ATTRIBUTES>() as u32,
            ..Default::default()
        };
        if !HidD_GetAttributes(handle, &mut attr) {
            return None;
        }
        let mut preparsed = PHIDP_PREPARSED_DATA::default();
        if !HidD_GetPreparsedData(handle, &mut preparsed) {
            return None;
        }
        let mut caps = HIDP_CAPS::default();
        let status = HidP_GetCaps(preparsed, &mut caps);
        let _ = HidD_FreePreparsedData(preparsed);
        if status.0 != 0x0011_0000 {
            return None;
        }
        let mut product_buf = [0u16; 128];
        let product = if HidD_GetProductString(
            handle,
            product_buf.as_mut_ptr() as *mut _,
            (product_buf.len() * 2) as u32,
        ) {
            wchar_to_string(&product_buf)
        } else {
            String::new()
        };
        Some(HidDev {
            path,
            vid: attr.VendorID,
            pid: attr.ProductID,
            usage_page: caps.UsagePage,
            usage: caps.Usage,
            input_len: caps.InputReportByteLength,
            output_len: caps.OutputReportByteLength,
            feature_len: caps.FeatureReportByteLength,
            product,
        })
    }
}

fn read_hidpp_receivers(devices: &[HidDev]) -> Vec<HidBattery> {
    let mut by_pid: HashMap<(u16, u16), Vec<&HidDev>> = HashMap::new();
    for dev in devices {
        if dev.vid != 0x046D {
            continue;
        }
        if dev.usage_page == 0xFF00 && (dev.usage == 0x0001 || dev.usage == 0x0002) {
            by_pid.entry((dev.vid, dev.pid)).or_default().push(dev);
        }
    }
    let mut out = Vec::new();
    for ((vid, pid), cols) in by_pid {
        let short = cols.iter().find(|d| d.usage == 0x0001 && d.output_len >= 7);
        let long = cols.iter().find(|d| d.usage == 0x0002 && d.input_len >= 20);
        let Some(short) = short else { continue };
        if let Some(reading) = read_hidpp_device(short, long.copied()) {
            out.push(HidBattery {
                vid,
                pid,
                name: reading.0,
                kind: DeviceKind::Mouse,
                percent: reading.1,
            });
        }
    }
    out
}

fn read_hidpp_device(short: &HidDev, long: Option<&HidDev>) -> Option<(Option<String>, Option<u8>)> {
    let writer = open_path(&short.path, false)?;
    let short_reader = open_path(&short.path, true);
    let long_reader = long.and_then(|d| open_path(&d.path, true));
    let mut found = None;
    for slot in 1u8..=6 {
        if hidpp_ping(writer, short_reader, long_reader, slot).is_none() {
            continue;
        }
        let name = hidpp_name(writer, short_reader, long_reader, slot);
        let percent = hidpp_battery(writer, short_reader, long_reader, slot);
        if name.is_some() || percent.is_some() {
            found = Some((name, percent));
            break;
        }
    }
    unsafe {
        let _ = CloseHandle(writer);
        if let Some(h) = short_reader {
            let _ = CloseHandle(h);
        }
        if let Some(h) = long_reader {
            let _ = CloseHandle(h);
        }
    }
    found
}

fn hidpp_ping(
    writer: HANDLE,
    short_reader: Option<HANDLE>,
    long_reader: Option<HANDLE>,
    slot: u8,
) -> Option<()> {
    let reply = hidpp_request(
        writer,
        short_reader,
        long_reader,
        slot,
        0x00,
        0x10 | SW_ID,
        &[0x00, 0x00, 0x5A],
    )?;
    if reply.len() >= 7 && reply[2] == 0x00 {
        Some(())
    } else {
        None
    }
}

fn hidpp_feature_index(
    writer: HANDLE,
    short_reader: Option<HANDLE>,
    long_reader: Option<HANDLE>,
    slot: u8,
    feature: u16,
) -> Option<u8> {
    let reply = hidpp_request(
        writer,
        short_reader,
        long_reader,
        slot,
        0x00,
        SW_ID,
        &[(feature >> 8) as u8, (feature & 0xFF) as u8, 0x00],
    )?;
    if reply.len() >= 5 && reply[2] == 0x00 && reply[4] != 0 {
        Some(reply[4])
    } else {
        None
    }
}

fn hidpp_name(
    writer: HANDLE,
    short_reader: Option<HANDLE>,
    long_reader: Option<HANDLE>,
    slot: u8,
) -> Option<String> {
    let index = hidpp_feature_index(writer, short_reader, long_reader, slot, 0x0005)?;
    let count_reply = hidpp_request(writer, short_reader, long_reader, slot, index, SW_ID, &[])?;
    let count = *count_reply.get(4)? as usize;
    if count == 0 || count > 32 {
        return None;
    }
    let mut name = String::new();
    let mut offset = 0u8;
    while (offset as usize) < count {
        let reply = hidpp_request(
            writer,
            short_reader,
            long_reader,
            slot,
            index,
            0x10 | SW_ID,
            &[offset, 0x00, 0x00],
        )?;
        for byte in reply.iter().skip(4) {
            if *byte == 0 {
                break;
            }
            name.push(*byte as char);
            if name.len() >= count {
                break;
            }
        }
        offset = offset.saturating_add(16);
        if offset == 0 {
            break;
        }
    }
    let name = name.trim().to_string();
    if name.is_empty() {
        None
    } else {
        Some(name)
    }
}

fn hidpp_battery(
    writer: HANDLE,
    short_reader: Option<HANDLE>,
    long_reader: Option<HANDLE>,
    slot: u8,
) -> Option<u8> {
    if let Some(index) = hidpp_feature_index(writer, short_reader, long_reader, slot, 0x1004) {
        if let Some(reply) = hidpp_request(
            writer,
            short_reader,
            long_reader,
            slot,
            index,
            0x10 | SW_ID,
            &[],
        ) {
            if let Some(percent) = reply.get(4).copied() {
                if percent <= 100 {
                    return Some(percent);
                }
            }
        }
    }
    if let Some(index) = hidpp_feature_index(writer, short_reader, long_reader, slot, 0x1000) {
        if let Some(reply) = hidpp_request(writer, short_reader, long_reader, slot, index, SW_ID, &[])
        {
            if let Some(percent) = reply.get(4).copied() {
                if (1..=100).contains(&percent) {
                    return Some(percent);
                }
            }
        }
    }
    None
}

fn hidpp_request(
    writer: HANDLE,
    short_reader: Option<HANDLE>,
    long_reader: Option<HANDLE>,
    slot: u8,
    feature: u8,
    function: u8,
    params: &[u8],
) -> Option<Vec<u8>> {
    let mut req = [0u8; 7];
    req[0] = HIDPP_SHORT;
    req[1] = slot;
    req[2] = feature;
    req[3] = function;
    for (i, byte) in params.iter().take(3).enumerate() {
        req[4 + i] = *byte;
    }
    if !write_report(writer, &req) {
        return None;
    }
    if let Some(handle) = long_reader {
        if let Some(reply) = read_timeout(handle, 20, 300) {
            if reply.first() == Some(&HIDPP_LONG) && reply.get(1) == Some(&slot) {
                return Some(reply);
            }
        }
    }
    if let Some(handle) = short_reader {
        if let Some(reply) = read_timeout(handle, 7, 200) {
            if reply.first() == Some(&HIDPP_SHORT) && reply.get(1) == Some(&slot) {
                return Some(reply);
            }
        }
    }
    None
}

fn read_g435(devices: &[HidDev]) -> Option<HidBattery> {
    let dev = devices.iter().find(|d| {
        d.vid == 0x046D && (d.pid == 0x0ACB || d.pid == 0x0ADF) && d.usage_page == 0xFFC0
    })?;
    let mut cache = G435_CACHE.lock().ok()?;
    let due = match (cache.percent, cache.last_attempt) {
        (Some(_), Some(at)) => at.elapsed() >= G435_READ_EVERY,
        (None, Some(at)) => at.elapsed() >= Duration::from_secs(30),
        _ => true,
    };
    if due {
        cache.last_attempt = Some(Instant::now());
        if let Some(percent) = read_g435_now(dev) {
            cache.percent = Some(percent);
        }
    }
    Some(HidBattery {
        vid: dev.vid,
        pid: dev.pid,
        name: if dev.product.is_empty() {
            Some("G435 Wireless Gaming Headset".into())
        } else {
            Some(dev.product.clone())
        },
        kind: DeviceKind::Headphones,
        percent: cache.percent,
    })
}

fn read_g435_now(dev: &HidDev) -> Option<u8> {
    let handle = open_path(&dev.path, false)?;
    let result = (|| {
        if !g435_output(handle, dev.output_len, &[0x06, 0x01, 0x03]) {
            return None;
        }
        std::thread::sleep(Duration::from_millis(30));
        let _ = g435_command(handle, dev, &[0x50, 0x41, 0x0E, 0x01, 0x01, 0xE3]);
        let connected = g435_wait_frame(handle, dev.feature_len, 500, |frame| {
            frame.windows(4).any(|w| w == [0x02, 0x00, 0xE3, 0x01])
        });
        if !connected {
            return None;
        }
        let _ = g435_command(handle, dev, &[0x50, 0x41, 0x0E, 0x02, 0x02, 0xE1, 0x01]);
        let _ = g435_wait_any(handle, dev.feature_len, 400);
        let _ = g435_command(handle, dev, &[0x50, 0x41, 0x06, 0x03, 0x01, 0x00, 0x31]);
        for _ in 0..10 {
            if let Some(buf) = g435_get_feature(handle, dev.feature_len) {
                if let Some(mv) = parse_g435_millivolts(&buf) {
                    return Some(lipo_percent(mv));
                }
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        None
    })();
    let _ = g435_output(handle, dev.output_len, &[0x06, 0x08, 0x03]);
    unsafe {
        let _ = CloseHandle(handle);
    }
    result
}

fn g435_command(handle: HANDLE, dev: &HidDev, payload: &[u8]) -> bool {
    let mut report = vec![0x06, 0x04, 0x03, 0x00, payload.len() as u8];
    report.extend_from_slice(payload);
    g435_output(handle, dev.output_len, &report)
}

fn g435_output(handle: HANDLE, output_len: u16, payload: &[u8]) -> bool {
    let len = output_len.max(payload.len() as u16) as usize;
    let mut buf = vec![0u8; len];
    buf[..payload.len()].copy_from_slice(payload);
    unsafe { HidD_SetOutputReport(handle, buf.as_ptr() as *const _, buf.len() as u32) }
}

fn g435_get_feature(handle: HANDLE, feature_len: u16) -> Option<Vec<u8>> {
    let len = feature_len.max(64) as usize;
    let mut buf = vec![0u8; len];
    buf[0] = 0x06;
    let ok = unsafe {
        windows::Win32::Devices::HumanInterfaceDevice::HidD_GetFeature(
            handle,
            buf.as_mut_ptr() as *mut _,
            buf.len() as u32,
        )
    };
    if ok {
        Some(buf)
    } else {
        None
    }
}

fn g435_wait_any(handle: HANDLE, feature_len: u16, timeout_ms: u64) -> Option<Vec<u8>> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(timeout_ms) {
        std::thread::sleep(Duration::from_millis(25));
        if let Some(buf) = g435_get_feature(handle, feature_len) {
            if buf.get(1) != Some(&0xFF) {
                return Some(buf);
            }
        }
    }
    None
}

fn g435_wait_frame(
    handle: HANDLE,
    feature_len: u16,
    timeout_ms: u64,
    pred: impl Fn(&[u8]) -> bool,
) -> bool {
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(timeout_ms) {
        std::thread::sleep(Duration::from_millis(25));
        if let Some(buf) = g435_get_feature(handle, feature_len) {
            if pred(&buf) {
                return true;
            }
        }
    }
    false
}

pub fn parse_g435_millivolts(buf: &[u8]) -> Option<u16> {
    for window in buf.windows(7) {
        if window[0] == 0x07 && window[1] == 0x00 && window[2] == 0x06 {
            let mv = u16::from_le_bytes([window[5], window[6]]);
            if (2500..=4600).contains(&mv) {
                return Some(mv);
            }
        }
    }
    None
}

pub fn lipo_percent(mv: u16) -> u8 {
    const CURVE: &[(u16, u8)] = &[
        (4200, 100),
        (4100, 90),
        (4000, 80),
        (3900, 65),
        (3800, 50),
        (3700, 35),
        (3600, 20),
        (3500, 8),
        (3400, 0),
    ];
    if mv >= CURVE[0].0 {
        return 100;
    }
    if mv <= CURVE[CURVE.len() - 1].0 {
        return 0;
    }
    for pair in CURVE.windows(2) {
        let (hi_mv, hi_pct) = pair[0];
        let (lo_mv, lo_pct) = pair[1];
        if mv <= hi_mv && mv >= lo_mv {
            let span = (hi_mv - lo_mv) as u32;
            let offset = (mv - lo_mv) as u32;
            let pct_span = (hi_pct - lo_pct) as u32;
            return lo_pct + ((offset * pct_span) / span) as u8;
        }
    }
    0
}

fn open_path(path: &str, overlapped: bool) -> Option<HANDLE> {
    let wide = to_wide(path);
    let flags = if overlapped {
        FILE_FLAG_OVERLAPPED
    } else {
        Default::default()
    };
    let handle = unsafe {
        CreateFileW(
            PCWSTR(wide.as_ptr()),
            GENERIC_READ.0 | GENERIC_WRITE.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            flags,
            None,
        )
    };
    match handle {
        Ok(h) if !h.is_invalid() => Some(h),
        _ => None,
    }
}

fn write_report(handle: HANDLE, report: &[u8]) -> bool {
    let mut written = 0u32;
    unsafe { WriteFile(handle, Some(report), Some(&mut written), None).is_ok() && written > 0 }
}

fn read_timeout(handle: HANDLE, len: usize, timeout_ms: u32) -> Option<Vec<u8>> {
    unsafe {
        let event = CreateEventW(None, true, false, PCWSTR::null()).ok()?;
        let mut overlapped = OVERLAPPED {
            hEvent: event,
            ..Default::default()
        };
        let mut buf = vec![0u8; len];
        let mut read = 0u32;
        let started = ReadFile(handle, Some(&mut buf), Some(&mut read), Some(&mut overlapped));
        if started.is_err() {
            let wait = WaitForSingleObject(event, timeout_ms);
            if wait != WAIT_OBJECT_0 {
                let _ = CancelIo(handle);
                let _ = CloseHandle(event);
                return None;
            }
            if GetOverlappedResult(handle, &overlapped, &mut read, false).is_err() {
                let _ = CloseHandle(event);
                return None;
            }
        }
        let _ = CloseHandle(event);
        if read == 0 {
            return None;
        }
        buf.truncate(read as usize);
        Some(buf)
    }
}

fn to_wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn wchar_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len]).trim().to_string()
}

fn wide_ptr_to_string(ptr: *const u16) -> String {
    unsafe {
        let mut len = 0usize;
        while *ptr.add(len) != 0 {
            len += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_g435_voltage_frame() {
        let buf = [0x06, 0x50, 0x49, 0x01, 0xC6, 0x95, 0x07, 0x09, 0x00, 0x07, 0x00, 0x06, 0x83, 0x00, 0x0F, 0x0F];
        assert_eq!(parse_g435_millivolts(&buf), Some(0x0F0F));
    }

    #[test]
    fn maps_lipo_voltage() {
        assert_eq!(lipo_percent(4200), 100);
        assert_eq!(lipo_percent(3400), 0);
        assert!(lipo_percent(3855) > 50 && lipo_percent(3855) < 70);
    }

    #[test]
    fn parses_vid_pid() {
        assert_eq!(
            vid_pid_from_id(r"usb:HID\VID_046D&PID_C54D&MI_00\8&173A3E88&0&0000"),
            Some((0x046D, 0xC54D))
        );
    }
}
