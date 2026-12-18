//! Local English lecture transcription. The native decoder runs in a cancellable
//! child process so a driver failure cannot take down the desktop application.
use crate::{panopto::RecapLecture, storage::LibraryIndex};
use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
use tempfile::NamedTempFile;
use tokio::{io::AsyncWriteExt, process::Command};
use whisper_rs::{
    FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters, WhisperVadContext,
    WhisperVadContextParams, WhisperVadParams,
};

const SMALL: &str = "ggml-small.en-q5_1.bin";
const VAD: &str = "ggml-silero-v6.2.0.bin";
pub const WORKER: &str = "--transcribe-wav";

pub fn vocabulary(lecture: &RecapLecture, library: &LibraryIndex) -> String {
    let mut terms = vec![lecture.module_name.clone(), lecture.title.clone()];
    for note in &library.notes {
        let same = match &lecture.module_code {
            Some(code) => note.module_code.as_ref() == Some(code),
            None => !lecture.module_name.is_empty() && note.module_name == lecture.module_name,
        };
        if same {
            for term in &note.glossary_terms {
                if terms.len() >= 26 {
                    break;
                }
                if !terms.contains(term) {
                    terms.push(term.clone());
                }
            }
        }
    }
    terms
        .join(", ")
        .chars()
        .filter(|c| !c.is_control())
        .take(400)
        .collect()
}

pub async fn prepare_models() -> Result<PathBuf> {
    let dir = dirs::cache_dir()
        .context("No user cache directory")?
        .join("lectureright/models");
    tokio::fs::create_dir_all(&dir).await?;
    let client = reqwest::Client::builder()
        .https_only(true)
        .timeout(Duration::from_secs(900))
        .build()?;
    for (name, repo, digest) in [
        (
            SMALL,
            "ggerganov/whisper.cpp",
            "bfdff4894dcb76bbf647d56263ea2a96645423f1669176f4844a1bf8e478ad30",
        ),
        (
            VAD,
            "ggml-org/whisper-vad",
            "2aa269b785eeb53a82983a20501ddf7c1d9c48e33ab63a41391ac6c9f7fb6987",
        ),
    ] {
        let path = dir.join(name);
        let existing = path.clone();
        if tokio::task::spawn_blocking(move || {
            let Ok(mut file) = std::fs::File::open(existing) else {
                return false;
            };
            let mut hash = Sha256::new();
            std::io::copy(&mut file, &mut hash).is_ok()
                && format!("{:x}", hash.finalize()) == digest
        })
        .await?
        {
            continue;
        }

        let url = format!("https://huggingface.co/{repo}/resolve/main/{name}");
        let mut response = client.get(url).send().await?.error_for_status()?;
        let tmp = NamedTempFile::new_in(&dir)?;
        let mut file = tokio::fs::File::from_std(tmp.reopen()?);
        let mut hash = Sha256::new();
        while let Some(chunk) = response.chunk().await? {
            hash.update(&chunk);
            file.write_all(&chunk).await?;
        }
        file.flush().await?;
        ensure!(
            format!("{:x}", hash.finalize()) == digest,
            "Checksum mismatch for {name}"
        );
        tmp.persist(path)?;
    }
    Ok(dir)
}

// The pinned standalone Vulkan build has a faster decoder on Iris Xe.
// Use the text output file so Whisper retains timestamp-based segmentation.
async fn run_cli(exe: &Path, models: &Path, wav: &Path, prompt: &str) -> Result<String> {
    let temp = tempfile::tempdir()?;
    let mut cmd = Command::new(exe);
    cmd.arg("-m")
        .arg(models.join(SMALL))
        .arg("-f")
        .arg(wav)
        .args([
            "-t", "4", "-bs", "1", "-bo", "1", "-l", "en", "-fa", "--vad", "-vm",
        ])
        .arg(models.join(VAD))
        .args([
            "--vad-min-silence-duration-ms",
            "2500",
            "--vad-speech-pad-ms",
            "400",
        ])
        .arg("--prompt")
        .arg(prompt)
        .args(["-otxt", "-of"])
        .arg(temp.path().join("transcript"));
    let (status, _) = crate::process::run(&mut cmd, b"", false).await?;
    ensure!(status.success(), "Whisper CLI failed");
    let text = tokio::fs::read_to_string(temp.path().join("transcript.txt")).await?;
    ensure!(!text.trim().is_empty(), "No speech detected");
    Ok(text)
}

