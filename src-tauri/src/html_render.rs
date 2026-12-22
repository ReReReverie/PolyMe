const MAX_PDF_BYTES: usize = 25 * 1024 * 1024;
const DOCUMENT_URL: &str = "https://polyme-render.invalid/document";

fn is_document_url(url: &str) -> bool {
    url == DOCUMENT_URL
}

fn allow_document_request(url: &str, method: &str, served: &std::cell::Cell<bool>) -> bool {
    is_document_url(url) && method == "GET" && !served.replace(true)
}

fn validate_pdf(bytes: Vec<u8>) -> Result<Vec<u8>, String> {
    if bytes.len() > MAX_PDF_BYTES || !bytes.starts_with(b"%PDF-") {
        return Err("The HTML renderer produced an invalid or oversized PDF.".into());
    }
    let document = lopdf::Document::load_mem(&bytes)
        .map_err(|e| format!("Read rendered PDF structure: {e}"))?;
    let pages = document.get_pages();
    if pages.is_empty() || pages.len() > 80 {
        return Err("The rendered PDF must contain between 1 and 80 pages.".into());
    }
    Ok(bytes)
}

#[cfg(not(windows))]
pub(crate) async fn render_html_pdf(_: &tauri::AppHandle, html: &[u8]) -> Result<Vec<u8>, String> {
    crate::export::validate_html(html)?;
    Err("HTML rendering requires Windows WebView2.".into())
}

#[cfg(windows)]
pub(crate) async fn render_html_pdf(
    app: &tauri::AppHandle,
    html: &[u8],
) -> Result<Vec<u8>, String> {
    crate::export::validate_html(html)?;
    let app = app.clone();
    let html = html.to_vec();
    tauri::async_runtime::spawn_blocking(move || windows_renderer::render(app, html))
        .await
        .map_err(|e| format!("HTML rendering task failed: {e}"))?
}

#[cfg(windows)]
mod windows_renderer {
    use super::*;
    use std::{
        cell::Cell,
        rc::Rc,
        sync::{
            atomic::{AtomicU64, Ordering},
            mpsc,
        },
        time::Duration,
    };
    use tauri::{WebviewUrl, WebviewWindowBuilder};
    use webview2_com::{
        CoTaskMemPWSTR, LaunchingExternalUriSchemeEventHandler, Microsoft::Web::WebView2::Win32::*,
        NavigationCompletedEventHandler, NavigationStartingEventHandler,
        NewWindowRequestedEventHandler, PermissionRequestedEventHandler,
        PrintToPdfStreamCompletedHandler, WebResourceRequestedEventHandler,
    };
    use windows::{
        core::{w, Interface, PCWSTR, PWSTR},
        Win32::{System::Com::IStream, UI::Shell::SHCreateMemStream},
    };

