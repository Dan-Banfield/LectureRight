//! Isolated GTK3 + WebKitGTK SSO sign-in helper binary (`lectureright-auth`).
//! Runs in its own process so GTK's GLib event loop never collides with GPUI's Wayland/Vulkan loop.

use std::cell::RefCell;
use std::io::Write;
use std::process;
use std::rc::Rc;
use std::time::{Duration, Instant};

use clap::Parser;
use gtk::prelude::*;
use serde::Serialize;
use webkit2gtk::{CookieManagerExt, WebContext, WebContextExt, WebView, WebViewExt};

#[derive(Parser, Debug)]
#[command(
    name = "lectureright-auth",
    about = "Embedded WebKitGTK SSO sign-in helper for Panopto ReCap"
)]
struct Args {
    /// Panopto hostname (e.g. recap.cloud.panopto.eu)
    #[arg(long, default_value = "recap.cloud.panopto.eu")]
    host: String,

    /// Maximum seconds to wait for SSO completion before timing out
    #[arg(long, default_value_t = 300)]
    timeout: u64,
}

#[derive(Serialize)]
struct CapturedCookie {
    name: String,
    value: String,
    domain: String,
    path: String,
}

#[derive(Serialize)]
struct AuthOutput {
    host: String,
    cookie_header: String,
    cookies: Vec<CapturedCookie>,
}

#[path = "../../core/src/origin.rs"]
mod origin;
fn complete_origin(uri: &str, host: &str) -> bool {
    url::Url::parse(uri).is_ok_and(|url| {
        url.scheme() == "https"
            && url.host_str() == Some(host)
            && url.username().is_empty()
            && url.password().is_none()
            && url.port().is_none()
            && !url
                .path()
                .to_ascii_lowercase()
                .contains("/pages/auth/login")
    })
}

#[test]
fn sso_must_return_to_tenant() {
    for uri in [
        "https://identity.test/?next=recap.test",
        "https://recap.test.evil.com/",
        "http://recap.test/",
        "https://recap.test:123/",
        "https://recap.test/Panopto/Pages/Auth/Login.aspx",
    ] {
        assert!(!complete_origin(uri, "recap.test"));
    }
    assert!(complete_origin(
        "https://recap.test/Panopto/Pages/Home.aspx",
        "recap.test"
    ));
}

fn main() {
    let args = Args::parse();
    let host = origin::canonical_host(&args.host).unwrap_or_else(|_| process::exit(1));
    let home_url = format!("https://{host}/Panopto/Pages/Home.aspx");

    if let Err(err) = gtk::init() {
        eprintln!("Failed to initialize GTK for ReCap sign-in window: {err}");
        process::exit(1);
    }

    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_title(&format!("Sign in to Panopto ReCap — {host}"));
    window.set_default_size(980, 740);
    window.set_position(gtk::WindowPosition::Center);

    let context = WebContext::new_ephemeral();
    let webview = WebView::with_context(&context);

    let vbox = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let info_bar = gtk::Label::new(Some(&format!(
        "Sign in with your university SSO account for {host}. This window closes automatically once authenticated."
    )));
    info_bar.set_margin_top(8);
    info_bar.set_margin_bottom(8);
    info_bar.set_margin_start(12);
    info_bar.set_margin_end(12);

    vbox.pack_start(&info_bar, false, false, 0);
    vbox.pack_start(&webview, true, true, 0);
    window.add(&vbox);

    let completed = Rc::new(RefCell::new(false));
    let timed_out = Rc::new(RefCell::new(false));

    let completed_close = completed.clone();
    window.connect_delete_event(move |_, _| {
        if !*completed_close.borrow() {
            gtk::main_quit();
        }
        glib::Propagation::Proceed
    });

    webview.load_uri(&home_url);
    window.show_all();

    let started = Instant::now();
    let timeout = Duration::from_secs(args.timeout.max(30));

    let webview_poll = webview.clone();
    let context_poll = context.clone();
    let window_poll = window.clone();
    let completed_poll = completed.clone();
    let timed_out_poll = timed_out.clone();
    let host_poll = host.clone();
    let home_url_poll = home_url.clone();

    glib::timeout_add_local(Duration::from_millis(500), move || {
        if *completed_poll.borrow() {
            return glib::ControlFlow::Break;
        }
        if started.elapsed() >= timeout {
            *timed_out_poll.borrow_mut() = true;
            window_poll.close();
            gtk::main_quit();
            return glib::ControlFlow::Break;
        }

        let current_uri = webview_poll
            .uri()
            .map(|u| u.to_string())
            .unwrap_or_default();

        // Wait until redirected back to Panopto after university SSO/MFA (and off Auth/Login).
        if complete_origin(&current_uri, &host_poll)
            && let Some(cookie_mgr) = context_poll.cookie_manager()
        {
            let view_cb = webview_poll.clone();
            let completed_cb = completed_poll.clone();
            let window_cb = window_poll.clone();
            let host_cb = host_poll.clone();
            cookie_mgr.cookies(
                &home_url_poll,
                Option::<&webkit2gtk::gio::Cancellable>::None,
                move |result| {
                    if *completed_cb.borrow()
                        || !view_cb
                            .uri()
                            .is_some_and(|uri| complete_origin(&uri, &host_cb))
                    {
                        return;
                    }
                    if let Ok(mut raw_cookies) = result {
                        let mut captured = Vec::new();
                        let mut has_aspxauth = false;
                        for c in &mut raw_cookies {
                            let name = c.name().map(|s| s.to_string()).unwrap_or_default();
                            let value = c.value().map(|s| s.to_string()).unwrap_or_default();
                            if name.is_empty() || value.is_empty() {
                                continue;
                            }
                            if name.eq_ignore_ascii_case(".ASPXAUTH") {
                                has_aspxauth = true;
                            }
                            captured.push(CapturedCookie {
                                name,
                                value,
                                domain: c.domain().map(|s| s.to_string()).unwrap_or_default(),
                                path: c
                                    .path()
                                    .map(|s| s.to_string())
                                    .unwrap_or_else(|| "/".to_string()),
                            });
                        }

                        if has_aspxauth {
                            *completed_cb.borrow_mut() = true;
                            let cookie_header = captured
                                .iter()
                                .map(|c| format!("{}={}", c.name, c.value))
                                .collect::<Vec<_>>()
                                .join("; ");
                            let payload = AuthOutput {
                                host: host_cb,
                                cookie_header,
                                cookies: captured,
                            };
                            if let Ok(json) = serde_json::to_string(&payload) {
                                println!("{json}");
                                let _ = std::io::stdout().flush();
                            }
                            window_cb.close();
                            gtk::main_quit();
                        }
                    }
                },
            );
        }

        glib::ControlFlow::Continue
    });

    gtk::main();

    if *completed.borrow() {
        process::exit(0);
    } else if *timed_out.borrow() {
        eprintln!("Timed out waiting for Panopto ReCap sign-in.");
        process::exit(3);
    } else {
        process::exit(2);
    }
}
