use crate::models::DeviceKind;

pub fn classify_name(name: &str) -> DeviceKind {
    let n = name.to_lowercase();
    const HEADPHONES: &[&str] = &[
        "headphone",
        "headset",
        "earbud",
        "earbuds",
        "airpods",
        "buds",
        "wh-",
        "wf-",
        "sony wh",
        "наушник",
        "навушник",
        "гарнітур",
        "гарнитур",
    ];
    const MOUSE: &[&str] = &["mouse", "mice", "миша", "мыш"];
    const KEYBOARD: &[&str] = &["keyboard", "keys", "клавіатур", "клавиатур"];
    const GAMEPAD: &[&str] = &[
        "dualsense",
        "dualshock",
        "xbox",
        "gamepad",
        "joystick",
        "джойстик",
        "геймпад",
    ];

    if HEADPHONES.iter().any(|k| n.contains(k)) {
        DeviceKind::Headphones
    } else if GAMEPAD.iter().any(|k| n.contains(k)) {
        DeviceKind::Gamepad
    } else if MOUSE.iter().any(|k| n.contains(k)) {
        DeviceKind::Mouse
    } else if KEYBOARD.iter().any(|k| n.contains(k)) {
        DeviceKind::Keyboard
    } else {
        DeviceKind::Other
    }
}

pub fn default_icon(kind: DeviceKind) -> &'static str {
    match kind {
        DeviceKind::Headphones => "headphones",
        DeviceKind::Mouse => "mouse",
        DeviceKind::Keyboard => "keyboard",
        DeviceKind::Gamepad => "gamepad",
        DeviceKind::Other => "device",
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn looks_like_wireless_peripheral(name: &str, instance_id: &str) -> bool {
    let n = name.to_lowercase();
    let id = instance_id.to_uppercase();
    if n.is_empty() {
        return false;
    }
    let skip = [
        "consumer control",
        "system controller",
        "gpio",
        "radio",
        "enumerator",
        "virtual",
        "root hub",
    ];
    if skip.iter().any(|k| n.contains(k)) {
        return false;
    }
    let wireless = [
        "wireless",
        "receiver",
        "dongle",
        "unifying",
        "bolt",
        "2.4",
        "lightspeed",
        "nano",
    ]
    .iter()
    .any(|k| n.contains(k));
    let kind = classify_name(name);
    let peripheral = !matches!(kind, DeviceKind::Other) || wireless;
    let hid_or_usb = id.starts_with("HID\\")
        || id.starts_with("USB\\")
        || id.starts_with("BTHENUM\\")
        || id.contains("VID_");
    peripheral && hid_or_usb && (wireless || !matches!(kind, DeviceKind::Other))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_common_names() {
        assert_eq!(classify_name("Sony WH-1000XM5"), DeviceKind::Headphones);
        assert_eq!(classify_name("MX Master 3 Mouse"), DeviceKind::Mouse);
        assert_eq!(classify_name("Keychron K2 Keyboard"), DeviceKind::Keyboard);
        assert_eq!(classify_name("DualSense Wireless Controller"), DeviceKind::Gamepad);
        assert_eq!(classify_name("AURA LED Controller"), DeviceKind::Other);
        assert_eq!(classify_name("Unknown gadget"), DeviceKind::Other);
    }
}
