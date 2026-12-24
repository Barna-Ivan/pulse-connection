use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use windows::core::{Interface, GUID, HSTRING, PCWSTR};
use windows::Devices::Bluetooth::{BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice};
use windows::Devices::Enumeration::DeviceInformation;
use windows::Win32::Devices::Bluetooth::{
    BluetoothEnumerateInstalledServices, BluetoothFindDeviceClose, BluetoothFindFirstDevice,
    BluetoothFindFirstRadio, BluetoothFindNextDevice, BluetoothFindRadioClose, BluetoothGetDeviceInfo,
    BluetoothSetServiceState, BLUETOOTH_DEVICE_INFO, BLUETOOTH_DEVICE_SEARCH_PARAMS,
    BLUETOOTH_FIND_RADIO_PARAMS, BLUETOOTH_SERVICE_DISABLE, BLUETOOTH_SERVICE_ENABLE,
};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_DevNode_PropertyW, CM_Get_Device_ID_ListW, CM_Get_Device_ID_List_SizeW,
    CM_Locate_DevNodeW, CM_GETIDLIST_FILTER_PRESENT, CM_LOCATE_DEVNODE_NORMAL, CR_SUCCESS,
};
use windows::Win32::Devices::Properties::{
    DEVPROPTYPE, DEVPROP_TYPE_BYTE, DEVPROP_TYPE_STRING, DEVPROP_TYPE_UINT32,
};
use windows::Win32::Foundation::{CloseHandle, DEVPROPKEY, HANDLE, PROPERTYKEY};
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
use windows::Win32::UI::Input::XboxController::{
    XInputGetBatteryInformation, XInputGetState, BATTERY_DEVTYPE_GAMEPAD, BATTERY_LEVEL_EMPTY,
    BATTERY_LEVEL_FULL, BATTERY_LEVEL_LOW, BATTERY_LEVEL_MEDIUM, XINPUT_STATE,
    XUSER_MAX_COUNT,
};

use crate::classify::{classify_name, looks_like_wireless_peripheral};
use crate::devices::DeviceSource;
use crate::models::{ConnectionKind, DeviceKind, RawDevice};

const DEVPKEY_BLUETOOTH_BATTERY: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x104EA319_6EE2_4701_BD47_8DDBF425BBE5),
    pid: 2,
};
const PKEY_DEVICE_FRIENDLY_NAME: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0xA45C254E_DF1C_4EFD_8020_67D146A850E0),
    pid: 14,
};
const PKEY_DEVICE_DEVICE_DESC: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0xA45C254E_DF1C_4EFD_8020_67D146A850E0),
    pid: 2,
};

const fn uuid16(n: u32) -> GUID {
    GUID::from_u128(((n as u128) << 96) | 0x0000_1000_8000_0080_5F9B_34FB)
}
const A2DP_SINK: GUID = uuid16(0x110B);
const HANDSFREE: GUID = uuid16(0x111E);
const HEADSET: GUID = uuid16(0x1108);
const AVRCP: GUID = uuid16(0x110E);
const AVRCP_TARGET: GUID = uuid16(0x110C);
const HID: GUID = uuid16(0x1124);
const KNOWN_SERVICES: [GUID; 6] = [A2DP_SINK, HANDSFREE, HEADSET, AVRCP, AVRCP_TARGET, HID];

static WATCH_TX: OnceLock<Mutex<Option<Sender<()>>>> = OnceLock::new();

pub struct WindowsSource {
    last_battery: HashMap<String, Option<u8>>,
    last_hid: Vec<super::hid_battery::HidBattery>,
}

impl WindowsSource {
    pub fn new() -> Self {
        init_winrt();
        Self {
            last_battery: HashMap::new(),
            last_hid: Vec::new(),
        }
    }
}

