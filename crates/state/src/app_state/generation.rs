use super::*;
use lectureright_core::{
    agents::{LocalAgent, resolve_binary},
    panopto::PanoptoError,
    storage::{NoteSummary, SAMPLE_TRANSCRIPT},
};

// Keep one cancellation boundary around the entire pipeline, including setup
// and any retries inside a stage. Drop the work before reporting cancellation.
async fn run_until_cancelled<T>(
    cancelled: oneshot::Receiver<()>,
    work: impl Future<Output = anyhow::Result<T>>,
) -> anyhow::Result<T> {
    tokio::select! {
        biased;
        _ = cancelled => Err(anyhow::anyhow!("Generation cancelled")),
        result = work => result,
    }
}

impl AppState {
    pub fn can_regenerate(&self) -> bool {
        self.active_note.is_some()
            && self
                .active_note_transcript
                .as_deref()
                .is_some_and(|text| !text.trim().is_empty() && text.trim() != SAMPLE_TRANSCRIPT)
    }

    pub fn regenerate_active_note(&mut self, cx: &mut Context<Self>) {
        if !self.can_regenerate() {
            return;
        }
        let Some(note) = &self.active_note else {
            return;
        };
        let Some(target) = self.library.notes.iter().find(|n| n.id == note.id).cloned() else {
            return;
        };
        let request = GenerationRequest {
            lecture_title: note.title.clone(),
            module_code: note.module_code.clone(),
            module_name: note.module_name.clone(),
            lecture_date: note.lecture_date.clone(),
            duration_minutes: note.duration_minutes,
            source: note.source.clone(),
            transcript_text: self.active_note_transcript.clone().unwrap(),
        };
        self.start_job(request, Some(target), None, cx);
    }

    pub fn generate_notes_for_lecture(&mut self, lecture: RecapLecture, cx: &mut Context<Self>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        if !self.recap_lectures.contains(&lecture) {
            return;
        }
        let target = self
            .library
            .find_note_by_session(&session.host, &lecture.id)
            .cloned();
        let vocabulary = transcription::vocabulary(&lecture, &self.library);
        let request = GenerationRequest {
            lecture_title: lecture.title,
            module_name: lecture.module_name,
            module_code: lecture.module_code,
            lecture_date: lecture.start_time,
            duration_minutes: lecture.duration_seconds.map(|s| (s / 60).max(1) as u32),
            source: NoteSource::Panopto {
                host: session.host.clone(),
                session_id: lecture.id.clone(),
                folder_id: Some(lecture.folder_id),
                viewer_url: Some(lecture.viewer_url),
            },
            transcript_text: String::new(),
        };
        self.start_job(request, target, Some((session, lecture.id, vocabulary)), cx);
    }

    fn owns_job(&self, id: &str) -> bool {
        self.generation.as_ref().is_some_and(|job| {
            job.job_id == id && job.account.is_none_or(|epoch| epoch == self.account_epoch)
        })
    }

