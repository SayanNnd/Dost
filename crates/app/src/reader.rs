//! Reads a website in a window that is never shown.
//! It has no part in capabilities/, so a website cannot call the app. It keeps no cookies and knows no account of the user.
use std::{
    net::ToSocketAddrs,
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant},
};

use dost_desktop::web::{is_public, is_public_ip};
use serde_json::Value;
use tauri::{
    AppHandle, Manager, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    webview::{NewWindowResponse, PermissionResponse},
};
use tokio::{
    sync::mpsc,
    task::spawn_blocking,
    time::{sleep, timeout},
};

use crate::testing;

const LIMIT: Duration = Duration::from_secs(10);

const LOOK: &str = r#"(() => {
    const main = document.querySelector('[data-testid=mainline], .react-results--main, #b_results, main, article, [role=main]');
    const from = main && main.innerText.length > 300 ? main : document.body;
    const links = new Map();
    for (const a of from?.querySelectorAll('a[href^=http]') ?? []) {
        const name = a.innerText.replace(/\s+/g, ' ').trim();
        if (name.length > 11 && !name.startsWith('http') && !links.has(a.href)) links.set(a.href, name);
        if (links.size > 60) break;
    }
    const text = (from?.innerText ?? '').replace(/[ \t]+/g, ' ').replace(/\s*\n\s*/g, '\n').trim();
    return { url: location.href, title: document.title, done: document.readyState === 'complete', length: text.length,
        text: text.slice(0, 8000), links: [...links].map(([url, name]) => ({ url, name })) };
})()"#;

/// Closes the window also when a stop drops the work.
struct Reader(WebviewWindow);

impl Drop for Reader {
    fn drop(&mut self) {
        let _ = self.0.destroy();
    }
}

/// A public name can lead to a device in the home network. A name that this computer does not know leads nowhere.
async fn leads_home(url: &Url) -> bool {
    let (Some(host), Some(port)) = (url.host_str().map(str::to_owned), url.port_or_known_default()) else { return true };
    let places = spawn_blocking(move || (host.as_str(), port).to_socket_addrs().map(Vec::from_iter).unwrap_or_default());
    places.await.is_ok_and(|places| places.iter().any(|place| !is_public_ip(place.ip())))
}

pub async fn read(app: &AppHandle, url: Url) -> Result<Value, String> {
    const HOME: &str = "Dost reads only public websites in the background.";
    let practice = testing::web();
    if practice.is_none() && leads_home(&url).await {
        return Err(HOME.into());
    }
    static NEXT: AtomicU32 = AtomicU32::new(1);
    let label = format!("reader-{}", NEXT.fetch_add(1, Ordering::Relaxed));
    let folder = app.path().app_local_data_dir().map_err(|e| e.to_string())?.join("reader");
    let mut switches = "--disable-features=msWebOOUI,msPdfOOUI --mute-audio".to_owned();
    if let Some(place) = &practice {
        switches += &format!(" --host-resolver-rules=\"MAP *.example {place}\"");
    }
    let window = WebviewWindowBuilder::new(app, label, WebviewUrl::External(url))
        .title("Dost")
        .visible(false)
        .focused(false)
        .focusable(false)
        .skip_taskbar(true)
        .inner_size(1200.0, 900.0)
        .incognito(true)
        .data_directory(folder)
        .additional_browser_args(&switches)
        // Also after a redirect: nothing on this computer or in the home network.
        .on_navigation(|url| url.as_str() == "about:blank" || is_public(url))
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_download(|_, _| false)
        .on_permission_request(|_, _| PermissionResponse::Deny)
        .build()
        .map_err(|e| e.to_string())?;
    let reader = Reader(window);

    let started = Instant::now();
    let (mut page, mut same) = (Value::Null, 0);
    while started.elapsed() < LIMIT {
        sleep(Duration::from_millis(250)).await;
        let (send, mut answer) = mpsc::unbounded_channel();
        let tell = move |text| {
            let _ = send.send(text);
        };
        if reader.0.eval_with_callback(LOOK, tell).is_err() {
            break;
        }
        let Ok(Some(text)) = timeout(Duration::from_secs(2), answer.recv()).await else { continue };
        let Ok(now) = serde_json::from_str::<Value>(&text) else { continue };
        if now["url"] == "about:blank" || !now.is_object() {
            continue;
        }
        // Many pages write their text after they load, so wait until it stays the same.
        same = if now["length"] == page["length"] { same + 1 } else { 0 };
        let long = now["length"].as_u64().is_some_and(|n| n > 300);
        let ready = now["done"] == true && same >= if long { 2 } else { 8 };
        page = now;
        if ready {
            break;
        }
    }
    // After a redirect, the name can be another one.
    if practice.is_none()
        && let Some(end) = page["url"].as_str().and_then(|url| Url::parse(url).ok())
        && leads_home(&end).await
    {
        return Err(HOME.into());
    }
    if page["length"].as_u64().unwrap_or_default() == 0 {
        return Err("The website did not open or has no text.".into());
    }
    Ok(page)
}