impl DeviceSource for WindowsSource {
    fn name(&self) -> &'static str {
        "windows"
    }

    fn list(&mut self, refresh_battery: bool) -> Vec<RawDevice> {
        init_winrt();
        let batteries = pnp_batteries();
        let mut devices = Vec::new();
        devices.extend(list_classic(&batteries, refresh_battery, &self.last_battery));
        devices.extend(list_le(&batteries, refresh_battery, &self.last_battery));
        devices.extend(list_usb(&batteries, refresh_battery, &self.last_battery));
        if refresh_battery {
            self.last_hid = super::hid_battery::read_hid_batteries();
        }
        overlay_hid_battery(&mut devices, &self.last_hid, &self.last_battery);
        overlay_xinput_battery(&mut devices);
        for device in &mut devices {
            if device.battery.is_none() {
                device.battery = self.last_battery.get(&device.id).copied().flatten();
            }
        }
        devices.retain(|device| keep_listed_device(device));

        let mut deduped: Vec<RawDevice> = Vec::new();
        for device in devices {
            if let Some(existing) = deduped.iter_mut().find(|d| same_device(d, &device)) {
                merge_device(existing, device);
            } else {
                deduped.push(device);
            }
        }
        if refresh_battery {
            self.last_battery = deduped
                .iter()
                .map(|d| (d.id.clone(), d.battery))
                .collect();
        }
        deduped
    }

    fn connect(&mut self, id: &str) -> Result<(), String> {
        set_connection(id, true)
    }

    fn disconnect(&mut self, id: &str) -> Result<(), String> {
        set_connection(id, false)
    }
}

pub fn start_watchers(notify: Sender<()>) {
    let slot = WATCH_TX.get_or_init(|| Mutex::new(None));
    if let Ok(mut guard) = slot.lock() {
        *guard = Some(notify.clone());
    }
    std::thread::Builder::new()
        .name("pulse-bt-watch".into())
        .spawn(move || {
            init_winrt();
            let selectors = [
                BluetoothDevice::GetDeviceSelectorFromPairingState(true).ok(),
                BluetoothLEDevice::GetDeviceSelectorFromPairingState(true).ok(),
            ];
            let mut watchers = Vec::new();
            for selector in selectors.into_iter().flatten() {
                if let Ok(watcher) = DeviceInformation::CreateWatcherAqsFilter(&selector) {
                    let tx = notify.clone();
                    let handler = windows::Foundation::TypedEventHandler::new(move |_, _| {
                        let _ = tx.send(());
                        Ok(())
                    });
                    let _ = watcher.Added(&handler);
                    let tx = notify.clone();
                    let handler = windows::Foundation::TypedEventHandler::new(move |_, _| {
                        let _ = tx.send(());
                        Ok(())
                    });
                    let _ = watcher.Updated(&handler);
                    let tx = notify.clone();
                    let handler = windows::Foundation::TypedEventHandler::new(move |_, _| {
                        let _ = tx.send(());
                        Ok(())
                    });
                    let _ = watcher.Removed(&handler);
                    let _ = watcher.Start();
                    watchers.push(watcher);
                }
            }
            loop {
                std::thread::sleep(Duration::from_secs(3600));
                let _ = &watchers;
            }
        })
        .ok();
}

fn wait_op<T: windows::core::RuntimeType + 'static>(
    op: windows::core::Result<windows_future::IAsyncOperation<T>>,
) -> windows::core::Result<T> {
    let op = op?;
    loop {
        match op.Status()?.0 {
            1 => return op.GetResults(),
            0 => std::thread::sleep(Duration::from_millis(15)),
            _ => {
                return Err(windows::core::Error::from_hresult(
                    op.ErrorCode().unwrap_or(windows::core::HRESULT(-2147467259)),
                ));
            }
        }
    }
}

fn init_winrt() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
    });
}