pub async fn transcribe(models: &Path, wav: &Path, prompt: &str) -> Result<String> {
    // One shared budget, including the optional external CLI and CPU retry.
    tokio::time::timeout(
        Duration::from_secs(4 * 3600),
        transcribe_with(
            models,
            wav,
            prompt,
            &std::env::current_exe()?,
            dirs::data_local_dir().map(|dir| dir.join("lectureright/bin/whisper-cli")),
        ),
    )
    .await
    .context("Whisper transcription timed out")?
}

async fn transcribe_with(
    models: &Path,
    wav: &Path,
    prompt: &str,
    exe: &Path,
    cli: Option<PathBuf>,
) -> Result<String> {
    if let Some(cli) = cli
        && cli.is_file()
    {
        match run_cli(&cli, models, wav, prompt).await {
            Ok(text) => return Ok(text),
            Err(err) => eprintln!("Using built-in Whisper after CLI error: {err}"),
        }
    }

    for backend in ["vulkan", "cpu"] {
        let mut cmd = Command::new(exe);
        cmd.arg(WORKER).arg(models).arg(wav).arg(backend);
        let (status, out) = match crate::process::run(&mut cmd, prompt.as_bytes(), true).await {
            Ok(output) => output,
            Err(_) if backend == "vulkan" => continue,
            Err(e) => return Err(e.into()),
        };
        if status.success() {
            let text = String::from_utf8(out)?;
            ensure!(!text.trim().is_empty(), "No speech detected in the lecture");
            return Ok(text);
        }
    }
    anyhow::bail!("Whisper failed on GPU and CPU. Check available memory and the model cache.")
}

// WhisperState::full calls whisper_full_with_state, which bypasses the
// automatic VAD pass in whisper_full. Compact the padded speech ranges in place.
fn retain_speech(path: &Path, samples: &mut Vec<f32>) -> Result<()> {
    let mut config = WhisperVadContextParams::default();
    config.set_n_threads(1);
    config.set_use_gpu(false);
    let mut detector =
        WhisperVadContext::new(path.to_str().context("Invalid model path")?, config)?;
    let mut vad = WhisperVadParams::default();
    vad.set_min_silence_duration(2500);
    vad.set_speech_pad(400);
    let mut written = 0;
    let mut previous = 0;
    for speech in detector.segments_from_samples(vad, samples)? {
        // VAD timestamps use centiseconds, or 160 samples at 16 kHz.
        let start = ((speech.start * 160.0) as usize).max(previous);
        let end = ((speech.end * 160.0) as usize).min(samples.len());
        if start < end {
            samples.copy_within(start..end, written);
            written += end - start;
            previous = end;
        }
    }
    samples.truncate(written);
    Ok(())
}

