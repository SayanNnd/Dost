//! Makes a PDF from a page that Dost wrote. The window is never shown, and it has no part in capabilities/, so nothing on the page can call the app.
use std::path::PathBuf;

use tauri::AppHandle;

#[cfg(windows)]
pub async fn print(app: AppHandle, html: String, file: PathBuf) -> Result<(), String> {
    use std::{
        sync::atomic::{AtomicU32, Ordering},
        time::Duration,
    };

    use serde_json::Value;
    use tauri::{WebviewWindow, webview::PageLoadEvent};
    use tokio::{sync::mpsc, time::timeout};

    /// Closes the window also when a cancel drops the work.
    struct Paper(WebviewWindow);
    impl Drop for Paper {
        fn drop(&mut self) {
            let _ = self.0.destroy();
        }
    }

    const LIMIT: Duration = Duration::from_secs(15);
    static NEXT: AtomicU32 = AtomicU32::new(1);
    let late = |what: &str| format!("{what} took too long.");
    let label = format!("paper-{}", NEXT.fetch_add(1, Ordering::Relaxed));
    let (loaded, mut ready) = mpsc::unbounded_channel();
    let window = crate::windows::window(&app, &label, "paper.html")
        .title("Dost")
        .focused(false)
        .focusable(false)
        .skip_taskbar(true)
        .inner_size(800.0, 1100.0)
        .on_page_load(move |_, page| {
            if page.event() == PageLoadEvent::Finished {
                let _ = loaded.send(());
            }
        })
        .build()
        .map_err(|e| e.to_string())?;
    let paper = Paper(window);
    timeout(LIMIT, ready.recv()).await.map_err(|_| late("The page"))?;

    let (filled, mut letters) = mpsc::unbounded_channel();
    let fill = format!("(() => {{ document.body.innerHTML = {}; return document.body.innerText.length; }})()", Value::from(html));
    let tell = move |length| {
        let _ = filled.send(length);
    };
    paper.0.eval_with_callback(fill, tell).map_err(|e| e.to_string())?;
    let length = timeout(LIMIT, letters.recv()).await.map_err(|_| late("The page"))?;
    if length.and_then(|length| length.parse::<u64>().ok()).unwrap_or_default() == 0 {
        return Err("The page stayed empty.".into());
    }

    let (done, mut printed) = mpsc::unbounded_channel();
    let work = move |webview: tauri::webview::PlatformWebview| {
        // SAFETY: this runs on the thread of the window, as WebView2 wants it.
        if let Err(error) = unsafe { start(&webview, &file, done.clone()) } {
            let _ = done.send(Err(error.to_string()));
        }
    };
    paper.0.with_webview(work).map_err(|e| e.to_string())?;
    timeout(LIMIT * 2, printed.recv()).await.map_err(|_| late("The PDF"))?.unwrap_or_else(|| Err("The window closed.".into()))
}

#[cfg(windows)]
unsafe fn start(
    webview: &tauri::webview::PlatformWebview,
    file: &std::path::Path,
    done: tokio::sync::mpsc::UnboundedSender<Result<(), String>>,
) -> windows::core::Result<()> {
    use webview2_com::{
        Microsoft::Web::WebView2::Win32::{ICoreWebView2_7, ICoreWebView2Environment6},
        PrintToPdfCompletedHandler,
    };
    use windows::core::{HSTRING, Interface};

    unsafe {
        let page: ICoreWebView2_7 = webview.controller().CoreWebView2()?.cast()?;
        let paper = webview.environment().cast::<ICoreWebView2Environment6>()?.CreatePrintSettings()?;
        // A4, in inches.
        paper.SetPageWidth(8.27)?;
        paper.SetPageHeight(11.69)?;
        paper.SetMarginTop(0.7)?;
        paper.SetMarginBottom(0.7)?;
        paper.SetMarginLeft(0.75)?;
        paper.SetMarginRight(0.75)?;
        paper.SetShouldPrintBackgrounds(true)?;
        paper.SetShouldPrintHeaderAndFooter(false)?;
        let handler = PrintToPdfCompletedHandler::create(Box::new(move |result, ok| {
            let _ = done.send(match result {
                Ok(()) if ok => Ok(()),
                Ok(()) => Err("Windows did not write the file.".into()),
                Err(error) => Err(error.to_string()),
            });
            Ok(())
        }));
        page.PrintToPdf(&HSTRING::from(file.as_os_str()), &paper, &handler)
    }
}

#[cfg(not(windows))]
pub async fn print(_: AppHandle, _: String, _: PathBuf) -> Result<(), String> {
    Err("Dost makes a PDF only on Windows for now.".into())
}
