#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod adblock;
mod config;
mod hotkeys;
mod player;
mod settings;
mod system;
mod tray;

use std::path::PathBuf;

use tao::{
    dpi::{LogicalSize, PhysicalPosition, PhysicalSize},
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget},
    platform::windows::IconExtWindows,
    window::{Icon, Window, WindowBuilder},
};

use config::{Action, Config, Hotkeys, WindowState};
use hotkeys::HotkeyManager;
use player::{PauseCause, Player};
use settings::{Message, SettingsWindow};

/// Nom affiché : distinct en développement, pour ne pas confondre les essais
/// avec la vraie appli.
pub const APP_NAME: &str = if cfg!(debug_assertions) {
    "Sillon (essai)"
} else {
    "Sillon"
};

#[derive(Debug)]
pub enum UserEvent {
    Action(Action),
    Show,
    OpenSettings,
    Settings(Message),
    PageLoaded,
    OpenInside(String),
    OpenOutside(String),
    UnexpectedPause(PauseCause),
    Quit,
}

struct App {
    config: Config,
    dir: PathBuf,
    // Ordre important : les pages sont détruites avant leur fenêtre.
    settings: Option<SettingsWindow>,
    player: Player,
    window: Window,
    hotkeys: HotkeyManager,
    /// Raccourcis refusés par Windows car pris par une autre application.
    taken: Vec<Action>,
    proxy: EventLoopProxy<UserEvent>,
}

impl App {
    fn save(&self) {
        let _ = self.config.save(&self.dir.join("config.json"));
    }

    fn show(&self) {
        self.window.set_visible(true);
        self.window.set_minimized(false);
        self.player.set_background(false);
        self.window.set_focus();
        self.player.focus();
    }

    fn hide(&mut self) {
        self.remember_window();
        self.save();
        self.window.set_visible(false);
        self.player.set_background(true);
    }

    fn remember_window(&mut self) {
        if !self.window.is_visible() || self.window.is_minimized() {
            return;
        }
        if self.window.is_maximized() {
            // Garde la dernière taille normale pour le bouton « Restaurer ».
            if let Some(state) = &mut self.config.window {
                state.maximized = true;
                return;
            }
        }
        if let Ok(position) = self.window.outer_position() {
            let size = self.window.inner_size();
            self.config.window = Some(WindowState {
                x: position.x,
                y: position.y,
                width: size.width,
                height: size.height,
                maximized: self.window.is_maximized(),
            });
        }
    }

    fn act(&mut self, action: Action) {
        if action != Action::ToggleWindow {
            self.player.run(action);
        } else if self.window.is_visible() && self.window.is_focused() {
            self.hide();
        } else {
            self.show();
        }
    }

    fn open_settings(&mut self, target: &EventLoopWindowTarget<UserEvent>) {
        if let Some(settings) = &self.settings {
            settings.focus();
            return;
        }
        match SettingsWindow::open(target, self.player.webview(), &self.proxy) {
            Ok(settings) => self.settings = Some(settings),
            Err(e) => system::show_error(&format!("Impossible d'ouvrir les paramètres.\n\n{e}")),
        }
    }

    fn close_settings(&mut self) {
        self.settings = None;
        // La fenêtre a pu être fermée pendant la saisie d'un raccourci.
        self.taken = self.hotkeys.apply(&self.config.hotkeys);
    }

    fn on_settings(&mut self, message: Message) {
        // Un message peut arriver juste après la fermeture : ne rien suspendre alors.
        if self.settings.is_none() {
            return;
        }
        let mut notice = None;
        match message {
            Message::Ready => {}
            Message::CaptureStart => {
                // Sinon une combinaison déjà utilisée n'arriverait pas à la fenêtre.
                self.hotkeys.apply(&Hotkeys::new());
                return;
            }
            Message::CaptureEnd => self.taken = self.hotkeys.apply(&self.config.hotkeys),
            Message::Set { action, hotkey } => notice = self.set_hotkey(action, hotkey).err(),
            Message::Clear { action } => {
                self.config.hotkeys.remove(&action);
                self.taken = self.hotkeys.apply(&self.config.hotkeys);
                self.save();
            }
            Message::Reset => {
                self.config.hotkeys = config::default_hotkeys();
                self.taken = self.hotkeys.apply(&self.config.hotkeys);
                self.save();
            }
            Message::AdFilter { value } => {
                self.config.ad_filter = value;
                self.player.set_ad_filter(value);
                self.save();
            }
            Message::LightStyle { value } => {
                self.config.light_style = value;
                self.player.set_light_style(value);
                self.save();
            }
        }
        if let Some(settings) = &self.settings {
            settings.render(&self.config, &self.taken, notice.as_deref());
        }
    }

    fn set_hotkey(&mut self, action: Action, hotkey: hotkeys::Hotkey) -> Result<(), String> {
        let result = self.try_hotkey(action, hotkey);
        if result.is_err() {
            self.taken = self.hotkeys.apply(&self.config.hotkeys);
        }
        result
    }