pub fn worker() -> Result<()> {
    let mut args = std::env::args_os().skip(2);
    let models = PathBuf::from(args.next().context("Missing models")?);
    let wav = args.next().context("Missing audio")?;
    let gpu = args.next().context("Missing backend")? == "vulkan";
    let prompt = std::io::read_to_string(std::io::stdin())?;
    let mut reader = hound::WavReader::open(wav)?;
    let mut samples: Vec<f32> = reader
        .samples::<i16>()
        .map(|sample| sample.map(|v| v as f32 / 32768.0))
        .collect::<Result<_, _>>()?;
    drop(reader);
    retain_speech(&models.join(VAD), &mut samples)?;
    if samples.is_empty() {
        return Ok(());
    }
    let mut config = WhisperContextParameters::default();
    config.use_gpu(gpu).flash_attn(true);
    let ctx = WhisperContext::new_with_params(models.join(SMALL), config)?;
    let mut state = ctx.create_state()?;
    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    params.set_n_threads(4);
    params.set_language(Some("en"));
    params.set_print_progress(false);
    params.set_print_timestamps(false);
    params.set_print_realtime(false);
    params.set_print_special(false);
    params.set_initial_prompt(&prompt);
    state.full(params, &samples)?;
    for segment in state.as_iter() {
        let text = segment.to_string();
        if !text.trim().is_empty() {
            println!("{}", text.trim());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn cancelling_transcription_reaps_worker_without_retrying() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let exe = tmp.path().join("worker");
        std::fs::write(
            &exe,
            r#"#!/bin/sh
echo "$$ $4" >> "$2/started"
exec sleep 60
"#,
        )
        .unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o700)).unwrap();
        let marker = tmp.path().join("started");
        let dir = tmp.path().to_owned();
        let task =
            tokio::spawn(async move { transcribe_with(&dir, &dir, "fixture", &exe, None).await });
        let started = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let text = std::fs::read_to_string(&marker).unwrap_or_default();
                if text.ends_with("vulkan\n") {
                    break text;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        task.abort();
        assert!(task.await.unwrap_err().is_cancelled());
        let pid = started.split_whitespace().next().unwrap();
        let proc = PathBuf::from(format!("/proc/{pid}"));
        tokio::time::timeout(Duration::from_secs(5), async {
            while proc.exists() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        assert_eq!(std::fs::read_to_string(marker).unwrap(), started);
    }

    #[tokio::test]
    async fn gpu_failure_retries_on_cpu_with_private_prompt() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let exe = tmp.path().join("worker");
        std::fs::write(&exe, "#!/bin/sh\n[ \"$4\" = cpu ] || exit 1\ncat").unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(
            transcribe_with(tmp.path(), tmp.path(), "fixture", &exe, None)
                .await
                .unwrap(),
            "fixture"
        );
    }

    #[test]
    fn prompt_uses_only_relevant_vocabulary() {
        use serde_json::json;
        let lecture = serde_json::from_value(json!({
            "id":"s", "folder_id":"f", "folder_raw_name":"CSC2031", "title":"Permissions",
            "module_code":"CSC2031", "module_name":"Security", "viewer_url":"",
            "has_captions_hint":false
        }))
        .unwrap();
        let note = |code: &str, word: &str| {
            json!({
                "id":"n", "title":"Lecture", "module_id":"m", "module_code":code,
                "module_name":"Security", "generated_at":"", "glossary_terms":[word, word]
            })
        };
        let library = serde_json::from_value(json!({
            "modules":[], "notes":[note("CSC2031","RBAC"), note("CSC2032","Heap")]
        }))
        .unwrap();
        assert_eq!(
            vocabulary(&lecture, &library),
            "Security, Permissions, RBAC"
        );
    }

    #[tokio::test]
    #[ignore = "requires scripts/install-whisper and a 16 kHz mono lecture WAV"]
    async fn real_cli_transcription() -> Result<()> {
        let wav = PathBuf::from(
            std::env::var_os("LECTURERIGHT_TEST_WAV").context("Set LECTURERIGHT_TEST_WAV")?,
        );
        let models = prepare_models().await?;
        let cli = dirs::data_local_dir()
            .unwrap()
            .join("lectureright/bin/whisper-cli");
        let text = run_cli(&cli, &models, &wav, "Computer Science").await?;
        assert!(!text.contains("-->"));
        assert!(text.split_whitespace().count() > 10);
        Ok(())
    }

    #[tokio::test]
    #[ignore = "downloads and verifies the real model files"]
    async fn cache_models() -> Result<()> {
        let models = prepare_models().await?;
        assert!(models.join(SMALL).is_file());
        assert!(models.join(VAD).is_file());
        Ok(())
    }
}
