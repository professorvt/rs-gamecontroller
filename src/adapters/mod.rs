//! Operating system adapters.

pub mod linux;
pub mod xinput;

use crate::manager::Adapter;

/// The adapter of the current operating system, or `None` when there is none.
#[must_use]
pub fn default_adapter() -> Option<Box<dyn Adapter>> {
    #[cfg(target_os = "linux")]
    {
        Some(Box::new(linux::LinuxJoystickAdapter::new()))
    }
    #[cfg(windows)]
    {
        xinput::XInputAdapter::new()
            .ok()
            .map(|adapter| Box::new(adapter) as Box<dyn Adapter>)
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        None
    }
}
