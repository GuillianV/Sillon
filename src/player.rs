//! La page YouTube Music : navigation autorisée, commandes, mode discret.

use std::{cell::Cell, path::PathBuf, rc::Rc};

use tao::{event_loop::EventLoopProxy, window::Window};
use url::Url;
use wry::{
    MemoryUsageLevel, NewWindowResponse, PageLoadEvent, WebContext, WebView, WebViewBuilder,
    WebViewBuilderExtWindows, WebViewExtWindows,
};

use crate::{
    adblock,
    config::{Action, Config},
    UserEvent,
};

const HOME_URL: &str = "https://music.youtube.com/";
const INJECT_JS: &str = include_str!("../ui/inject.js");
const THEME_CSS: &str = include_str!("../ui/theme.css");

/// Les trois derniers réglages évitent que la page soit ralentie, et la
/// musique coupée, quand la fenêtre est cachée ou recouverte par un jeu.
const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI \
    --autoplay-policy=no-user-gesture-required \
    --disable-background-timer-throttling \
    --disable-renderer-backgrounding \
    --disable-backgrounding-occluded-windows";

#[derive(Debug, PartialEq, Eq)]
pub enum Destination {
    /// Reste dans Sillon.
    Inside,
    /// S'ouvre dans le navigateur habituel.
    Outside,
    /// Ni l'un ni l'autre : `file:`, `javascript:`, etc.
    Refused,
}

pub fn destination(address: &str) -> Destination {
    if address == "about:blank" {
        return Destination::Inside;
    }
    let Ok(url) = Url::parse(address) else {
        return Destination::Refused;
    };
    match (url.scheme(), url.host_str()) {
        ("https", Some(host)) if is_google_host(host) => Destination::Inside,
        ("https" | "http", Some(_)) => Destination::Outside,
        _ => Destination::Refused,
    }
}

/// Domaines nécessaires au site et à la connexion, variantes nationales de
/// Google comprises (accounts.google.fr, google.co.uk…).
fn is_google_host(host: &str) -> bool {
    if host == "youtube.com" || host.ends_with(".youtube.com") {
        return true;
    }
    let labels: Vec<&str> = host.split('.').collect();
    let Some(i) = labels.iter().rposition(|l| *l == "google") else {
        return false;
    };
    match &labels[i + 1..] {
        ["com"] => true,
        [cc] | ["co" | "com", cc] => cc.len() == 2,
        _ => false,
    }
}

/// Un lien « nouvelle fenêtre » ne reste ici que pour écouter ou se connecter.
fn popup_stays_inside(address: &str) -> bool {
    destination(address) == Destination::Inside
        && Url::parse(address).is_ok_and(|url| {
            url.host_str()
                .is_some_and(|h| h == "music.youtube.com" || h.starts_with("accounts."))
        })
}

pub struct Player {
    webview: WebView,
    ad_filter: Rc<Cell<bool>>,
    // Doit vivre aussi longtemps que la page.
    _context: WebContext,
}

impl Player {
    pub fn new(
        window: &Window,
        profile: PathBuf,
        config: &Config,
        proxy: &EventLoopProxy<UserEvent>,
    ) -> wry::Result<Self> {
        let mut context = WebContext::new(Some(profile));
        let script = INJECT_JS
            .replace("__THEME_CSS__", &serde_json::json!(THEME_CSS).to_string())
            .replace("__LIGHT_STYLE__", &config.light_style.to_string())
            .replace("__AD_FILTER__", &config.ad_filter.to_string());

        #[allow(unused_mut)]
        let mut args = BROWSER_ARGS.to_owned();
        #[cfg(debug_assertions)]
        if let Ok(port) = std::env::var("SILLON_DEBUG_PORT") {
            args.push_str(&format!(" --remote-debugging-port={port} --mute-audio"));
        }

        let (nav, popup, ipc, load) = (proxy.clone(), proxy.clone(), proxy.clone(), proxy.clone());
        let webview = WebViewBuilder::new_with_web_context(&mut context)
            .with_url(HOME_URL)
            .with_additional_browser_args(args)
            .with_devtools(cfg!(debug_assertions))
            .with_initialization_script_for_main_only(script, true)
            .with_navigation_handler(move |address| match destination(&address) {
                Destination::Inside => true,
                Destination::Outside => {
                    let _ = nav.send_event(UserEvent::OpenOutside(address));
                    false
                }
                Destination::Refused => false,
            })
            .with_new_window_req_handler(move |address, _| {
                if popup_stays_inside(&address) {
                    let _ = popup.send_event(UserEvent::OpenInside(address));
                } else if destination(&address) != Destination::Refused {
                    let _ = popup.send_event(UserEvent::OpenOutside(address));
                }
                NewWindowResponse::Deny
            })
            .with_on_page_load_handler(move |event, _| {
                if matches!(event, PageLoadEvent::Finished) {
                    let _ = load.send_event(UserEvent::PageLoaded);
                }
            })
            .with_ipc_handler(move |request| {
                let trusted = request.uri().host() == Some("music.youtube.com");
                if let (true, Some(cause)) = (trusted, PauseCause::parse(request.body())) {
                    let _ = ipc.send_event(UserEvent::UnexpectedPause(cause));
                }
            })
            .build(window)?;

        let ad_filter = Rc::new(Cell::new(config.ad_filter));
        // Sans ce niveau, l'appli marche : inutile d'empêcher le démarrage.
        let _ = adblock::install(&webview, ad_filter.clone());

        Ok(Self {
            webview,
            ad_filter,
            _context: context,
        })
    }

