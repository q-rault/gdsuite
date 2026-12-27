//! The accent keys. Windows keeps an accent until the next key, and combines them.
//! It does so in `TranslateMessage`, which GPUI only calls for a key that the editor
//! leaves: a key that the editor takes is given to Windows here.

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardState, MAPVK_VK_TO_VSC, MapVirtualKeyW, ToUnicode, VK_BACK, VK_LSHIFT, VK_LWIN, VK_MENU, VK_RMENU, VK_RWIN, VK_SHIFT};

/// For `ToUnicode`: only look, and leave the accent that waits as it is.
const LOOK: u32 = 4;

/// A key that is down.
pub(crate) struct Pressed {
    key: u16,
    held: [u8; 256],
    accent: bool,
}

impl Pressed {
    /// The key that types this text now. None when the text comes from no key, as in most tests.
    pub(crate) fn typing(text: &str) -> Option<Self> {
        let held = held()?;
        // The first ones are the buttons of the mouse.
        (VK_BACK..=0xFE).filter(|key| held[usize::from(*key)] & 0x80 != 0 && !modifier(*key)).find_map(|key| {
            let (typed, accent) = read(key, &held, LOOK);
            (typed == text).then_some(Self { key, held, accent })
        })
    }

    /// Whether it is an accent that waits for the next key.
    pub(crate) fn is_accent(&self) -> bool {
        self.accent
    }

    /// Windows keeps the accent of this key, or forgets the one that this key used.
    pub(crate) fn take(self) {
        read(self.key, &self.held, 0);
    }
}

/// The keys that are down, by their number: the high bit says so.
fn held() -> Option<[u8; 256]> {
    #[cfg(feature = "testing")]
    if let Some(held) = french::HELD.get() {
        return Some(held);
    }
    let mut held = [0; 256];
    // SAFETY: the 256 bytes that Windows fills.
    (unsafe { GetKeyboardState(held.as_mut_ptr()) } != 0).then_some(held)
}

fn modifier(key: u16) -> bool {
    matches!(key, VK_SHIFT..=VK_MENU | VK_LWIN..=VK_RWIN | VK_LSHIFT..=VK_RMENU)
}

/// What a key types, and whether it is an accent that waits.
fn read(key: u16, held: &[u8; 256], flags: u32) -> (String, bool) {
    let mut text = [0; 8];
    // SAFETY: the state of the 256 keys, and a buffer given with its length.
    let count = unsafe { ToUnicode(key.into(), MapVirtualKeyW(key.into(), MAPVK_VK_TO_VSC), held.as_ptr(), text.as_mut_ptr(), text.len() as i32, flags) };
    let length = (count.unsigned_abs() as usize).min(text.len());
    (String::from_utf16_lossy(&text[..length]), count < 0)
}

/// A French keyboard for the tests, in their thread only: nothing is sent to other programs.
pub(crate) mod french {
    use super::{LOOK, read};
    use gpui::{Keystroke, Modifiers};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        ActivateKeyboardLayout, GetKeyboardLayout, GetKeyboardLayoutList, HKL, KLF_NOTELLSHELL, LoadKeyboardLayoutW, SetKeyboardState, UnloadKeyboardLayout, VK_CONTROL, VK_LCONTROL, VK_MENU, VK_RMENU,
    };

    const SPACE: u16 = 0x20;

    // On the desktop apart of the tests, Windows only keeps the modifiers it is told of.
    #[cfg(feature = "testing")]
    thread_local!(pub(super) static HELD: std::cell::Cell<Option<[u8; 256]>> = const { std::cell::Cell::new(None) });

    pub(crate) struct French {
        before: HKL,
        layout: HKL,
        loaded: bool,
    }

    impl French {
        pub(crate) fn plug() -> Self {
            let name: Vec<u16> = "0000040C\0".encode_utf16().collect();
            let mut known = [std::ptr::null_mut(); 32];
            // SAFETY: a buffer given with its length, and a text that ends with a zero.
            unsafe {
                let count = GetKeyboardLayoutList(known.len() as i32, known.as_mut_ptr());
                let layout = LoadKeyboardLayoutW(name.as_ptr(), KLF_NOTELLSHELL);
                assert!(!layout.is_null(), "Windows has its French layout");
                let before = GetKeyboardLayout(0);
                ActivateKeyboardLayout(layout, 0);
                // An accent may wait since the last test.
                read(SPACE, &[0; 256], 0);
                Self { before, layout, loaded: !known[..count as usize].contains(&layout) }
            }
        }

        /// Presses a key as GPUI does: the editor sees it first, then Windows if the
        /// editor leaves it. `name` is the key as GPUI calls it.
        pub(crate) fn press(&self, name: &str, alt_gr: bool, editor: impl FnOnce(Keystroke) -> bool) {
            let key = match name {
                "space" => SPACE,
                // The accent of ê, right of P.
                "^" => 0xDD,
                _ => u16::from(name.to_ascii_uppercase().as_bytes()[0]),
            };
            let mut held = [0; 256];
            held[usize::from(key)] = 0x80;
            if alt_gr {
                for key in [VK_CONTROL, VK_LCONTROL, VK_MENU, VK_RMENU] {
                    held[usize::from(key)] = 0x80;
                }
            }
            let (text, _) = read(key, &held, LOOK);
            let modifiers = Modifiers { control: alt_gr, alt: alt_gr, ..Default::default() };
            let key_char = Some(text).filter(|text| text.chars().next().is_some_and(|first| !first.is_control()));
            // SAFETY: the state of the 256 keys, for this thread only.
            unsafe { SetKeyboardState(held.as_ptr()) };
            #[cfg(feature = "testing")]
            HELD.set(Some(held));
            if editor(Keystroke { modifiers, key: name.into(), key_char }) {
                read(key, &held, 0);
            }
            #[cfg(feature = "testing")]
            HELD.set(None);
            // SAFETY: the same.
            unsafe { SetKeyboardState([0; 256].as_ptr()) };
        }
    }

    impl Drop for French {
        fn drop(&mut self) {
            // SAFETY: layouts that Windows gave.
            unsafe {
                ActivateKeyboardLayout(self.before, 0);
                if self.loaded {
                    UnloadKeyboardLayout(self.layout);
                }
            }
        }
    }
}
