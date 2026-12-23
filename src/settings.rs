//! Fenêtre de paramètres, créée à l'ouverture et détruite à la fermeture.

use serde::{Deserialize, Serialize};
use tao::{
    dpi::LogicalSize,
    event_loop::{EventLoopProxy, EventLoopWindowTarget},
    platform::windows::IconExtWindows,
    window::{Icon, Window, WindowBuilder, WindowId},
};
use wry::{
    NewWindowResponse, WebView, WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows,
};

use crate::{
    config::{Action, Config},
    hotkeys::Hotkey,
    UserEvent,
};

const HTML: &str = include_str!("../ui/settings.html");

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Message {
    Ready,
    CaptureStart,
    CaptureEnd,
    Set { action: Action, hotkey: Hotkey },
    Clear { action: Action },
    Reset,
    LightStyle { value: bool },
    AdFilter { value: bool },
}

#[derive(Serialize)]
struct Row {
    action: Action,
    label: &'static str,
    keys: Option<String>,
    taken: bool,
}

#[derive(Serialize)]
struct View<'a> {
    rows: Vec<Row>,
    light_style: bool,
    ad_filter: bool,
    notice: Option<&'a str>,
}

pub struct SettingsWindow {
    // La page doit être détruite avant sa fenêtre : garder cet ordre.
    webview: WebView,
    window: Window,
}

impl SettingsWindow {
    pub fn open(
        target: &EventLoopWindowTarget<UserEvent>,
        player: &WebView,
        proxy: &EventLoopProxy<UserEvent>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let window = WindowBuilder::new()
            .with_title("Paramètres de Sillon")
            .with_inner_size(LogicalSize::new(560.0, 780.0))
            .with_min_inner_size(LogicalSize::new(420.0, 400.0))
            .with_window_icon(Icon::from_resource(1, None).ok())
            .build(target)?;

        let messages = proxy.clone();
        let webview = WebViewBuilder::new()
            .with_environment(player.environment())
            .with_html(HTML)
            .with_background_color((24, 23, 22, 255))
            .with_devtools(false)
            .with_browser_accelerator_keys(false)
            .with_default_context_menus(false)
            .with_navigation_handler(|url| {
                url == "about:blank" || url.starts_with("data:text/html")
            })
            .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
            .with_ipc_handler(move |request| {
                if let Ok(message) = serde_json::from_str(request.body()) {
                    let _ = messages.send_event(UserEvent::Settings(message));
                }
            })
            .build(&window)?;
        let _ = webview.focus();
        Ok(Self { webview, window })
    }

    pub fn id(&self) -> WindowId {
        self.window.id()
    }

    pub fn focus(&self) {
        self.window.set_minimized(false);
        self.window.set_focus();
    }

    pub fn render(&self, config: &Config, taken: &[Action], notice: Option<&str>) {
        let view = View {
            rows: Action::ALL
                .iter()
                .map(|action| Row {
                    action: *action,
                    label: action.label(),
                    keys: config.hotkeys.get(action).map(|h| h.label()),
                    taken: taken.contains(action),
                })
                .collect(),
            light_style: config.light_style,
            ad_filter: config.ad_filter,
            notice,
        };
        if let Ok(json) = serde_json::to_string(&view) {
            let _ = self.webview.evaluate_script(&format!("render({json})"));
        }
    }
}
