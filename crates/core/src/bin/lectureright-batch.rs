//! Headless batch pipeline for LectureRight:
//! Fetches Panopto ReCap lectures for selected modules (default: CSC2031, CSC2032, CSC2035),
//! skips any lecture already saved in the library, downloads audio, transcribes locally
//! with Whisper, distils structured StudyNotes using Gemini Helium Medium (`agy`),
//! saves into LectureRight XDG storage, and publishes new notes to `LectureRight-web`.

use std::collections::HashSet;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};
use lectureright_core::agents::{AgentKind, LocalAgent, resolve_binary};
use lectureright_core::generator::{GenerationRequest, generate_with_agent};
use lectureright_core::note::NoteSource;
use lectureright_core::panopto::{
    DEFAULT_PANOPTO_HOST, PanoptoClient, PanoptoError, PanoptoSession, RecapLecture,
};
use lectureright_core::storage::Storage;
use lectureright_core::transcription;

const DEFAULT_MODULES: &[&str] = &["CSC2031", "CSC2032", "CSC2035"];
const DEFAULT_BATCH_MODEL: &str = "gemini-helium-medium";
const PAGE_SIZE: u32 = 150;
const MAX_PAGES: u32 = 40;

#[derive(Debug)]
struct Args {
    modules: Vec<String>,
    agent: AgentKind,
    model: String,
    dry_run: bool,
    no_publish: bool,
    publish_every: usize,
    limit: Option<usize>,
    since: Option<String>,
    reauth: bool,
    web_dir: Option<PathBuf>,
}

fn print_help() {
    println!(
        r#"lectureright-batch — Automated Panopto -> Whisper -> AI -> Cloudflare uploader

USAGE:
  lectureright-batch [OPTIONS]

OPTIONS:
  --modules <LIST>      Comma-separated module codes (default: CSC2031,CSC2032,CSC2035)
  --model <ID>          AI model ID (default: gemini-helium-medium)
  --agent <KIND>        CLI agent: agy|codex|claude|gemini|pi|opencode (default: agy)
  --dry-run             List matching lectures (DONE vs TODO) without downloading or generating
  --limit <N>           Process at most N new lectures in this run
  --since <YYYY-MM-DD>  Only include lectures on or after this date (e.g. 2026-09-01)
  --publish-every <N>   Run lectureright-publish after every N new notes (default: 0 = once at end)
  --no-publish          Save locally only; skip uploading to LectureRight-web
  --web-dir <PATH>      Path to LectureRight-web checkout (auto-detected if omitted)
  --reauth              Launch lectureright-auth SSO window to refresh Panopto session first
  -h, --help            Show this help message
"#
    );
}

fn parse_agent(raw: &str) -> Result<AgentKind> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "agy" | "antigravity" => Ok(AgentKind::Antigravity),
        "codex" => Ok(AgentKind::Codex),
        "claude" => Ok(AgentKind::Claude),
        "gemini" => Ok(AgentKind::Gemini),
        "pi" => Ok(AgentKind::Pi),
        "opencode" => Ok(AgentKind::OpenCode),
        other => bail!("Unsupported agent '{other}'. Use agy|codex|claude|gemini|pi|opencode."),
    }
}