    static NEXT_WINDOW: AtomicU64 = AtomicU64::new(1);
    const TIMEOUT: Duration = Duration::from_secs(45);
    const HEADERS: &str = "Content-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nContent-Security-Policy: default-src 'none'; script-src 'none'; style-src 'unsafe-inline'; img-src data:; connect-src 'none'; frame-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'\r\nX-Content-Type-Options: nosniff";

    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(Some(0)).collect()
    }

    unsafe fn read_string(
        get: impl FnOnce(*mut PWSTR) -> windows::core::Result<()>,
    ) -> windows::core::Result<String> {
        let mut ptr = PWSTR::null();
        get(&mut ptr)?;
        Ok(CoTaskMemPWSTR::from(ptr).to_string())
    }

    unsafe fn read_pdf(stream: IStream) -> Result<Vec<u8>, String> {
        let mut bytes = Vec::new();
        let mut buffer = [0u8; 16 * 1024];
        loop {
            let mut count = 0;
            stream
                .Read(
                    buffer.as_mut_ptr().cast(),
                    buffer.len() as u32,
                    Some(&mut count),
                )
                .ok()
                .map_err(|e| format!("Read rendered PDF: {e}"))?;
            if count == 0 {
                break;
            }
            let count = count as usize;
            if count > buffer.len() || bytes.len() + count > MAX_PDF_BYTES {
                return Err("Rendered PDF exceeds 25 MiB.".into());
            }
            bytes.extend_from_slice(&buffer[..count]);
        }
        Ok(bytes)
    }

    unsafe fn install(
        controller: ICoreWebView2Controller,
        environment: ICoreWebView2Environment,
        html: Vec<u8>,
        result: mpsc::Sender<Result<Vec<u8>, String>>,
    ) -> windows::core::Result<()> {
        let view = controller.CoreWebView2()?;
        let settings = view.Settings()?;
        settings.SetIsScriptEnabled(false)?;
        settings.SetIsWebMessageEnabled(false)?;
        settings.SetAreHostObjectsAllowed(false)?;
        settings.SetAreDefaultScriptDialogsEnabled(false)?;
        settings.SetAreDevToolsEnabled(false)?;
        settings.SetAreDefaultContextMenusEnabled(false)?;
        settings.SetIsStatusBarEnabled(false)?;

        let html_stream =
            SHCreateMemStream(Some(&html)).ok_or_else(windows::core::Error::from_thread)?;
        let headers = wide(HEADERS);
        let ok = environment.CreateWebResourceResponse(
            &html_stream,
            200,
            PCWSTR(w!("OK").0),
            PCWSTR(headers.as_ptr()),
        )?;
        let denied = environment.CreateWebResourceResponse(
            None::<&IStream>,
            403,
            w!("Forbidden"),
            w!("Cache-Control: no-store"),
        )?;

        // Only the first exact document request receives content. Every other
        // intercepted request gets a synthetic response.
        let served = Rc::new(Cell::new(false));
        let emergency_controller = controller.clone();
        let resource_result = result.clone();
        let resource = WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
            let handled = (|| {
                let args = args.ok_or_else(windows::core::Error::from_thread)?;
                let request = args.Request()?;
                let uri = read_string(|p| request.Uri(p))?;
                let method = read_string(|p| request.Method(p))?;
                let allow = allow_document_request(&uri, &method, &served);
                if allow {
                    args.SetResponse(&ok)?;
                } else {
                    args.SetResponse(&denied)?;
                }
                Ok(())
            })();
            if let Err(ref error) = handled {
                let _ = emergency_controller.Close();
                let _ = resource_result.send(Err(format!("Block HTML resource request: {error}")));
            }
            handled
        }));
        let mut token = 0;
        view.add_WebResourceRequested(&resource, &mut token)?;
        view.cast::<ICoreWebView2_22>()?
            .AddWebResourceRequestedFilterWithRequestSourceKinds(
                w!("*"),
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL,
            )?;

        let started = Rc::new(Cell::new(false));
        let navigation = NavigationStartingEventHandler::create(Box::new({
            let started = started.clone();
            move |_, args| {
                if let Some(args) = args {
                    args.SetCancel(true)?;
                    let uri = read_string(|p| args.Uri(p))?;
                    let allow = is_document_url(&uri) && !started.replace(true);
                    args.SetCancel(!allow)?;
                }
                Ok(())
            }
        }));
        view.add_NavigationStarting(&navigation, &mut token)?;
        let frame_navigation = NavigationStartingEventHandler::create(Box::new(|_, args| {
            if let Some(args) = args {
                args.SetCancel(true)?;
            }
            Ok(())
        }));
        view.add_FrameNavigationStarting(&frame_navigation, &mut token)?;
        let popup = NewWindowRequestedEventHandler::create(Box::new(|_, args| {
            if let Some(args) = args {
                args.SetHandled(true)?;
            }
            Ok(())
        }));
        view.add_NewWindowRequested(&popup, &mut token)?;
        let permission = PermissionRequestedEventHandler::create(Box::new(|_, args| {
            if let Some(args) = args {
                args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?;
            }
            Ok(())
        }));
        view.add_PermissionRequested(&permission, &mut token)?;
        let external = LaunchingExternalUriSchemeEventHandler::create(Box::new(|_, args| {
            if let Some(args) = args {
                args.SetCancel(true)?;
            }
            Ok(())
        }));
        view.cast::<ICoreWebView2_18>()?
            .add_LaunchingExternalUriScheme(&external, &mut token)?;

        let printing = Cell::new(false);
        let completed = NavigationCompletedEventHandler::create(Box::new(move |sender, args| {
            let (Some(sender), Some(args)) = (sender, args) else {
                return Ok(());
            };
            let source = read_string(|p| sender.Source(p))?;
            if !is_document_url(&source) {
                return Ok(());
            }
            if printing.replace(true) {
                return Ok(());
            }
            let mut success = windows::core::BOOL(0);
            args.IsSuccess(&mut success)?;
            if !success.as_bool() {
                let _ = result.send(Err("HTML navigation failed.".into()));
                return Ok(());
            }
            let print_result = result.clone();
            let print =
                PrintToPdfStreamCompletedHandler::create(Box::new(move |status, stream| {
                    let output = status
                        .map_err(|e| format!("Print HTML to PDF: {e}"))
                        .and_then(|_| {
                            stream.ok_or_else(|| "WebView2 returned no PDF stream.".into())
                        })
                        .and_then(|stream| read_pdf(stream));
                    let _ = print_result.send(output);
                    Ok(())
                }));
            let print_start = sender.cast::<ICoreWebView2_16>().and_then(|view| {
                view.PrintToPdfStream(None::<&ICoreWebView2PrintSettings>, &print)
            });
            if let Err(e) = print_start {
                let _ = result.send(Err(format!("Start HTML printing: {e}")));
            }
            Ok(())
        }));
        view.add_NavigationCompleted(&completed, &mut token)?;
        view.Navigate(PCWSTR(wide(DOCUMENT_URL).as_ptr()))?;
        Ok(())
    }

    pub(super) fn render(app: tauri::AppHandle, html: Vec<u8>) -> Result<Vec<u8>, String> {
        let profile =
            tempfile::tempdir().map_err(|e| format!("Create isolated renderer profile: {e}"))?;
        let label = format!(
            "html-render-{}",
            NEXT_WINDOW.fetch_add(1, Ordering::Relaxed)
        );
        let blank = "about:blank"
            .parse()
            .map_err(|e| format!("Invalid blank URL: {e}"))?;
        let window = WebviewWindowBuilder::new(&app, label, WebviewUrl::External(blank))
            .visible(false)
            .data_directory(profile.path().to_path_buf())
            .build()
            .map_err(|e| format!("Create isolated HTML renderer: {e}"))?;
        let (tx, rx) = mpsc::channel();
        let setup_tx = tx.clone();
        let setup = window.with_webview(move |platform| unsafe {
            if let Err(e) = install(
                platform.controller(),
                platform.environment(),
                html,
                setup_tx.clone(),
            ) {
                let _ = setup_tx.send(Err(format!("Configure isolated HTML renderer: {e}")));
            }
        });
        let result = match setup {
            Ok(()) => rx
                .recv_timeout(TIMEOUT)
                .unwrap_or_else(|_| Err("HTML rendering timed out.".into())),
            Err(e) => Err(format!("Access isolated HTML renderer: {e}")),
        };
        let (closed_tx, closed_rx) = mpsc::channel();
        if window
            .with_webview(move |platform| {
                let closed = unsafe { platform.controller().Close() };
                let _ = closed_tx.send(closed);
            })
            .is_ok()
        {
            let _ = closed_rx.recv_timeout(Duration::from_secs(2));
        }
        let _ = window.destroy();
        drop(profile);
        result.and_then(validate_pdf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_exact_document_is_allowed() {
        assert!(is_document_url(DOCUMENT_URL));
        for url in [
            "https://polyme-render.invalid/document?x",
            "https://polyme-render.invalid.evil/document",
            "file:///C:/private",
            "about:blank",
            "data:text/html,hello",
        ] {
            assert!(!is_document_url(url));
        }
    }

    #[test]
    fn document_is_served_once_and_only_for_get() {
        let served = std::cell::Cell::new(false);
        assert!(!allow_document_request("file:///private", "GET", &served));
        assert!(!allow_document_request(DOCUMENT_URL, "POST", &served));
        assert!(allow_document_request(DOCUMENT_URL, "GET", &served));
        assert!(!allow_document_request(DOCUMENT_URL, "GET", &served));
    }

    #[test]
    fn rejects_invalid_and_oversized_pdf() {
        use lopdf::{dictionary, Document};
        let mut document = Document::with_version("1.7");
        let pages = document.new_object_id();
        let page = document.add_object(dictionary! {
            "Type" => "Page", "Parent" => pages,
            "MediaBox" => vec![0.into(), 0.into(), 100.into(), 100.into()],
        });
        document.objects.insert(
            pages,
            dictionary! {
                "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1,
            }
            .into(),
        );
        let root = document.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
        document.trailer.set("Root", root);
        let mut pdf = Vec::new();
        document.save_to(&mut pdf).unwrap();
        assert_eq!(validate_pdf(pdf.clone()).unwrap(), pdf);
        assert!(validate_pdf(b"%PDF-1.7".to_vec()).is_err());
        assert!(validate_pdf(b"not a PDF".to_vec()).is_err());
        let mut oversized = vec![0; MAX_PDF_BYTES + 1];
        oversized[..5].copy_from_slice(b"%PDF-");
        assert!(validate_pdf(oversized).is_err());
    }

    #[test]
    fn input_validation_rejects_active_and_external_content() {
        assert!(crate::export::validate_html(b"<p>Static</p>").is_ok());
        assert!(crate::export::validate_html(b"<script>bad()</script>").is_err());
        assert!(crate::export::validate_html(b"<p><img src='file:///secret'></p>").is_err());
        assert!(crate::export::validate_html(&vec![b'a'; 8 * 1024 * 1024 + 1]).is_err());
    }
}