fn list_classic(
    batteries: &HashMap<String, u8>,
    refresh_battery: bool,
    last_battery: &HashMap<String, Option<u8>>,
) -> Vec<RawDevice> {
    let mut out = Vec::new();
    unsafe {
        let params = BLUETOOTH_FIND_RADIO_PARAMS {
            dwSize: std::mem::size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32,
        };
        let mut radio = HANDLE::default();
        let Ok(find_radio) = BluetoothFindFirstRadio(&params, &mut radio) else {
            return out;
        };
        let search = BLUETOOTH_DEVICE_SEARCH_PARAMS {
            dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
            fReturnAuthenticated: true.into(),
            fReturnRemembered: true.into(),
            fReturnUnknown: false.into(),
            fReturnConnected: true.into(),
            fIssueInquiry: false.into(),
            cTimeoutMultiplier: 0,
            hRadio: radio,
        };
        let mut info = BLUETOOTH_DEVICE_INFO {
            dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
            ..Default::default()
        };
        if let Ok(find) = BluetoothFindFirstDevice(&search, &mut info) {
            loop {
                let address = info.Address.Anonymous.ullLong;
                let mac = format_mac(address);
                let name = wchar_to_string(&info.szName);
                if !name.is_empty() {
                    let id = format!("bt:{mac}");
                    let battery = if refresh_battery {
                        batteries.get(&mac).copied()
                    } else {
                        last_battery.get(&id).copied().flatten().or_else(|| batteries.get(&mac).copied())
                    };
                    let rssi = if info.fConnected == true {
                        refresh_rssi(radio, address).or_else(|| winrt_rssi(address, false))
                    } else {
                        None
                    };
                    out.push(RawDevice {
                        id,
                        kind: classify_classic(info.ulClassofDevice, &name),
                        name,
                        connection: ConnectionKind::Bluetooth,
                        connected: info.fConnected == true,
                        battery,
                        rssi,
                        address: Some(address),
                    });
                }
                info = BLUETOOTH_DEVICE_INFO {
                    dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
                    ..Default::default()
                };
                if BluetoothFindNextDevice(find, &mut info).is_err() {
                    break;
                }
            }
            let _ = BluetoothFindDeviceClose(find);
        }
        let _ = BluetoothFindRadioClose(find_radio);
        let _ = CloseHandle(radio);
    }
    out
}

fn list_le(
    batteries: &HashMap<String, u8>,
    refresh_battery: bool,
    last_battery: &HashMap<String, Option<u8>>,
) -> Vec<RawDevice> {
    let mut out = Vec::new();
    let Ok(selector) = BluetoothLEDevice::GetDeviceSelectorFromPairingState(true) else {
        return out;
    };
    let Ok(found) = wait_op(DeviceInformation::FindAllAsyncAqsFilter(&selector)) else {
        return out;
    };
    for info in found {
        let Ok(id) = info.Id() else { continue };
        let Ok(device) = wait_op(BluetoothLEDevice::FromIdAsync(&id)) else {
            continue;
        };
        let address = device.BluetoothAddress().unwrap_or(0);
        if address == 0 {
            continue;
        }
        let mac = format_mac(address);
        let name = device
            .Name()
            .or_else(|_| info.Name())
            .map(|n| n.to_string())
            .unwrap_or_else(|_| "Bluetooth".into());
        let pulse_id = format!("ble:{mac}");
        let battery = if refresh_battery {
            batteries
                .get(&mac)
                .copied()
                .or_else(|| read_gatt_battery(&device))
        } else {
            last_battery
                .get(&pulse_id)
                .copied()
                .flatten()
                .or_else(|| batteries.get(&mac).copied())
        };
        out.push(RawDevice {
            id: pulse_id,
            kind: classify_le(device.Appearance().ok().and_then(|a| a.RawValue().ok()), &name),
            name,
            connection: ConnectionKind::Bluetooth,
            connected: device.ConnectionStatus() == Ok(BluetoothConnectionStatus::Connected),
            battery,
            rssi: winrt_rssi(address, true),
            address: Some(address),
        });
    }
    out
}

fn list_usb(
    batteries: &HashMap<String, u8>,
    refresh_battery: bool,
    last_battery: &HashMap<String, Option<u8>>,
) -> Vec<RawDevice> {
    let mut grouped: HashMap<String, RawDevice> = HashMap::new();
    for node in pnp_nodes() {
        let id_upper = node.instance_id.to_uppercase();
        if id_upper.starts_with("BTHENUM\\") || id_upper.starts_with("BTHLE\\") {
            continue;
        }
        if !(id_upper.starts_with("HID\\") || id_upper.starts_with("USB\\")) {
            continue;
        }
        let battery = batteries
            .get(&node.instance_id)
            .copied()
            .or_else(|| node.battery);
        if !looks_like_wireless_peripheral(&node.name, &node.instance_id) && battery.is_none() {
            continue;
        }
        if matches!(classify_name(&node.name), DeviceKind::Other) && battery.is_none() {
            continue;
        }
        let pulse_id = usb_pulse_id(&node.instance_id);
        let battery = if refresh_battery {
            battery
        } else {
            last_battery.get(&pulse_id).copied().flatten().or(battery)
        };
        let incoming = RawDevice {
            id: pulse_id.clone(),
            kind: classify_name(&node.name),
            name: node.name,
            connection: ConnectionKind::Usb,
            connected: node.present,
            battery,
            rssi: None,
            address: None,
        };
        grouped
            .entry(pulse_id)
            .and_modify(|existing| merge_usb(existing, incoming.clone()))
            .or_insert(incoming);
    }
    grouped.into_values().collect()
}