fn parse_args() -> Result<Args> {
    let mut args = Args {
        modules: DEFAULT_MODULES.iter().map(|s| (*s).to_string()).collect(),
        agent: AgentKind::Antigravity,
        model: DEFAULT_BATCH_MODEL.to_string(),
        dry_run: false,
        no_publish: false,
        publish_every: 0,
        limit: None,
        since: None,
        reauth: false,
        web_dir: None,
    };

    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                print_help();
                std::process::exit(0);
            }
            "--dry-run" => args.dry_run = true,
            "--no-publish" => args.no_publish = true,
            "--reauth" => args.reauth = true,
            "--modules" => {
                let val = it.next().context("--modules requires a value")?;
                args.modules = val
                    .split(',')
                    .map(|s| s.trim().to_ascii_uppercase())
                    .filter(|s| !s.is_empty())
                    .collect();
                anyhow::ensure!(!args.modules.is_empty(), "--modules cannot be empty");
            }
            "--model" => {
                args.model = it.next().context("--model requires a value")?;
            }
            "--agent" => {
                let val = it.next().context("--agent requires a value")?;
                args.agent = parse_agent(&val)?;
            }
            "--limit" => {
                let val = it.next().context("--limit requires a value")?;
                args.limit = Some(val.parse().context("--limit must be a positive integer")?);
            }
            "--since" => {
                args.since = Some(it.next().context("--since requires a YYYY-MM-DD value")?);
            }
            "--publish-every" => {
                let val = it.next().context("--publish-every requires a value")?;
                args.publish_every = val
                    .parse()
                    .context("--publish-every must be a non-negative integer")?;
            }
            "--web-dir" => {
                let val = it.next().context("--web-dir requires a value")?;
                args.web_dir = Some(PathBuf::from(val));
            }
            other => bail!("Unknown argument '{other}'. Run with --help for usage."),
        }
    }
    Ok(args)
}

fn matches_module(lecture: &RecapLecture, wanted: &[String]) -> bool {
    if let Some(code) = &lecture.module_code {
        let upper = code.to_ascii_uppercase();
        if wanted.contains(&upper) {
            return true;
        }
    }
    let haystack = format!(
        "{} {}",
        lecture.module_name.to_ascii_uppercase(),
        lecture.folder_raw_name.to_ascii_uppercase()
    );
    wanted.iter().any(|w| haystack.contains(w))
}

fn resolve_auth_helper() -> PathBuf {
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let sibling = dir.join("lectureright-auth");
        if sibling.is_file() {
            return sibling;
        }
    }
    for candidate in [
        "/home/dbanfi/Documents/Projects/LectureRight/target/release/lectureright-auth",
        "/home/dbanfi/Documents/Projects/LectureRight/target/debug/lectureright-auth",
    ] {
        let p = PathBuf::from(candidate);
        if p.is_file() {
            return p;
        }
    }
    PathBuf::from("lectureright-auth")
}

fn run_reauth(storage: &Storage) -> Result<PanoptoSession> {
    let settings = storage.load_settings();
    let host = if settings.panopto_host.trim().is_empty() {
        DEFAULT_PANOPTO_HOST.to_string()
    } else {
        settings.panopto_host
    };
    let helper = resolve_auth_helper();
    println!("Launching Panopto SSO sign-in window for {host}...");
    let output = Command::new(&helper)
        .args(["--host", &host])
        .stdin(Stdio::null())
        .output()
        .with_context(|| format!("Could not launch {}", helper.display()))?;
    if !output.status.success() {
        bail!("Panopto sign-in window closed or failed.");
    }
    let parsed: serde_json::Value =
        serde_json::from_slice(&output.stdout).context("Invalid output from lectureright-auth")?;
    let cookie_header = parsed["cookie_header"]
        .as_str()
        .context("Missing cookie_header from lectureright-auth")?;
    let session = PanoptoSession::from_cookie_header(host, cookie_header);
    storage.save_session(&session)?;
    println!("Saved fresh Panopto session.");
    Ok(session)
}

async fn fetch_all_lectures(client: &PanoptoClient) -> Result<Vec<RecapLecture>, PanoptoError> {
    let mut all = Vec::new();
    let mut seen = HashSet::new();

    for page in 0..MAX_PAGES {
        let (batch, _) = client.list_lectures(None, None, page, PAGE_SIZE).await?;
        let before = seen.len();
        for lec in batch {
            if seen.insert(lec.id.clone()) {
                all.push(lec);
            }
        }
        if seen.len() == before {
            break;
        }
    }
    Ok(all)
}

