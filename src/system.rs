//! Petits services Windows : instance unique, liens, messages, journal.

use std::{fs, io::Write, path::Path, thread};

use windows::{
    core::{w, HSTRING},
    Win32::{
        Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HANDLE, WAIT_OBJECT_0},
        System::{
            SystemInformation::GetLocalTime,
            Threading::{CreateEventW, CreateMutexW, SetEvent, WaitForSingleObject, INFINITE},
        },
        UI::{
            Shell::ShellExecuteW,
            WindowsAndMessaging::{
                AllowSetForegroundWindow, MessageBoxW, ASFW_ANY, MB_ICONERROR, SW_SHOWNORMAL,
            },
        },
    },
};

const LOG_LIMIT: u64 = 256 * 1024;

/// Signal nommé partagé entre les lancements. Le premier le crée et l'écoute,
/// les suivants le déclenchent puis s'arrêtent.
pub struct FirstInstance(HANDLE);

/// Renvoie `None` si Sillon tourne déjà : sa fenêtre est alors réaffichée.
pub fn first_instance(data_dir: &Path) -> windows::core::Result<Option<FirstInstance>> {
    // Un nom par dossier de données, pour que les essais ne gênent pas l'appli.
    let key: String = data_dir
        .to_string_lossy()
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect();
    let tail: String = key.chars().rev().take(200).collect();
    let name = HSTRING::from(format!("Local\\Sillon-{tail}"));
    unsafe {
        let event = CreateEventW(None, false, false, &name)?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            SetEvent(event)?;
            return Ok(None);
        }
        // Lu par l'installateur (AppMutex) ; Windows le libère à la fin du programme.
        // Une version d'essai ne doit pas bloquer l'installation.
        if !cfg!(debug_assertions) {
            CreateMutexW(None, false, w!("Local\\SillonRunning"))?;
        }
        Ok(Some(FirstInstance(event)))
    }
}

impl FirstInstance {
    /// Appelle `on_launch` chaque fois que l'utilisateur relance Sillon.
    pub fn listen(self, on_launch: impl Fn() + Send + 'static) {
        let handle = self.0 .0 as isize;
        thread::spawn(move || {
            let event = HANDLE(handle as *mut _);
            while unsafe { WaitForSingleObject(event, INFINITE) } == WAIT_OBJECT_0 {
                on_launch();
            }
        });
    }
}

/// À n'appeler qu'avec une adresse http(s) déjà vérifiée.
pub fn open_in_browser(address: &str) {
    let address = HSTRING::from(address);
    unsafe {
        ShellExecuteW(None, w!("open"), &address, None, None, SW_SHOWNORMAL);
    }
}

pub fn show_error(text: &str) {
    unsafe {
        MessageBoxW(None, &HSTRING::from(text), w!("Sillon"), MB_ICONERROR);
    }
}

/// Ajoute une ligne datée au journal, limité à deux fichiers de 256 Ko.
pub fn log(path: &Path, text: &str) {
    if fs::metadata(path).is_ok_and(|m| m.len() > LOG_LIMIT) {
        let _ = fs::rename(path, path.with_extension("old.log"));
    }
    let t = unsafe { GetLocalTime() };
    if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(
            file,
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}  {text}",
            t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
        );
    }
}
