//! Icône près de l'horloge.

use tao::event_loop::EventLoopProxy;
use tray_icon::{
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
    Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
};

use crate::{config::Action, UserEvent, APP_NAME};

pub fn create(proxy: &EventLoopProxy<UserEvent>) -> Result<TrayIcon, Box<dyn std::error::Error>> {
    let item = |id: &str, text: &str| MenuItem::with_id(id, text, true, None);
    let menu = Menu::with_items(&[
        &item("open", "Ouvrir"),
        &PredefinedMenuItem::separator(),
        &item("play", "Lecture / pause"),
        &item("next", "Suivant"),
        &item("previous", "Précédent"),
        &PredefinedMenuItem::separator(),
        &item("settings", "Paramètres"),
        &item("quit", "Quitter"),
    ])?;

    let events = proxy.clone();
    MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
        let event = match event.id.0.as_str() {
            "open" => UserEvent::Show,
            "play" => UserEvent::Action(Action::PlayPause),
            "next" => UserEvent::Action(Action::Next),
            "previous" => UserEvent::Action(Action::Previous),
            "settings" => UserEvent::OpenSettings,
            "quit" => UserEvent::Quit,
            _ => return,
        };
        let _ = events.send_event(event);
    }));

    let events = proxy.clone();
    TrayIconEvent::set_event_handler(Some(move |event| {
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = event
        {
            let _ = events.send_event(UserEvent::Show);
        }
    }));

    Ok(TrayIconBuilder::new()
        .with_tooltip(APP_NAME)
        .with_icon(Icon::from_resource(1, None)?)
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .build()?)
}
