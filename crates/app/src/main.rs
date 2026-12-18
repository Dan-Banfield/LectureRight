//! LectureRight — Native Rust GPUI desktop app for distilling Panopto ReCap lectures
//! into bite-sized, exam-complete study notes following the Sonora GPUI Design System.

use std::borrow::Cow;

use gpui::{AppContext, Bounds, WindowBounds, WindowOptions, px, size};
use lectureright_core::storage::Storage;
use state::{AppState, theme_from_settings};
use views::LectureRightShell;

const INTER_REGULAR: &[u8] = include_bytes!("../../../assets/fonts/Inter-Regular.ttf");
const INTER_MEDIUM: &[u8] = include_bytes!("../../../assets/fonts/Inter-Medium.ttf");
const INTER_SEMIBOLD: &[u8] = include_bytes!("../../../assets/fonts/Inter-SemiBold.ttf");
const INTER_BOLD: &[u8] = include_bytes!("../../../assets/fonts/Inter-Bold.ttf");
const INTER_ITALIC: &[u8] = include_bytes!("../../../assets/fonts/Inter-Italic.ttf");

fn main() {
    if std::env::args_os().nth(1).as_deref()
        == Some(lectureright_core::transcription::WORKER.as_ref())
    {
        if let Err(error) = lectureright_core::transcription::worker() {
            eprintln!("Transcription failed: {error}");
            std::process::exit(1);
        }
        return;
    }
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .init();

    let storage = Storage::default_xdg().unwrap_or_else(|err| {
        eprintln!("Could not open LectureRight storage. {err:#}");
        std::process::exit(1);
    });
    if std::env::args_os().nth(1).as_deref() == Some("--repair-modules".as_ref()) {
        match storage.repair_modules() {
            Ok(index) if index.warning.is_none() => {
                println!("Checked {} module folders.", index.modules.len())
            }
            Ok(index) => {
                eprintln!("Repair incomplete. {}", index.warning.unwrap());
                std::process::exit(1)
            }
            Err(e) => {
                eprintln!("Repair stopped. {e}");
                std::process::exit(1)
            }
        }
        return;
    }
    if std::env::args_os().nth(1).as_deref() == Some("--recover-library".as_ref()) {
        eprintln!(
            "Rebuilding from notes cannot restore progress, empty folders or original ordering."
        );
        match storage.recover_library() {
            Ok(index) => {
                println!("Recovered {} notes.", index.notes.len());
                if let Some(warning) = index.warning {
                    eprintln!("Warning: {warning}");
                }
            }
            Err(err) => {
                eprintln!("Recovery stopped. {err:#}");
                std::process::exit(1);
            }
        }
        return;
    }
    let initial_settings = storage.load_settings();
    let initial_theme = theme_from_settings(&initial_settings);

    gpui_platform::application().run(move |cx| {
        let _ = cx.text_system().add_fonts(vec![
            Cow::Borrowed(INTER_REGULAR),
            Cow::Borrowed(INTER_MEDIUM),
            Cow::Borrowed(INTER_SEMIBOLD),
            Cow::Borrowed(INTER_BOLD),
            Cow::Borrowed(INTER_ITALIC),
        ]);

        cx.set_global(initial_theme);
        cx.set_reduce_motion(initial_settings.reduce_motion);

        let app_state = cx.new(|_| AppState::new(storage));
        app_state.update(cx, |st, cx| st.bootstrap(cx));

        let bounds = Bounds::centered(None, size(px(1280.0), px(820.0)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            app_id: Some("lectureright".into()),
            titlebar: Some(gpui::TitlebarOptions {
                title: Some("LectureRight".into()),
                appears_transparent: true,
                traffic_light_position: None,
            }),
            ..Default::default()
        };

        let open_task = cx.open_window(options, move |window, cx| {
            cx.new(|cx| LectureRightShell::new(app_state.clone(), window, cx))
        });
        cx.spawn(async move |_| {
            if let Err(err) = open_task.await {
                eprintln!("LectureRight failed to open window: {err:?}");
            }
        })
        .detach();

        cx.activate(true);
    });
}
