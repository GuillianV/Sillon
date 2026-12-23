//! Répond « vide » aux adresses purement publicitaires. Les pubs jouées dans
//! le lecteur sont retirées ailleurs, dans `ui/inject.js`.

use std::{cell::Cell, rc::Rc};

use url::Url;
use webview2_com::{
    take_pwstr, Microsoft::Web::WebView2::Win32::COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
    WebResourceRequestedEventHandler,
};
use windows::core::{w, HSTRING, PWSTR};
use wry::{WebView, WebViewExtWindows};

const AD_DOMAINS: [&str; 3] = [
    "doubleclick.net",
    "googlesyndication.com",
    "googleadservices.com",
];

pub fn is_ad_url(address: &str) -> bool {
    let Ok(url) = Url::parse(address) else {
        return false;
    };
    let Some(host) = url.host_str() else {
        return false;
    };
    let belongs_to = |domain: &str| {
        host.strip_suffix(domain)
            .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
    };
    AD_DOMAINS.into_iter().any(belongs_to)
        || (belongs_to("youtube.com") && url.path().starts_with("/pagead/"))
}

/// Branche le filtre. `enabled` peut changer à tout moment.
pub fn install(view: &WebView, enabled: Rc<Cell<bool>>) -> windows::core::Result<()> {
    let webview = view.webview();
    let environment = view.environment();
    // WebView2 ne nous consulte que pour ces motifs : le reste du trafic,
    // musique et connexion comprises, ne passe pas par ici.
    let patterns = AD_DOMAINS
        .iter()
        .flat_map(|d| [format!("*://{d}/*"), format!("*://*.{d}/*")])
        .chain(["*://*.youtube.com/pagead/*".to_owned()]);
    unsafe {
        for pattern in patterns {
            // L'API plus récente ne sert qu'aux « workers », inutiles ici.
            #[allow(deprecated)]
            webview.AddWebResourceRequestedFilter(
                &HSTRING::from(pattern),
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
            )?;
        }
        let handler = WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args.filter(|_| enabled.get()) else {
                return Ok(());
            };
            let mut address = PWSTR::null();
            args.Request()?.Uri(&mut address)?;
            // Les motifs sont larges : on revérifie l'adresse exacte.
            if is_ad_url(&take_pwstr(address)) {
                let empty = environment.CreateWebResourceResponse(
                    None,
                    204,
                    w!("No Content"),
                    w!("Access-Control-Allow-Origin: *"),
                )?;
                args.SetResponse(&empty)?;
            }
            Ok(())
        }));
        let mut token = 0;
        webview.add_WebResourceRequested(&handler, &mut token)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ad_addresses_are_blocked() {
        for address in [
            "https://googleads.g.doubleclick.net/pagead/id",
            "https://doubleclick.net/x",
            "https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js",
            "https://www.googleadservices.com/pagead/conversion/1/",
            "https://www.youtube.com/pagead/viewthroughconversion/1/",
            "https://music.youtube.com/pagead/adview?ai=1",
        ] {
            assert!(is_ad_url(address), "{address}");
        }
    }

    #[test]
    fn everything_else_passes() {
        for address in [
            "https://rr1---sn-abc.googlevideo.com/videoplayback?id=1",
            "https://music.youtube.com/youtubei/v1/player",
            "https://music.youtube.com/watch?v=pagead",
            "https://i.ytimg.com/vi/x/hq.jpg",
            "https://accounts.google.com/signin?continue=https://doubleclick.net/",
            "https://notdoubleclick.net/",
            "https://doubleclick.net.example.org/",
            "pas une adresse",
        ] {
            assert!(!is_ad_url(address), "{address}");
        }
    }
}