    pub fn webview(&self) -> &WebView {
        &self.webview
    }

    pub fn run(&self, action: Action) {
        let command = match action {
            Action::Next => "next",
            Action::Previous => "previous",
            Action::PlayPause => "playPause",
            Action::VolumeUp => "volumeUp",
            Action::VolumeDown => "volumeDown",
            Action::Like => "like",
            Action::ToggleWindow => return,
        };
        let _ = self
            .webview
            .evaluate_script(&format!("window.__sillon?.run('{command}')"));
    }

    pub fn set_light_style(&self, on: bool) {
        let _ = self
            .webview
            .evaluate_script(&format!("window.__sillon?.setLightStyle({on})"));
    }

    pub fn set_ad_filter(&self, on: bool) {
        self.ad_filter.set(on);
        let _ = self
            .webview
            .evaluate_script(&format!("window.__sillon?.setAdFilter({on})"));
    }

    pub fn load(&self, address: &str) {
        let _ = self.webview.load_url(address);
    }

    /// Fenêtre cachée ou réduite : plus d'affichage et mémoire réduite, mais
    /// la page n'est jamais suspendue, sinon le son s'arrêterait.
    pub fn set_background(&self, background: bool) {
        let _ = self.webview.set_visible(!background);
        let _ = self.webview.set_memory_usage_level(if background {
            MemoryUsageLevel::Low
        } else {
            MemoryUsageLevel::Normal
        });
    }

    pub fn focus(&self) {
        let _ = self.webview.focus();
    }
}

/// Liste fermée : la page ne peut rien écrire d'autre dans le journal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PauseCause {
    StillThere,
    Offline,
    MediaError,
    Buffering,
    Unknown,
}

impl PauseCause {
    fn parse(message: &str) -> Option<Self> {
        Some(match message {
            "pause:still-there" => Self::StillThere,
            "pause:offline" => Self::Offline,
            "pause:media-error" => Self::MediaError,
            "pause:buffering" => Self::Buffering,
            "pause:unknown" => Self::Unknown,
            _ => return None,
        })
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::StillThere => "message « Toujours là ? » de YouTube",
            Self::Offline => "connexion internet coupée",
            Self::MediaError => "erreur du lecteur",
            Self::Buffering => "chargement trop lent",
            Self::Unknown => "cause inconnue",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn google_and_youtube_stay_inside() {
        for address in [
            "https://music.youtube.com/watch?v=x",
            "https://accounts.google.com/signin",
            "https://accounts.google.fr/accounts/SetSID",
            "https://consent.youtube.com/m",
            "https://www.google.co.uk/",
            "about:blank",
        ] {
            assert_eq!(destination(address), Destination::Inside, "{address}");
        }
    }

    #[test]
    fn lookalikes_go_outside() {
        for address in [
            "https://google.com.evil.net/",
            "https://notyoutube.com/",
            "https://youtube.com.evil.net/",
            "https://google.evil/",
            "https://music.youtube.com@evil.net/",
            "http://music.youtube.com/",
        ] {
            assert_eq!(destination(address), Destination::Outside, "{address}");
        }
    }

    #[test]
    fn dangerous_schemes_are_refused() {
        for address in [
            "file:///C:/Windows/System32/calc.exe",
            "javascript:alert(1)",
            "ms-settings:",
            "pas une adresse",
        ] {
            assert_eq!(destination(address), Destination::Refused, "{address}");
        }
    }

    #[test]
    fn popups_inside_only_for_music_and_sign_in() {
        assert!(popup_stays_inside("https://accounts.google.com/x"));
        assert!(popup_stays_inside("https://music.youtube.com/x"));
        assert!(!popup_stays_inside("https://support.google.com/x"));
        assert!(!popup_stays_inside("https://accounts.evil.net/x"));
    }

    #[test]
    fn only_known_pause_messages_pass() {
        assert_eq!(
            PauseCause::parse("pause:offline"),
            Some(PauseCause::Offline)
        );
        assert_eq!(PauseCause::parse("pause:<script>"), None);
    }
}