fn usb_pulse_id(instance_id: &str) -> String {
        if let Some((vid, pid)) = super::hid_battery::vid_pid_from_id(instance_id) {
        format!("usb:{vid:04X}:{pid:04X}")
    } else {
        format!("usb:{instance_id}")
    }
}

fn merge_usb(existing: &mut RawDevice, incoming: RawDevice) {
    existing.connected |= incoming.connected;
    if existing.battery.is_none() {
        existing.battery = incoming.battery;
    }
    if usb_kind_rank(incoming.kind) > usb_kind_rank(existing.kind) {
        existing.kind = incoming.kind;
    }
    if usb_name_rank(&incoming.name) > usb_name_rank(&existing.name) {
        existing.name = incoming.name;
    }
}

fn usb_kind_rank(kind: DeviceKind) -> u8 {
    match kind {
        DeviceKind::Headphones => 4,
        DeviceKind::Mouse => 3,
        DeviceKind::Gamepad => 2,
        DeviceKind::Keyboard => 1,
        DeviceKind::Other => 0,
    }
}

fn usb_name_rank(name: &str) -> u8 {
    let n = name.to_lowercase();
    if n.contains("hid-compliant")
        || n.contains("hid keyboard")
        || n.contains("usb input device")
        || n.contains("usb receiver")
        || n.contains("lightspeed receiver")
    {
        0
    } else if n.is_empty() {
        0
    } else {
        1
    }
}

fn keep_listed_device(device: &RawDevice) -> bool {
    if device.connection != ConnectionKind::Usb {
        return true;
    }
    if device.battery.is_some() {
        return true;
    }
    let name = device.name.to_lowercase();
    let generic = name.contains("hid-compliant")
        || name.contains("hid keyboard")
        || name.contains("usb input device")
        || name.contains("usb receiver");
    !generic
}

fn overlay_hid_battery(
    devices: &mut Vec<RawDevice>,
    readings: &[super::hid_battery::HidBattery],
    last_battery: &HashMap<String, Option<u8>>,
) {
    for reading in readings {
        let pulse_id = format!("usb:{:04X}:{:04X}", reading.vid, reading.pid);
        if let Some(device) = devices.iter_mut().find(|d| d.id == pulse_id) {
            if reading.percent.is_some() {
                device.battery = reading.percent;
            }
            if let Some(name) = reading.name.as_ref() {
                if usb_name_rank(name) >= usb_name_rank(&device.name) {
                    device.name = name.clone();
                }
            }
            if matches!(device.kind, DeviceKind::Other | DeviceKind::Keyboard) {
                device.kind = reading.kind;
            }
        } else {
            devices.push(RawDevice {
                id: pulse_id,
                name: reading
                    .name
                    .clone()
                    .unwrap_or_else(|| format!("{:04X}:{:04X}", reading.vid, reading.pid)),
                kind: reading.kind,
                connection: ConnectionKind::Usb,
                connected: true,
                battery: reading.percent.or_else(|| {
                    last_battery
                        .get(&format!("usb:{:04X}:{:04X}", reading.vid, reading.pid))
                        .copied()
                        .flatten()
                }),
                rssi: None,
                address: None,
            });
        }
    }
}

fn overlay_xinput_battery(devices: &mut [RawDevice]) {
    for index in 0..XUSER_MAX_COUNT {
        let mut state = XINPUT_STATE::default();
        let connected = unsafe { XInputGetState(index, &mut state) } == 0;
        if !connected {
            continue;
        }
        let mut info = windows::Win32::UI::Input::XboxController::XINPUT_BATTERY_INFORMATION::default();
        let ok = unsafe {
            XInputGetBatteryInformation(index, BATTERY_DEVTYPE_GAMEPAD, &mut info)
        } == 0;
        if !ok {
            continue;
        }
        let percent = match info.BatteryLevel {
            BATTERY_LEVEL_EMPTY => 5,
            BATTERY_LEVEL_LOW => 20,
            BATTERY_LEVEL_MEDIUM => 55,
            BATTERY_LEVEL_FULL => 100,
            _ => continue,
        };
        if let Some(device) = devices.iter_mut().find(|d| {
            d.kind == DeviceKind::Gamepad
                && d.connected
                && d.name.to_lowercase().contains("xbox")
                && d.battery.is_none()
        }) {
            device.battery = Some(percent);
        }
    }
}