fn run_publish(web_dir: Option<&PathBuf>) -> Result<()> {
    println!("\nPublishing new notes to lectureright.danbanfield.co.uk...");
    let status = if let Some(dir) = web_dir {
        Command::new("npm")
            .args(["run", "sync"])
            .current_dir(dir)
            .status()
            .with_context(|| format!("Failed to run `npm run sync` in {}", dir.display()))?
    } else if let Some(bin) = resolve_binary("lectureright-publish") {
        Command::new(bin)
            .status()
            .context("Failed to execute lectureright-publish")?
    } else {
        let fallback = PathBuf::from("/home/dbanfi/Documents/Projects/LectureRight-web");
        Command::new("npm")
            .args(["run", "sync"])
            .current_dir(&fallback)
            .status()
            .with_context(|| format!("Failed to run `npm run sync` in {}", fallback.display()))?
    };

    anyhow::ensure!(status.success(), "Publish command exited with {status}");
    Ok(())
}

fn main() -> Result<()> {
    // Support bundled Whisper subprocess mode if whisper-cli isn't used.
    if std::env::args_os().nth(1).as_deref() == Some(transcription::WORKER.as_ref()) {
        return transcription::worker();
    }

    let args = parse_args()?;
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    rt.block_on(run(args))
}

async fn run(args: Args) -> Result<()> {
    let storage = Storage::default_xdg().context("Could not open LectureRight XDG storage")?;
    let mut library = storage.ensure_sample_note_if_empty()?;

    let session = if args.reauth {
        run_reauth(&storage)?
    } else {
        match storage.load_session() {
            Some(s) => s,
            None => {
                bail!(
                    "No saved Panopto session found. Run `lectureright-batch --reauth` to sign in."
                );
            }
        }
    };

    let client = PanoptoClient::new(session.clone()).context("Invalid Panopto session")?;
    let host = client.host().to_string();

    println!(
        "Scanning Panopto ({host}) for modules: {}",
        args.modules.join(", ")
    );
    let all_lectures = match fetch_all_lectures(&client).await {
        Ok(list) => list,
        Err(PanoptoError::SessionExpired) => {
            bail!(
                "Panopto session expired. Run `lectureright-batch --reauth` (or sign in via the LectureRight desktop app) and retry."
            );
        }
        Err(err) => return Err(err.into()),
    };

    let mut matching: Vec<RecapLecture> = all_lectures
        .into_iter()
        .filter(|lec| matches_module(lec, &args.modules))
        .filter(|lec| match (&args.since, &lec.start_time) {
            (Some(since), Some(date)) => date.as_str() >= since.as_str(),
            _ => true,
        })
        .collect();

    // Process oldest-first so earlier lectures enrich module glossary vocabulary for Whisper.
    matching.sort_by(|a, b| {
        a.module_code
            .cmp(&b.module_code)
            .then_with(|| a.start_time.cmp(&b.start_time))
            .then_with(|| a.title.cmp(&b.title))
    });

    let mut done_count = 0usize;
    let mut todo = Vec::new();
    for lec in matching {
        let already = library.find_note_by_session(&host, &lec.id).is_some();
        if already {
            done_count += 1;
            if args.dry_run {
                println!(
                    "[DONE] {} | {} | {}",
                    lec.module_code.as_deref().unwrap_or("GEN"),
                    lec.start_time.as_deref().unwrap_or("----------"),
                    lec.title
                );
            }
        } else {
            if args.dry_run {
                println!(
                    "[TODO] {} | {} | {}",
                    lec.module_code.as_deref().unwrap_or("GEN"),
                    lec.start_time.as_deref().unwrap_or("----------"),
                    lec.title
                );
            }
            todo.push(lec);
        }
    }

    println!(
        "\nSummary: {} already done, {} remaining to process.",
        done_count,
        todo.len()
    );

    if args.dry_run {
        return Ok(());
    }
    if todo.is_empty() {
        println!("Everything is already up to date!");
        return Ok(());
    }

    if let Some(limit) = args.limit {
        todo.truncate(limit);
        println!("Limiting this run to {} lecture(s).", todo.len());
    }

    let binary = resolve_binary(args.agent.command())
        .with_context(|| format!("CLI agent `{}` not found in PATH.", args.agent.command()))?;
    let agent = LocalAgent {
        kind: args.agent,
        binary,
    };

    println!(
        "Agent: {} | Model: {} | Preparing local Whisper models...",
        agent.kind.label(),
        args.model
    );
    let models = transcription::prepare_models()
        .await
        .context("Failed to prepare Whisper models")?;

    let total = todo.len();
    let mut generated_total = 0usize;
    let mut since_last_publish = 0usize;
    let mut failed: Vec<(String, String)> = Vec::new();

    for (idx, lecture) in todo.into_iter().enumerate() {
        let n = idx + 1;
        let mod_label = lecture.module_code.as_deref().unwrap_or("GEN").to_string();
        println!(
            "\n[{n}/{total}] {mod_label} — {} ({})",
            lecture.title,
            lecture.start_time.as_deref().unwrap_or("no date")
        );

        println!("  1/3 Downloading & decoding Panopto audio...");
        let audio = match client.download_audio(&lecture.id).await {
            Ok(wav) => wav,
            Err(err) => {
                if matches!(
                    err.downcast_ref::<PanoptoError>(),
                    Some(PanoptoError::SessionExpired)
                ) {
                    eprintln!(
                        "  Panopto session expired mid-run. Run `lectureright-batch --reauth` to resume."
                    );
                    break;
                }
                eprintln!("  SKIP (audio error): {err}");
                failed.push((lecture.title.clone(), err.to_string()));
                continue;
            }
        };

        println!("  2/3 Transcribing locally with Whisper...");
        let vocab = transcription::vocabulary(&lecture, &library);
        let transcript = match transcription::transcribe(&models, audio.path(), &vocab).await {
            Ok(t) => t,
            Err(err) => {
                eprintln!("  SKIP (transcription error): {err}");
                failed.push((lecture.title.clone(), err.to_string()));
                continue;
            }
        };
        drop(audio);

        println!(
            "  3/3 Generating study notes with {} ({})...",
            agent.kind.label(),
            args.model
        );
        let req = GenerationRequest {
            lecture_title: lecture.title.clone(),
            module_code: lecture.module_code.clone(),
            module_name: lecture.module_name.clone(),
            lecture_date: lecture.start_time.clone(),
            duration_minutes: lecture.duration_seconds.map(|s| (s / 60).max(1) as u32),
            source: NoteSource::Panopto {
                host: host.clone(),
                session_id: lecture.id.clone(),
                folder_id: Some(lecture.folder_id.clone()),
                viewer_url: Some(lecture.viewer_url.clone()),
            },
            transcript_text: transcript.clone(),
        };

        let note = match generate_with_agent(&agent, &args.model, &req, None).await {
            Ok(note) => note,
            Err(err) => {
                eprintln!("  SKIP (generation error): {err}");
                failed.push((lecture.title.clone(), err.to_string()));
                continue;
            }
        };

        let (saved, updated_index) = storage
            .save_generated(note, &transcript, None)
            .context("Failed to save generated note to LectureRight storage")?;
        library = updated_index;
        generated_total += 1;
        since_last_publish += 1;
        println!("  Saved note {} under {}", saved.id, saved.module_name);

        if !args.no_publish && args.publish_every > 0 && since_last_publish >= args.publish_every {
            if let Err(err) = run_publish(args.web_dir.as_ref()) {
                eprintln!("  Warning: incremental publish failed (notes are safe locally): {err}");
            } else {
                since_last_publish = 0;
            }
        }
    }

    println!(
        "\nBatch finished: {} newly generated, {} failed.",
        generated_total,
        failed.len()
    );
    for (title, err) in &failed {
        eprintln!("  FAILED: {title} -> {err}");
    }

    if !args.no_publish && since_last_publish > 0 {
        run_publish(args.web_dir.as_ref())?;
    }

    Ok(())
}