    fn start_job(
        &mut self,
        mut request: GenerationRequest,
        target: Option<NoteSummary>,
        remote: Option<(PanoptoSession, String, String)>,
        cx: &mut Context<Self>,
    ) {
        if self.generation.is_some() {
            self.push_toast(
                "Generation already in progress",
                Some("Finish or cancel the current lecture first.".into()),
                ToastKind::Warning,
                cx,
            );
            return;
        }
        let Some(binary) = resolve_binary(&self.settings.agent_binary) else {
            self.push_toast(
                "CLI agent unavailable",
                Some(format!(
                    "Install {} or select an installed agent in Settings.",
                    self.settings.agent.label()
                )),
                ToastKind::Error,
                cx,
            );
            return;
        };
        let agent = LocalAgent {
            kind: self.settings.agent,
            binary,
        };
        let model = self.settings.agent_model.clone();
        let (cancel, cancelled) = oneshot::channel();
        let id = uuid::Uuid::new_v4().to_string();
        self.generation = Some(GenerationJob {
            job_id: id.clone(),
            session_id: remote.as_ref().map(|r| r.1.clone()),
            account: remote.as_ref().map(|_| self.account_epoch),
            title: request.lecture_title.clone(),
            module_name: request.module_name.clone(),
            stage: if remote.is_some() {
                GenerationStage::PreparingModels
            } else {
                GenerationStage::GeneratingNotes
            },
            cancel_tx: cancel,
        });
        self.modal = ActiveModal::None;
        cx.notify();
        let (send, mut stages) = tokio::sync::mpsc::unbounded_channel();
        let rx = spawn_tokio(async move {
            let work = async {
                if let Some((session, lecture, vocabulary)) = remote {
                    let models = tokio::time::timeout(
                        Duration::from_secs(1800),
                        transcription::prepare_models(),
                    )
                    .await
                    .map_err(|_| anyhow::anyhow!("Model setup timed out"))??;
                    let _ = send.send(GenerationStage::DownloadingAudio);
                    let audio = PanoptoClient::new(session)?
                        .download_audio(&lecture)
                        .await?;
                    let _ = send.send(GenerationStage::Transcribing);
                    request.transcript_text =
                        transcription::transcribe(&models, audio.path(), &vocabulary).await?;
                    let _ = send.send(GenerationStage::GeneratingNotes);
                }
                let note = generate_with_agent(&agent, &model, &request, None).await?;
                Ok::<_, anyhow::Error>((note, request.transcript_text))
            };
            run_until_cancelled(cancelled, work).await
        });
        cx.spawn(async move |this, cx| {
            while let Some(stage) = stages.recv().await {
                let _ = this.update(cx, |st, cx| {
                    if st.owns_job(&id) {
                        st.generation.as_mut().unwrap().stage = stage;
                        cx.notify();
                    }
                });
            }
            let result = rx
                .await
                .unwrap_or_else(|_| Err(anyhow::anyhow!("Generation task stopped unexpectedly")));
            let _ = this.update(cx, |st, cx| {
                if !st.owns_job(&id) {
                    return;
                }
                // This serialized GPUI update is the non-cancellable commit boundary.
                // No cancel, account change or replacement job can interleave with it.
                st.generation = None;
                match result {
                    Ok((note, text)) => {
                        match st.storage.save_generated(note, &text, target.as_ref()) {
                            Ok((note, index)) => {
                                st.install_index(index, cx);
                                st.active_route = Route::NoteReader(note.id.clone());
                                st.active_section_target = None;
                                st.reader_epoch += 1;
                                st.revealed_answers.clear();
                                st.active_note_transcript = Some(text);
                                let module = note.module_name.clone();
                                st.active_note = Some(note);
                                st.push_toast(
                                    "Study notes ready",
                                    Some(format!("Filed under {module}")),
                                    ToastKind::Success,
                                    cx,
                                );
                            }
                            Err(e) => st.push_toast(
                                "Could not save study notes",
                                Some(e.to_string()),
                                ToastKind::Error,
                                cx,
                            ),
                        }
                    }
                    Err(e)
                        if matches!(
                            e.downcast_ref::<PanoptoError>(),
                            Some(PanoptoError::SessionExpired)
                        ) =>
                    {
                        st.expire_account(cx)
                    }
                    Err(e) => st.push_toast(
                        "Note generation failed",
                        Some(e.to_string()),
                        ToastKind::Error,
                        cx,
                    ),
                }
            });
        })
        .detach();
    }

    pub(super) fn stop_job(&mut self) {
        if let Some(job) = self.generation.take() {
            let _ = job.cancel_tx.send(());
        }
    }
    pub fn cancel_generation(&mut self, job_id: &str, cx: &mut Context<Self>) {
        if self.owns_job(job_id) {
            self.stop_job();
            self.push_toast("Cancelled generation", None, ToastKind::Info, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn cancellation_drops_pending_preparation_before_download() {
        let (cancel, cancelled) = oneshot::channel();
        let (ready, started) = oneshot::channel();
        let (models, preparing) = oneshot::channel::<()>();
        let task = tokio::spawn(run_until_cancelled(cancelled, async move {
            ready.send(()).unwrap();
            preparing.await?;
            panic!("download started after cancellation");
        }));
        started.await.unwrap();
        cancel.send(()).unwrap();
        let result: anyhow::Result<()> = task.await.unwrap();
        assert_eq!(result.unwrap_err().to_string(), "Generation cancelled");
        assert!(models.is_closed());
    }

    #[test]
    fn late_result_has_no_ownership_after_cancellation_or_account_change() {
        let dir = tempfile::tempdir().unwrap();
        let mut st = AppState::new(Storage::at_root(dir.path().into()).unwrap());
        let job = |id: &str| {
            let (cancel_tx, rx) = oneshot::channel();
            (
                GenerationJob {
                    job_id: id.into(),
                    account: Some(0),
                    session_id: Some("s".into()),
                    title: id.into(),
                    module_name: String::new(),
                    stage: GenerationStage::Transcribing,
                    cancel_tx,
                },
                rx,
            )
        };
        let (a, mut cancel_a) = job("A");
        st.generation = Some(a);
        st.stop_job();
        assert_eq!(cancel_a.try_recv(), Ok(()));
        let (b, mut cancel_b) = job("B");
        st.generation = Some(b);
        assert!(!st.owns_job("A"));
        assert!(st.owns_job("B"));
        st.invalidate_account();
        assert!(!st.owns_job("B"));
        assert_eq!(cancel_b.try_recv(), Ok(()));
    }
}
