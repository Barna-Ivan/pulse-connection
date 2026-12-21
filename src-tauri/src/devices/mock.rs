use crate::classify::classify_name;
use crate::devices::DeviceSource;
use crate::models::{ConnectionKind, RawDevice};

pub struct MockSource {
    devices: Vec<RawDevice>,
    tick: u32,
}

impl MockSource {
    pub fn new() -> Self {
        Self {
            devices: vec![
                raw(
                    "bt:A1B2C3D4E501",
                    "Sony WH-1000XM5",
                    ConnectionKind::Bluetooth,
                    true,
                    Some(72),
                    Some(-52),
                ),
                raw(
                    "usb:logitech-mx",
                    "MX Master 3 Wireless Mouse",
                    ConnectionKind::Usb,
                    true,
                    Some(41),
                    None,
                ),
                raw(
                    "bt:A1B2C3D4E502",
                    "Keychron K2 Keyboard",
                    ConnectionKind::Bluetooth,
                    false,
                    Some(88),
                    None,
                ),
                raw(
                    "bt:A1B2C3D4E503",
                    "DualSense Wireless Controller",
                    ConnectionKind::Bluetooth,
                    true,
                    Some(16),
                    Some(-81),
                ),
            ],
            tick: 0,
        }
    }
}

impl DeviceSource for MockSource {
    fn name(&self) -> &'static str {
        "mock"
    }

    fn list(&mut self, refresh_battery: bool) -> Vec<RawDevice> {
        self.tick = self.tick.wrapping_add(1);
        if refresh_battery {
            for device in &mut self.devices {
                if device.connected {
                    if let Some(battery) = device.battery.as_mut() {
                        if *battery > 1 && self.tick % 2 == 0 {
                            *battery -= 1;
                        }
                    }
                }
            }
        }
        self.devices.clone()
    }

    fn connect(&mut self, id: &str) -> Result<(), String> {
        let device = self
            .devices
            .iter_mut()
            .find(|d| d.id == id)
            .ok_or_else(|| "device not found".to_string())?;
        device.connected = true;
        if device.rssi.is_none() && device.connection == ConnectionKind::Bluetooth {
            device.rssi = Some(-64);
        }
        Ok(())
    }

    fn disconnect(&mut self, id: &str) -> Result<(), String> {
        let device = self
            .devices
            .iter_mut()
            .find(|d| d.id == id)
            .ok_or_else(|| "device not found".to_string())?;
        device.connected = false;
        Ok(())
    }
}

fn raw(
    id: &str,
    name: &str,
    connection: ConnectionKind,
    connected: bool,
    battery: Option<u8>,
    rssi: Option<i16>,
) -> RawDevice {
    RawDevice {
        id: id.into(),
        name: name.into(),
        kind: classify_name(name),
        connection,
        connected,
        battery,
        rssi,
        address: None,
    }
}
