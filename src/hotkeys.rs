//! Raccourcis globaux, avec `RegisterHotKey` : Windows prévient l'appli quand
//! la combinaison est pressée. Aucun crochet clavier, aucune injection.

use std::{sync::mpsc, thread};

use serde::{Deserialize, Serialize};
use windows::Win32::{
    Foundation::{LPARAM, WPARAM},
    System::Threading::GetCurrentThreadId,
    UI::{
        Input::KeyboardAndMouse::{
            MapVirtualKeyW, RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MAPVK_VK_TO_CHAR,
            MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT,
        },
        WindowsAndMessaging::{
            GetMessageW, PeekMessageW, PostThreadMessageW, MSG, PM_NOREMOVE, WM_APP, WM_HOTKEY,
        },
    },
};

use crate::config::{Action, Hotkeys};

/// `vk` est le code de touche Windows : il suit la disposition du clavier,
/// donc « A » reste « A » en AZERTY.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hotkey {
    #[serde(default)]
    pub ctrl: bool,
    #[serde(default)]
    pub alt: bool,
    #[serde(default)]
    pub shift: bool,
    pub vk: u16,
}

impl Hotkey {
    /// Refuse ce qui priverait le clavier d'une touche normale partout dans
    /// Windows, par exemple « E » seul.
    pub fn check(self) -> Result<(), &'static str> {
        match self.vk {
            0 | 0x07..=0x07 | 0x0A..=0x0B | 0xE5 | 0xFF.. => {
                return Err("Cette touche n'est pas reconnue.")
            }
            0x10..=0x12 | 0x14 | 0x5B..=0x5D | 0xA0..=0xA5 => {
                return Err("Ajoute une touche en plus de Ctrl, Alt ou Maj.")
            }
            0x73 if self.alt => return Err("Alt+F4 sert déjà à fermer les fenêtres."),
            _ => {}
        }
        let usable_alone = matches!(self.vk,
            0x13 | 0x21..=0x24 | 0x2D | 0x60..=0x6F | 0x70..=0x87 | 0x91 | 0xB0..=0xB3);
        if self.ctrl || self.alt || usable_alone {
            Ok(())
        } else {
            Err("Ajoute Ctrl ou Alt : seule, cette touche ne marcherait plus ailleurs.")
        }
    }

    pub fn label(self) -> String {
        let mut parts = Vec::new();
        if self.ctrl {
            parts.push("Ctrl".to_owned());
        }
        if self.alt {
            parts.push("Alt".to_owned());
        }
        if self.shift {
            parts.push("Maj".to_owned());
        }
        parts.push(key_name(self.vk));
        parts.join(" + ")
    }

    fn modifiers(self) -> HOT_KEY_MODIFIERS {
        let mut m = HOT_KEY_MODIFIERS(0);
        if self.ctrl {
            m |= MOD_CONTROL;
        }
        if self.alt {
            m |= MOD_ALT;
        }
        if self.shift {
            m |= MOD_SHIFT;
        }
        m
    }
}

fn key_name(vk: u16) -> String {
    let fixed = match vk {
        0x08 => "Retour arrière",
        0x09 => "Tab",
        0x0D => "Entrée",
        0x13 => "Pause",
        0x1B => "Échap",
        0x20 => "Espace",
        0x21 => "Page haut",
        0x22 => "Page bas",
        0x23 => "Fin",
        0x24 => "Début",
        0x25 => "←",
        0x26 => "↑",
        0x27 => "→",
        0x28 => "↓",
        0x2C => "Impr. écran",
        0x2D => "Inser",
        0x2E => "Suppr",
        0x6A => "Pavé *",
        0x6B => "Pavé +",
        0x6D => "Pavé -",
        0x6E => "Pavé .",
        0x6F => "Pavé /",
        0x91 => "Arrêt défil",
        0xB0 => "Média suivant",
        0xB1 => "Média précédent",
        0xB2 => "Média stop",
        0xB3 => "Média lecture/pause",
        _ => "",
    };
    if !fixed.is_empty() {
        return fixed.to_owned();
    }
    match vk {
        0x30..=0x39 | 0x41..=0x5A => char::from(vk as u8).to_string(),
        0x60..=0x69 => format!("Pavé {}", vk - 0x60),
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        _ => {
            // Le bit haut signale une touche morte (^ ou ¨) : on ne garde que le caractère.
            let code = unsafe { MapVirtualKeyW(u32::from(vk), MAPVK_VK_TO_CHAR) } & 0x7FFF_FFFF;
            char::from_u32(code)
                .filter(|c| !c.is_control())
                .map(|c| c.to_uppercase().collect())
                .unwrap_or_else(|| format!("Touche {vk}"))
        }
    }
}

type Request = (Hotkeys, mpsc::Sender<Vec<Action>>);

const WM_APPLY: u32 = WM_APP + 1;

