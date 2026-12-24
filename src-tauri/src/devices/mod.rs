use crate::models::RawDevice;

mod mock;
#[cfg(windows)]
mod hid_battery;
#[cfg(windows)]
mod windows;

pub trait DeviceSource: Send {
    fn name(&self) -> &'static str;
    fn list(&mut self, refresh_battery: bool) -> Vec<RawDevice>;
    fn connect(&mut self, id: &str) -> Result<(), String>;
    fn disconnect(&mut self, id: &str) -> Result<(), String>;
}

pub fn create_source() -> Box<dyn DeviceSource> {
    if std::env::var("PULSE_MOCK").ok().as_deref() == Some("1") {
        return Box::new(mock::MockSource::new());
    }
    platform_source()
}

#[cfg(windows)]
fn platform_source() -> Box<dyn DeviceSource> {
    Box::new(windows::WindowsSource::new())
}

#[cfg(not(windows))]
fn platform_source() -> Box<dyn DeviceSource> {
    Box::new(mock::MockSource::new())
}

pub fn start_watchers(notify: std::sync::mpsc::Sender<()>) {
    #[cfg(windows)]
    {
        if std::env::var("PULSE_MOCK").ok().as_deref() != Some("1") {
            windows::start_watchers(notify);
            return;
        }
    }
    let _ = notify;
}