fn set_connection(id: &str, connect: bool) -> Result<(), String> {
    if let Some(mac) = id.strip_prefix("bt:").or_else(|| id.strip_prefix("ble:")) {
        let address = parse_mac(mac).ok_or_else(|| "bad bluetooth address".to_string())?;
        if switch_services(address, connect) {
            Ok(())
        } else {
            Err("Windows could not change the Bluetooth connection".into())
        }
    } else if id.starts_with("usb:") {
        Err("USB dongle connect and disconnect needs a Windows device check".into())
    } else {
        Err("unknown device".into())
    }
}

fn switch_services(address: u64, connect: bool) -> bool {
    unsafe {
        let params = BLUETOOTH_FIND_RADIO_PARAMS {
            dwSize: std::mem::size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32,
        };
        let mut radio = HANDLE::default();
        let Ok(find) = BluetoothFindFirstRadio(&params, &mut radio) else {
            return false;
        };
        let mut info = BLUETOOTH_DEVICE_INFO {
            dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
            ..Default::default()
        };
        info.Address.Anonymous.ullLong = address;
        let mut any = false;
        if BluetoothGetDeviceInfo(Some(radio), &mut info) == 0 {
            let mut guids = [GUID::zeroed(); 32];
            let mut count = guids.len() as u32;
            let installed = if BluetoothEnumerateInstalledServices(
                Some(radio),
                &info,
                &mut count,
                Some(guids.as_mut_ptr()),
            ) == 0
            {
                &guids[..(count as usize).min(guids.len())]
            } else {
                &[]
            };
            let mut services: Vec<GUID> = installed
                .iter()
                .copied()
                .filter(|g| KNOWN_SERVICES.contains(g))
                .collect();
            if services.is_empty() && connect {
                services = vec![A2DP_SINK, HANDSFREE, HID];
            }
            for guid in services {
                if connect {
                    let _ = BluetoothSetServiceState(
                        Some(radio),
                        &info,
                        &guid,
                        BLUETOOTH_SERVICE_DISABLE,
                    );
                }
                let flag = if connect {
                    BLUETOOTH_SERVICE_ENABLE
                } else {
                    BLUETOOTH_SERVICE_DISABLE
                };
                any |= BluetoothSetServiceState(Some(radio), &info, &guid, flag) == 0;
            }
        }
        let _ = BluetoothFindRadioClose(find);
        let _ = CloseHandle(radio);
        any
    }
}

fn refresh_rssi(radio: HANDLE, address: u64) -> Option<i16> {
    unsafe {
        let mut info = BLUETOOTH_DEVICE_INFO {
            dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
            ..Default::default()
        };
        info.Address.Anonymous.ullLong = address;
        let _ = BluetoothGetDeviceInfo(Some(radio), &mut info);
        None
    }
}

fn winrt_rssi(address: u64, le: bool) -> Option<i16> {
    let device_id = if le {
        wait_op(BluetoothLEDevice::FromBluetoothAddressAsync(address))
            .ok()?
            .DeviceId()
            .ok()?
    } else {
        wait_op(BluetoothDevice::FromBluetoothAddressAsync(address))
            .ok()?
            .DeviceId()
            .ok()?
    };
    let props = windows_collections::IIterable::<HSTRING>::from(vec![HSTRING::from(
        "System.Devices.Aep.SignalStrength",
    )]);
    let info = wait_op(DeviceInformation::CreateFromIdAsyncAdditionalProperties(
        &device_id, &props,
    ))
    .ok()?;
    let map = info.Properties().ok()?;
    let value = map
        .Lookup(&HSTRING::from("System.Devices.Aep.SignalStrength"))
        .ok()?;
    let property: windows::Foundation::IPropertyValue = value.cast().ok()?;
    let rssi = property.GetInt32().ok()?;
    (rssi < 0).then_some(rssi as i16)
}