/// Les raccourcis vivent dans leur propre fil : ils répondent même quand la
/// fenêtre principale est occupée par un menu ou un déplacement.
pub struct HotkeyManager {
    thread_id: u32,
    requests: mpsc::Sender<Request>,
}

impl HotkeyManager {
    pub fn new(on_action: impl Fn(Action) + Send + 'static) -> Self {
        let (requests, inbox) = mpsc::channel::<Request>();
        let (ready, started) = mpsc::channel();
        thread::spawn(move || unsafe {
            let mut msg = MSG::default();
            // Crée la file de messages avant d'annoncer que le fil est prêt.
            let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
            let _ = ready.send(GetCurrentThreadId());
            let mut registered: Vec<i32> = Vec::new();
            while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                match msg.message {
                    WM_HOTKEY => {
                        if let Some(action) = Action::ALL.get(msg.wParam.0) {
                            on_action(*action);
                        }
                    }
                    WM_APPLY => {
                        while let Ok((hotkeys, reply)) = inbox.try_recv() {
                            for id in registered.drain(..) {
                                let _ = UnregisterHotKey(None, id);
                            }
                            let _ = reply.send(register(&hotkeys, &mut registered));
                        }
                    }
                    _ => {}
                }
            }
        });
        let thread_id = started.recv().expect("fil des raccourcis");
        Self {
            thread_id,
            requests,
        }
    }

    /// Remplace tous les raccourcis et renvoie les actions dont la combinaison
    /// est déjà prise par une autre application.
    pub fn apply(&self, hotkeys: &Hotkeys) -> Vec<Action> {
        let (reply, answer) = mpsc::channel();
        let all = || hotkeys.keys().copied().collect();
        if self.requests.send((hotkeys.clone(), reply)).is_err() {
            return all();
        }
        let posted = unsafe { PostThreadMessageW(self.thread_id, WM_APPLY, WPARAM(0), LPARAM(0)) };
        if posted.is_err() {
            return all();
        }
        answer.recv().unwrap_or_else(|_| all())
    }
}

unsafe fn register(hotkeys: &Hotkeys, registered: &mut Vec<i32>) -> Vec<Action> {
    let mut failed = Vec::new();
    for (id, action) in Action::ALL.iter().enumerate() {
        let Some(hotkey) = hotkeys.get(action) else {
            continue;
        };
        let mut modifiers = hotkey.modifiers();
        // Garder la touche enfoncée ne doit répéter que le volume.
        if !matches!(action, Action::VolumeUp | Action::VolumeDown) {
            modifiers |= MOD_NOREPEAT;
        }
        let id = id as i32;
        let ok = hotkey.check().is_ok()
            && unsafe { RegisterHotKey(None, id, modifiers, u32::from(hotkey.vk)) }.is_ok();
        if ok {
            registered.push(id);
        } else {
            failed.push(*action);
        }
    }
    failed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(ctrl: bool, alt: bool, shift: bool, vk: u16) -> Hotkey {
        Hotkey {
            ctrl,
            alt,
            shift,
            vk,
        }
    }

    #[test]
    fn labels_are_readable() {
        assert_eq!(key(true, false, false, 0x7A).label(), "Ctrl + F11");
        assert_eq!(key(true, true, true, 0x41).label(), "Ctrl + Alt + Maj + A");
        assert_eq!(key(false, false, false, 0x65).label(), "Pavé 5");
        assert_eq!(key(false, true, false, 0x27).label(), "Alt + →");
    }

    #[test]
    fn plain_typing_keys_are_refused() {
        assert!(key(false, false, false, 0x45).check().is_err());
        assert!(key(false, false, true, 0x45).check().is_err());
        assert!(key(false, false, false, 0x20).check().is_err());
        assert!(key(true, false, false, 0x45).check().is_ok());
    }

    #[test]
    fn function_numpad_and_media_keys_work_alone() {
        for vk in [0x70, 0x7B, 0x60, 0x6B, 0xB0, 0xB3, 0x2D] {
            assert!(key(false, false, false, vk).check().is_ok(), "{vk:#x}");
        }
    }

    #[test]
    fn modifiers_alone_and_alt_f4_are_refused() {
        assert!(key(true, false, false, 0x11).check().is_err());
        assert!(key(false, true, false, 0x12).check().is_err());
        assert!(key(false, true, false, 0x73).check().is_err());
        assert!(key(true, false, false, 0).check().is_err());
    }

    #[test]
    fn conflicts_are_reported_then_released() {
        // Combinaison peu probable ailleurs : Ctrl+Alt+Maj+F23.
        let hotkeys = Hotkeys::from([(Action::Next, key(true, true, true, 0x86))]);
        let first = HotkeyManager::new(|_| {});
        let second = HotkeyManager::new(|_| {});
        assert!(first.apply(&hotkeys).is_empty());
        assert_eq!(second.apply(&hotkeys), vec![Action::Next]);
        assert!(first.apply(&Hotkeys::new()).is_empty());
        assert!(second.apply(&hotkeys).is_empty());
    }
}