    fn try_hotkey(&mut self, action: Action, hotkey: hotkeys::Hotkey) -> Result<(), String> {
        hotkey.check()?;
        let same = |(a, h): (&Action, &hotkeys::Hotkey)| *a != action && *h == hotkey;
        if let Some((other, _)) = self.config.hotkeys.iter().find(|(a, h)| same((a, h))) {
            return Err(format!(
                "{} sert déjà pour « {} ».",
                hotkey.label(),
                other.label()
            ));
        }
        let mut candidate = self.config.hotkeys.clone();
        candidate.insert(action, hotkey);
        let taken = self.hotkeys.apply(&candidate);
        if taken.contains(&action) {
            return Err(format!(
                "{} est déjà pris par Windows ou une autre application.",
                hotkey.label()
            ));
        }
        self.config.hotkeys = candidate;
        self.taken = taken;
        self.save();
        Ok(())
    }
}

/// Reprend la dernière position, sauf si l'écran concerné n'est plus branché.
fn restore_window(window: &Window, state: WindowState) {
    let visible = window.available_monitors().any(|m| {
        let (p, s) = (m.position(), m.size());
        // La barre de titre doit rester attrapable.
        let (x, y) = (state.x + state.width as i32 / 2, state.y + 10);
        x >= p.x && x < p.x + s.width as i32 && y >= p.y && y < p.y + s.height as i32
    });
    if visible {
        window.set_outer_position(PhysicalPosition::new(state.x, state.y));
        window.set_inner_size(PhysicalSize::new(state.width, state.height));
    }
    if state.maximized {
        window.set_maximized(true);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let dir = config::data_dir();
    let profile = dir.join("webview");
    std::fs::create_dir_all(&profile)?;

    let Some(instance) = system::first_instance(&dir)? else {
        return Ok(());
    };

    let config = Config::load(&dir.join("config.json"));
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let events = proxy.clone();
    instance.listen(move || {
        let _ = events.send_event(UserEvent::Show);
    });

    let window = WindowBuilder::new()
        .with_title(APP_NAME)
        .with_inner_size(LogicalSize::new(1200.0, 780.0))
        .with_min_inner_size(LogicalSize::new(480.0, 360.0))
        .with_window_icon(Icon::from_resource(1, None).ok())
        .with_visible(false)
        .build(&event_loop)?;
    if let Some(state) = config.window {
        restore_window(&window, state);
    }
    window.set_visible(true);

    let player = Player::new(&window, profile, &config, &proxy)?;
    let tray = tray::create(&proxy)?;

    let events = proxy.clone();
    let hotkeys = HotkeyManager::new(move |action| {
        let _ = events.send_event(UserEvent::Action(action));
    });
    let taken = hotkeys.apply(&config.hotkeys);

    #[cfg(debug_assertions)]
    if std::env::var_os("SILLON_DEBUG_SETTINGS").is_some() {
        let _ = proxy.send_event(UserEvent::OpenSettings);
    }

    let mut app = App {
        config,
        dir,
        settings: None,
        player,
        window,
        hotkeys,
        taken,
        proxy,
    };
    let mut tray = Some(tray);
    let mut minimized = false;

    event_loop.run(move |event, target, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent {
                window_id, event, ..
            } => {
                let is_main = window_id == app.window.id();
                match event {
                    WindowEvent::CloseRequested if is_main => app.hide(),
                    WindowEvent::CloseRequested
                        if app.settings.as_ref().is_some_and(|s| s.id() == window_id) =>
                    {
                        app.close_settings()
                    }
                    WindowEvent::Resized(_)
                        if is_main && app.window.is_minimized() != minimized =>
                    {
                        minimized = !minimized;
                        app.player.set_background(minimized);
                    }
                    _ => {}
                }
            }
            Event::UserEvent(event) => match event {
                UserEvent::Action(action) => app.act(action),
                UserEvent::Show => app.show(),
                UserEvent::OpenSettings => app.open_settings(target),
                UserEvent::Settings(message) => app.on_settings(message),
                UserEvent::PageLoaded => {
                    app.player.set_light_style(app.config.light_style);
                    app.player.set_ad_filter(app.config.ad_filter);
                }
                UserEvent::OpenInside(address) => app.player.load(&address),
                UserEvent::OpenOutside(address) => system::open_in_browser(&address),
                UserEvent::UnexpectedPause(cause) => {
                    system::log(&app.dir.join("pauses.log"), cause.label())
                }
                UserEvent::Quit => {
                    app.remember_window();
                    app.save();
                    // Retire l'icône tout de suite, sinon elle reste affichée.
                    tray = None;
                    *control_flow = ControlFlow::Exit;
                }
            },
            _ => {}
        }
        let _ = &tray;
    })
}

fn main() {
    if let Err(e) = run() {
        system::show_error(&format!(
            "Sillon n'a pas pu démarrer.\n\n{e}\n\n\
             Vérifie qu'aucune ancienne version de Sillon n'est ouverte et que \
             Microsoft Edge WebView2 est installé."
        ));
        std::process::exit(1);
    }
}