fn read_gatt_battery(device: &BluetoothLEDevice) -> Option<u8> {
    use windows::Devices::Bluetooth::GenericAttributeProfile::{
        GattCommunicationStatus, GattSharingMode,
    };
    let service_uuid = GUID::from_u128(0x0000180F_0000_1000_8000_00805F9B34FB);
    let characteristic_uuid = GUID::from_u128(0x00002A19_0000_1000_8000_00805F9B34FB);
    let services = wait_op(device.GetGattServicesForUuidWithCacheModeAsync(
        service_uuid,
        windows::Devices::Bluetooth::BluetoothCacheMode::Uncached,
    ))
    .ok()?;
    if services.Status().ok()? != GattCommunicationStatus::Success {
        return None;
    }
    let list = services.Services().ok()?;
    let service = list.into_iter().next()?;
    let _ = wait_op(service.OpenAsync(GattSharingMode::SharedReadAndWrite));
    let chars = wait_op(service.GetCharacteristicsForUuidAsync(characteristic_uuid)).ok()?;
    if chars.Status().ok()? != GattCommunicationStatus::Success {
        return None;
    }
    let characteristic = chars.Characteristics().ok()?.into_iter().next()?;
    let read = wait_op(characteristic.ReadValueAsync()).ok()?;
    if read.Status().ok()? != GattCommunicationStatus::Success {
        return None;
    }
    let buffer = read.Value().ok()?;
    let reader = windows::Storage::Streams::DataReader::FromBuffer(&buffer).ok()?;
    reader.ReadByte().ok()
}

struct PnpNode {
    instance_id: String,
    name: String,
    battery: Option<u8>,
    present: bool,
}

fn pnp_nodes() -> Vec<PnpNode> {
    let mut nodes = Vec::new();
    for instance_id in device_id_list() {
        let Some(devinst) = locate_devnode(&instance_id) else {
            continue;
        };
        let name = read_string_prop(devinst, PKEY_DEVICE_FRIENDLY_NAME)
            .or_else(|| read_string_prop(devinst, PKEY_DEVICE_DEVICE_DESC))
            .unwrap_or_default();
        nodes.push(PnpNode {
            battery: read_battery_prop(devinst),
            instance_id,
            name,
            present: true,
        });
    }
    nodes
}

fn pnp_batteries() -> HashMap<String, u8> {
    let mut map = HashMap::new();
    for node in pnp_nodes() {
        let Some(battery) = node.battery else { continue };
        map.insert(node.instance_id.clone(), battery);
        if let Some(mac) = mac_from_instance(&node.instance_id) {
            map.entry(mac).or_insert(battery);
        }
    }
    map
}

