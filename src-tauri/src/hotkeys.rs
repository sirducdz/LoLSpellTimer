use std::sync::mpsc::sync_channel;
use tauri::{AppHandle, Emitter};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
    MOD_SHIFT, VK_BACK,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetMessageW, PeekMessageW, PostThreadMessageW, MSG, PM_NOREMOVE, WM_HOTKEY, WM_USER,
};

const WM_APP_SET_ENABLED: u32 = WM_USER + 100;

#[derive(Debug, Clone, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyEventPayload {
    pub action: String,
    pub index: usize,
}

pub struct HotkeyController {
    thread_id: u32,
}

impl HotkeyController {
    pub fn set_enabled(&self, enabled: bool) {
        unsafe {
            let _ = PostThreadMessageW(
                self.thread_id,
                WM_APP_SET_ENABLED,
                WPARAM(if enabled { 1 } else { 0 }),
                LPARAM(0),
            );
        }
    }
}

struct HotkeySpec {
    id: i32,
    mods: HOT_KEY_MODIFIERS,
    vk: u32,
}

fn build_hotkey_specs() -> Vec<HotkeySpec> {
    let mut specs = Vec::with_capacity(33);
    let mod_alt = MOD_ALT | MOD_NOREPEAT;
    let mod_ctrl_alt = MOD_CONTROL | MOD_ALT | MOD_NOREPEAT;
    let mod_alt_shift = MOD_ALT | MOD_SHIFT | MOD_NOREPEAT;

    for i in 0..5_i32 {
        let top_vk = 0x31_u32 + i as u32; // '1'..'5'
        let numpad_vk = 0x61_u32 + i as u32; // Numpad1..Numpad5

        specs.push(HotkeySpec { id: 101 + i, mods: mod_alt, vk: top_vk });
        specs.push(HotkeySpec { id: 111 + i, mods: mod_alt, vk: numpad_vk });

        specs.push(HotkeySpec { id: 201 + i, mods: mod_ctrl_alt, vk: top_vk });
        specs.push(HotkeySpec { id: 211 + i, mods: mod_ctrl_alt, vk: numpad_vk });

        specs.push(HotkeySpec { id: 301 + i, mods: mod_alt_shift, vk: top_vk });
        specs.push(HotkeySpec { id: 311 + i, mods: mod_alt_shift, vk: numpad_vk });
    }

    specs.push(HotkeySpec { id: 401, mods: mod_alt, vk: VK_BACK.0 as u32 });
    specs.push(HotkeySpec { id: 402, mods: mod_alt, vk: 0x39 }); // '9'
    specs.push(HotkeySpec { id: 403, mods: mod_alt, vk: 0x30 }); // '0'

    specs
}

pub fn map_hotkey_id(id: i32) -> Option<HotkeyEventPayload> {
    match id {
        101..=105 => Some(HotkeyEventPayload {
            action: "flash".to_string(),
            index: (id - 101) as usize,
        }),
        111..=115 => Some(HotkeyEventPayload {
            action: "flash".to_string(),
            index: (id - 111) as usize,
        }),
        201..=205 => Some(HotkeyEventPayload {
            action: "ult".to_string(),
            index: (id - 201) as usize,
        }),
        211..=215 => Some(HotkeyEventPayload {
            action: "ult".to_string(),
            index: (id - 211) as usize,
        }),
        301..=305 => Some(HotkeyEventPayload {
            action: "other_spell".to_string(),
            index: (id - 301) as usize,
        }),
        311..=315 => Some(HotkeyEventPayload {
            action: "other_spell".to_string(),
            index: (id - 311) as usize,
        }),
        401 => Some(HotkeyEventPayload {
            action: "undo".to_string(),
            index: 0,
        }),
        402 => Some(HotkeyEventPayload {
            action: "toggle_time_mode".to_string(),
            index: 0,
        }),
        403 => Some(HotkeyEventPayload {
            action: "toggle_collapse".to_string(),
            index: 0,
        }),
        _ => None,
    }
}

fn register_all(specs: &[HotkeySpec]) {
    let null_hwnd = HWND(std::ptr::null_mut());
    for spec in specs {
        unsafe {
            let _ = RegisterHotKey(null_hwnd, spec.id, spec.mods, spec.vk);
        }
    }
}

fn unregister_all(specs: &[HotkeySpec]) {
    let null_hwnd = HWND(std::ptr::null_mut());
    for spec in specs {
        unsafe {
            let _ = UnregisterHotKey(null_hwnd, spec.id);
        }
    }
}

pub fn spawn_hotkey_listener(app_handle: AppHandle, initial_enabled: bool) -> HotkeyController {
    let (tx, rx) = sync_channel::<u32>(1);

    std::thread::spawn(move || {
        let null_hwnd = HWND(std::ptr::null_mut());
        let mut msg = MSG::default();
        unsafe {
            let _ = PeekMessageW(&mut msg, null_hwnd, WM_USER, WM_USER, PM_NOREMOVE);
        }
        let tid = unsafe { GetCurrentThreadId() };
        let _ = tx.send(tid);

        let specs = build_hotkey_specs();
        let mut currently_enabled = initial_enabled;
        if currently_enabled {
            register_all(&specs);
        }

        while unsafe { GetMessageW(&mut msg, null_hwnd, 0, 0) }.0 > 0 {
            if msg.message == WM_APP_SET_ENABLED {
                let want = msg.wParam.0 != 0;
                if want && !currently_enabled {
                    register_all(&specs);
                } else if !want && currently_enabled {
                    unregister_all(&specs);
                }
                currently_enabled = want;
            } else if msg.message == WM_HOTKEY {
                let id = msg.wParam.0 as i32;
                if let Some(payload) = map_hotkey_id(id) {
                    let _ = app_handle.emit("global-hotkey", payload);
                }
            }
        }

        if currently_enabled {
            unregister_all(&specs);
        }
    });

    let thread_id = rx.recv().unwrap_or(0);
    HotkeyController { thread_id }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_map_hotkey_id_covers_all_bindings() {
        for i in 0..5 {
            assert_eq!(
                map_hotkey_id(101 + i as i32),
                Some(HotkeyEventPayload { action: "flash".to_string(), index: i })
            );
            assert_eq!(
                map_hotkey_id(111 + i as i32),
                Some(HotkeyEventPayload { action: "flash".to_string(), index: i })
            );
            assert_eq!(
                map_hotkey_id(201 + i as i32),
                Some(HotkeyEventPayload { action: "ult".to_string(), index: i })
            );
            assert_eq!(
                map_hotkey_id(211 + i as i32),
                Some(HotkeyEventPayload { action: "ult".to_string(), index: i })
            );
            assert_eq!(
                map_hotkey_id(301 + i as i32),
                Some(HotkeyEventPayload { action: "other_spell".to_string(), index: i })
            );
            assert_eq!(
                map_hotkey_id(311 + i as i32),
                Some(HotkeyEventPayload { action: "other_spell".to_string(), index: i })
            );
        }

        assert_eq!(
            map_hotkey_id(401),
            Some(HotkeyEventPayload { action: "undo".to_string(), index: 0 })
        );
        assert_eq!(
            map_hotkey_id(402),
            Some(HotkeyEventPayload { action: "toggle_time_mode".to_string(), index: 0 })
        );
        assert_eq!(
            map_hotkey_id(403),
            Some(HotkeyEventPayload { action: "toggle_collapse".to_string(), index: 0 })
        );

        assert_eq!(map_hotkey_id(999), None);
        assert_eq!(map_hotkey_id(0), None);
    }
}
