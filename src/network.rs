use std::{ffi::c_void, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::{HANDLE, HWND},
    NetworkManagement::IpHelper::{
        CancelMibChangeNotify2, GetNetworkConnectivityHint, NotifyNetworkConnectivityHintChange,
    },
    Networking::WinSock::*,
    UI::WindowsAndMessaging::{PostMessageW, WM_APP},
};

pub const CHANGED: u32 = WM_APP + 2;
pub const OFFLINE: &str = "Sin conexión a internet";

fn disconnected(level: NL_NETWORK_CONNECTIVITY_LEVEL_HINT) -> bool {
    [
        NetworkConnectivityLevelHintNone,
        NetworkConnectivityLevelHintLocalAccess,
        NetworkConnectivityLevelHintConstrainedInternetAccess,
    ]
    .contains(&level)
}

pub fn offline() -> bool {
    let mut hint = NL_NETWORK_CONNECTIVITY_HINT::default();
    // SAFETY: Windows writes to a live, correctly sized structure. Unknown is not proof of failure.
    unsafe { GetNetworkConnectivityHint(&mut hint) == 0 && disconnected(hint.ConnectivityLevel) }
}

unsafe extern "system" fn changed(context: *const c_void, _: NL_NETWORK_CONNECTIVITY_HINT) {
    // SAFETY: context is an opaque HWND, never dereferenced. Post only; UI rechecks current state.
    unsafe {
        PostMessageW(context.cast_mut(), CHANGED, 0, 0);
    }
}

pub struct Monitor(HANDLE);
impl Monitor {
    pub fn listen(w: HWND) -> Self {
        let mut handle = null_mut();
        // SAFETY: the callback is static and holds no pointer to application data.
        unsafe {
            if NotifyNetworkConnectivityHintChange(Some(changed), w, false, &mut handle) != 0 {
                handle = null_mut();
            }
        }
        Self(handle)
    }
    pub fn active(&self) -> bool {
        !self.0.is_null()
    }
}
impl Drop for Monitor {
    fn drop(&mut self) {
        // SAFETY: unregister once on the UI thread, never inside the callback.
        if self.active() {
            unsafe {
                CancelMibChangeNotify2(self.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_known_outages_block_access() {
        assert!(disconnected(NetworkConnectivityLevelHintLocalAccess));
        assert!(disconnected(NetworkConnectivityLevelHintNone));
        assert!(disconnected(
            NetworkConnectivityLevelHintConstrainedInternetAccess
        ));
        assert!(!disconnected(NetworkConnectivityLevelHintUnknown));
        assert!(!disconnected(NetworkConnectivityLevelHintInternetAccess));
    }
}
