//! Checks whether this PC can render Minecraft with Vulkan (needs Vulkan 1.2+).

use ash::vk;

/// True when the Vulkan driver loads and at least one GPU reports Vulkan 1.2 or newer.
/// Never panics: any failure simply means "use OpenGL".
pub fn supports_vulkan_1_2() -> bool {
    std::panic::catch_unwind(probe).unwrap_or(false)
}

fn probe() -> bool {
    let entry = match unsafe { ash::Entry::load() } {
        Ok(e) => e,
        Err(_) => return false,
    };
    let instance_version = match unsafe { entry.try_enumerate_instance_version() } {
        Ok(Some(v)) => v,
        Ok(None) => vk::API_VERSION_1_0,
        Err(_) => return false,
    };
    if instance_version < vk::API_VERSION_1_2 {
        return false;
    }
    let app = vk::ApplicationInfo::default()
        .api_version(vk::API_VERSION_1_2)
        .application_name(c"mikraze-vulkan-probe");
    let info = vk::InstanceCreateInfo::default().application_info(&app);
    let instance = match unsafe { entry.create_instance(&info, None) } {
        Ok(i) => i,
        Err(_) => return false,
    };
    let ok = unsafe { instance.enumerate_physical_devices() }
        .map(|devices| {
            devices.iter().any(|d| {
                let props = unsafe { instance.get_physical_device_properties(*d) };
                props.api_version >= vk::API_VERSION_1_2
            })
        })
        .unwrap_or(false);
    unsafe { instance.destroy_instance(None) };
    ok
}

/// Minecraft 26.2 and newer render with Vulkan out of the box.
pub fn vanilla_has_vulkan(mc: &str) -> bool {
    let mut parts = mc.split(|c: char| !c.is_ascii_digit());
    let major: u32 = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    let minor: u32 = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    major > 26 || (major == 26 && minor >= 2)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn vanilla_vulkan_versions() {
        assert!(!vanilla_has_vulkan("1.21.11"));
        assert!(!vanilla_has_vulkan("26.1.2"));
        assert!(vanilla_has_vulkan("26.2"));
        assert!(vanilla_has_vulkan("26.3.1"));
        assert!(vanilla_has_vulkan("26.2-snapshot-1"));
        assert!(vanilla_has_vulkan("27.1"));
    }
    #[test]
    fn probe_does_not_crash() {
        let _ = supports_vulkan_1_2();
    }
}
