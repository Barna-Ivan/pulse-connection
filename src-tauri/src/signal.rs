use crate::models::{ConnectionKind, SignalQuality};

pub fn quality_from_rssi(rssi: i16) -> SignalQuality {
    if rssi >= -60 {
        SignalQuality::Good
    } else if rssi >= -75 {
        SignalQuality::Normal
    } else {
        SignalQuality::Poor
    }
}

pub fn resolve_signal(
    connection: ConnectionKind,
    connected: bool,
    rssi: Option<i16>,
) -> Option<SignalQuality> {
    if !connected {
        return None;
    }
    if let Some(value) = rssi.filter(|v| *v < 0) {
        return Some(quality_from_rssi(value));
    }
    match connection {
        ConnectionKind::Usb => Some(SignalQuality::Good),
        ConnectionKind::Bluetooth => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_rssi_bands() {
        assert_eq!(quality_from_rssi(-50), SignalQuality::Good);
        assert_eq!(quality_from_rssi(-60), SignalQuality::Good);
        assert_eq!(quality_from_rssi(-61), SignalQuality::Normal);
        assert_eq!(quality_from_rssi(-75), SignalQuality::Normal);
        assert_eq!(quality_from_rssi(-76), SignalQuality::Poor);
    }

    #[test]
    fn usb_connected_is_good_without_rssi() {
        assert_eq!(
            resolve_signal(ConnectionKind::Usb, true, None),
            Some(SignalQuality::Good)
        );
        assert_eq!(resolve_signal(ConnectionKind::Bluetooth, false, Some(-40)), None);
    }
}