fn device_id_list() -> Vec<String> {
    unsafe {
        let mut len = 0u32;
        if CM_Get_Device_ID_List_SizeW(&mut len, PCWSTR::null(), CM_GETIDLIST_FILTER_PRESENT)
            != CR_SUCCESS
            || len == 0
        {
            return Vec::new();
        }
        let mut buf = vec![0u16; len as usize];
        if CM_Get_Device_ID_ListW(PCWSTR::null(), &mut buf, CM_GETIDLIST_FILTER_PRESENT) != CR_SUCCESS
        {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut start = 0usize;
        for (i, ch) in buf.iter().enumerate() {
            if *ch == 0 {
                if i == start {
                    break;
                }
                out.push(String::from_utf16_lossy(&buf[start..i]));
                start = i + 1;
            }
        }
        out
    }
}

fn locate_devnode(instance_id: &str) -> Option<u32> {
    let wide = to_wide(instance_id);
    let mut devinst = 0u32;
    let cr = unsafe { CM_Locate_DevNodeW(&mut devinst, PCWSTR(wide.as_ptr()), CM_LOCATE_DEVNODE_NORMAL) };
    if cr == CR_SUCCESS {
        Some(devinst)
    } else {
        None
    }
}

fn read_battery_prop(devinst: u32) -> Option<u8> {
    let mut prop_type = DEVPROPTYPE(0);
    let mut size = 4u32;
    let mut buf = [0u8; 4];
    let cr = unsafe {
        CM_Get_DevNode_PropertyW(
            devinst,
            &DEVPKEY_BLUETOOTH_BATTERY,
            &mut prop_type,
            Some(buf.as_mut_ptr()),
            &mut size,
            0,
        )
    };
    if cr != CR_SUCCESS || size == 0 {
        return None;
    }
    if prop_type == DEVPROP_TYPE_BYTE && buf[0] <= 100 {
        Some(buf[0])
    } else if prop_type == DEVPROP_TYPE_UINT32 && size >= 4 {
        let value = u32::from_le_bytes(buf);
        (value <= 100).then_some(value as u8)
    } else {
        None
    }
}

fn read_string_prop(devinst: u32, key: DEVPROPKEY) -> Option<String> {
    let mut prop_type = DEVPROPTYPE(0);
    let mut size = 0u32;
    let _ = unsafe {
        CM_Get_DevNode_PropertyW(devinst, &key, &mut prop_type, None, &mut size, 0)
    };
    if size == 0 {
        return None;
    }
    let mut buf = vec![0u8; size as usize];
    let cr = unsafe {
        CM_Get_DevNode_PropertyW(
            devinst,
            &key,
            &mut prop_type,
            Some(buf.as_mut_ptr()),
            &mut size,
            0,
        )
    };
    if cr != CR_SUCCESS || prop_type != DEVPROP_TYPE_STRING {
        return None;
    }
    let u16s: Vec<u16> = buf
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|c| *c != 0)
        .collect();
    let value = String::from_utf16_lossy(&u16s);
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

fn classify_classic(class: u32, name: &str) -> DeviceKind {
    let named = classify_name(name);
    if !matches!(named, DeviceKind::Other) {
        return named;
    }
    match (class >> 8) & 0x1F {
        0x04 => DeviceKind::Headphones,
        0x05 if class & 0xC0 == 0x80 => DeviceKind::Mouse,
        0x05 if class & 0x40 != 0 => DeviceKind::Keyboard,
        0x05 => DeviceKind::Gamepad,
        _ => DeviceKind::Other,
    }
}

fn classify_le(appearance: Option<u16>, name: &str) -> DeviceKind {
    let named = classify_name(name);
    if !matches!(named, DeviceKind::Other) {
        return named;
    }
    match appearance.map(|raw| (raw >> 6, raw & 0x3F)) {
        Some((15, 1)) => DeviceKind::Keyboard,
        Some((15, 2)) => DeviceKind::Mouse,
        Some((15, 3 | 4)) => DeviceKind::Gamepad,
        Some((33 | 34 | 37, _)) => DeviceKind::Headphones,
        _ => DeviceKind::Other,
    }
}

fn same_device(a: &RawDevice, b: &RawDevice) -> bool {
    if a.id == b.id {
        return true;
    }
    match (a.address, b.address) {
        (Some(left), Some(right)) if left == right && left != 0 => true,
        _ => false,
    }
}

fn merge_device(existing: &mut RawDevice, incoming: RawDevice) {
    existing.connected |= incoming.connected;
    if existing.battery.is_none() {
        existing.battery = incoming.battery;
    }
    if existing.rssi.is_none() {
        existing.rssi = incoming.rssi;
    }
    if existing.name.is_empty() {
        existing.name = incoming.name;
    }
    if matches!(existing.kind, DeviceKind::Other) {
        existing.kind = incoming.kind;
    }
}

fn format_mac(address: u64) -> String {
    format!(
        "{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}",
        (address >> 40) & 0xFF,
        (address >> 32) & 0xFF,
        (address >> 24) & 0xFF,
        (address >> 16) & 0xFF,
        (address >> 8) & 0xFF,
        address & 0xFF
    )
}

fn parse_mac(mac: &str) -> Option<u64> {
    u64::from_str_radix(mac, 16).ok()
}

fn mac_from_instance(instance_id: &str) -> Option<String> {
    let upper = instance_id.to_uppercase();
    let bytes: Vec<char> = upper.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    // Bluetooth instance IDs usually end with a 12-hex MAC.
    if upper.contains("BTH") {
        let hex: String = upper
            .chars()
            .filter(|c| c.is_ascii_hexdigit())
            .collect();
        if hex.len() >= 12 {
            return Some(hex[hex.len() - 12..].to_string());
        }
    }
    let _ = bytes;
    None
}

fn wchar_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len]).trim().to_string()
}

fn to_wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

#[allow(dead_code)]
fn _keep_propertykey(_: PROPERTYKEY, _: HSTRING) {}
