use super::*;
use lectureright_core::panopto::{DEFAULT_PANOPTO_HOST, PanoptoError};

const PAGE_SIZE: u32 = 150;
type Page = (Vec<RecapLecture>, Vec<RecapFolder>);

pub(super) enum Login {
    Stored(PanoptoSession),
    Paste(PanoptoSession),
    Helper(String),
}

impl Login {
    fn host(&self) -> &str {
        match self {
            Self::Stored(s) | Self::Paste(s) => &s.host,
            Self::Helper(host) => host,
        }
    }
}

fn parse_helper(stdout: &[u8], expected: &str) -> Result<PanoptoSession, String> {
    let parsed: HelperAuthOutput =
        serde_json::from_slice(stdout).map_err(|_| "Invalid response from sign-in helper.")?;
    if canonical_host(&parsed.host)? != expected {
        return Err("Sign-in helper returned a different tenant.".into());
    }
    Ok(PanoptoSession {
        host: expected.into(),
        cookie_header: parsed.cookie_header,
        cookies: parsed.cookies,
        captured_at: chrono::Utc::now().to_rfc3339(),
    })
}

async fn helper(host: String) -> Result<PanoptoSession, String> {
    let output = tokio::time::timeout(
        Duration::from_secs(330),
        Command::new(resolve_auth_helper_binary())
            .args(["--host", &host])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .output(),
    )
    .await
    .map_err(|_| "Sign-in timed out.")?
    .map_err(
        |_| "Could not start lectureright-auth. Build both executables or paste a session cookie.",
    )?;
    if !output.status.success() {
        return Err("Sign-in window closed or timed out.".into());
    }
    parse_helper(&output.stdout, &host)
}

async fn fetch(session: PanoptoSession, page: u32) -> Result<Page, PanoptoError> {
    PanoptoClient::new(session)?
        .list_lectures(None, None, page, PAGE_SIZE)
        .await
}

impl AppState {
    pub(super) fn invalidate_account(&mut self) {
        self.account_epoch += 1;
        self.pending_login = None;
        self.session = None;
        self.auth = AuthStatus::SignedOut;
        self.recap_lectures.clear();
        self.recap_folders.clear();
        self.recap_search.clear();
        self.recap_folder_filter = None;
        self.recap_sort = LectureSort::Newest;
        self.recap_loading = false;
        self.recap_error = None;
        self.next_page = None;
        self.diagnostic_text = None;
        self.diagnostic_epoch += 1;
        if self
            .generation
            .as_ref()
            .is_some_and(|job| job.session_id.is_some())
        {
            self.stop_job();
        }
    }

    pub(super) fn clear_disk_session(&mut self, cx: &mut Context<Self>) {
        if self.storage.clear_session().is_err() {
            self.push_toast(
                "Signed out in memory only",
                Some("Credentials may remain in session.json and could return on restart. Check storage permissions and remove the file.".into()),
                ToastKind::Error,
                cx,
            );
        }
    }

    pub fn sign_out(&mut self, cx: &mut Context<Self>) {
        self.invalidate_account();
        self.modal = ActiveModal::None;
        self.clear_disk_session(cx);
        self.push_toast(
            "ReCap disconnected",
            Some("Your saved notes remain available offline.".into()),
            ToastKind::Info,
            cx,
        );
    }

    pub fn sign_in_with_webview(&mut self, cx: &mut Context<Self>) {
        self.request_login(Login::Helper(self.settings.panopto_host.clone()), cx);
    }

    pub fn connect_with_cookie(&mut self, host: String, header: String, cx: &mut Context<Self>) {
        self.request_login(
            Login::Paste(PanoptoSession::from_cookie_header(host, header)),
            cx,
        );
    }

    pub(super) fn request_login(&mut self, login: Login, cx: &mut Context<Self>) {
        let host = match canonical_host(login.host()) {
            Ok(host) => host,
            Err(msg) => {
                self.push_toast("Invalid ReCap host", Some(msg.into()), ToastKind::Error, cx);
                return;
            }
        };
        self.pending_login = Some(login);
        if host != DEFAULT_PANOPTO_HOST {
            self.open_modal(ActiveModal::ConfirmHost(host), cx);
        } else {
            self.confirm_login(cx);
        }
    }

    pub fn confirm_login(&mut self, cx: &mut Context<Self>) {
        let Some(login) = self.pending_login.take() else {
            return;
        };
        let Ok(host) = canonical_host(login.host()) else {
            return;
        };
        if host != DEFAULT_PANOPTO_HOST && self.modal != ActiveModal::ConfirmHost(host.clone()) {
            return;
        }
        let stored = matches!(login, Login::Stored(_));
        self.invalidate_account();
        self.modal = ActiveModal::None;
        self.auth = AuthStatus::SigningIn;
        self.recap_loading = true;
        cx.notify();
        let epoch = self.account_epoch;
        let rx = spawn_tokio(async move {
            let mut session = match login {
                Login::Stored(s) | Login::Paste(s) => s,
                Login::Helper(_) => helper(host.clone()).await.map_err(PanoptoError::Parse)?,
            };
            session.host = host;
            let page = fetch(session.clone(), 0).await?;
            Ok::<_, PanoptoError>((session, page))
        });
        cx.spawn(async move |this, cx| {
            let result = rx
                .await
                .unwrap_or_else(|_| Err(PanoptoError::Network("Verification stopped.".into())));
            let _ = this.update(cx, |st, cx| {
                if st.account_epoch != epoch {
                    return;
                }
                st.recap_loading = false;
                st.auth = AuthStatus::SignedOut;
                match result {
                    Ok((session, page)) => st.finish_login(session, page, stored, cx),
                    Err(err) => {
                        if stored && matches!(err, PanoptoError::SessionExpired) {
                            st.clear_disk_session(cx);
                        }
                        let msg = err.to_string();
                        st.recap_error = Some(msg.clone());
                        st.push_toast(
                            "ReCap verification failed",
                            Some(msg),
                            ToastKind::Warning,
                            cx,
                        );
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn finish_login(
        &mut self,
        session: PanoptoSession,
        page: Page,
        stored: bool,
        cx: &mut Context<Self>,
    ) {
        if !stored && self.storage.save_session(&session).is_err() {
            self.push_toast(
                "Could not save the verified session",
                Some("Sign-in stopped. An earlier account may still be stored. Check permissions before retrying.".into()),
                ToastKind::Error,
                cx,
            );
            return;
        }
        if self.settings.panopto_host != session.host {
            self.settings.panopto_host = session.host.clone();
            self.persist_settings(cx);
        }
        self.auth = AuthStatus::SignedIn {
            host: session.host.clone(),
        };
        self.session = Some(session);
        self.accept_page(0, page);
        if !stored {
            self.push_toast("Signed in to Panopto ReCap", None, ToastKind::Success, cx);
        }
    }

    pub fn retry_saved_session(&mut self, cx: &mut Context<Self>) {
        if let Some(session) = self.storage.load_session() {
            self.request_login(Login::Stored(session), cx);
        }
    }

    pub fn refresh_recap(&mut self, cx: &mut Context<Self>) {
        self.request_page(0, cx)
    }
    pub fn load_more(&mut self, cx: &mut Context<Self>) {
        if let Some(page) = self.next_page {
            self.request_page(page, cx);
        }
    }
    fn request_page(&mut self, page: u32, cx: &mut Context<Self>) {
        if self.recap_loading {
            return;
        }
        let Some(session) = self.session.clone() else {
            return;
        };
        self.recap_loading = true;
        self.recap_error = None;
        let epoch = self.account_epoch;
        cx.notify();
        let rx = spawn_tokio(fetch(session, page));
        cx.spawn(async move |this, cx| {
            let result = rx
                .await
                .unwrap_or_else(|_| Err(PanoptoError::Network("Fetch stopped.".into())));
            let _ = this.update(cx, |st, cx| {
                if st.account_epoch != epoch {
                    return;
                }
                st.recap_loading = false;
                match result {
                    Ok(data) => st.accept_page(page, data),
                    Err(err) => {
                        if matches!(err, PanoptoError::SessionExpired) {
                            st.expire_account(cx);
                        }
                        st.recap_error = Some(err.to_string());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn expire_account(&mut self, cx: &mut Context<Self>) {
        self.invalidate_account();
        self.clear_disk_session(cx);
        self.push_toast(
            "ReCap session expired",
            Some("Sign in again to access recordings.".into()),
            ToastKind::Warning,
            cx,
        );
    }

    pub(super) fn accept_page(&mut self, page: u32, (lectures, folders): Page) {
        if page == 0 {
            self.recap_lectures.clear();
            self.recap_folders.clear();
        }
        let mut seen: HashSet<_> = self.recap_lectures.iter().map(|l| l.id.clone()).collect();
        let old = seen.len();
        self.recap_lectures
            .extend(lectures.into_iter().filter(|l| seen.insert(l.id.clone())));
        self.next_page = if seen.len() > old {
            page.checked_add(1)
        } else {
            None
        };
        let mut ids: HashSet<_> = self.recap_folders.iter().map(|f| f.id.clone()).collect();
        self.recap_folders
            .extend(folders.into_iter().filter(|f| ids.insert(f.id.clone())));
        self.recap_folders
            .sort_by(|a, b| a.display_name.cmp(&b.display_name));
        if self
            .recap_folder_filter
            .as_ref()
            .is_some_and(|id| !ids.contains(id))
        {
            self.recap_folder_filter = None;
        }
    }

    pub fn run_diagnostic(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session.clone() else {
            self.diagnostic_text = Some("Not signed into Panopto ReCap.".into());
            cx.notify();
            return;
        };
        self.diagnostic_epoch += 1;
        let id = self.diagnostic_epoch;
        let rx = spawn_tokio(async move {
            match PanoptoClient::new(session) {
                Ok(client) => client.diagnostic_report().await,
                Err(e) => Err(e),
            }
        });
        cx.spawn(async move |this, cx| {
            if let Ok(report) = rx.await {
                let _ = this.update(cx, |st, cx| {
                    if st.diagnostic_epoch == id {
                        match report {
                            Ok(report) => st.diagnostic_text = Some(report),
                            Err(PanoptoError::SessionExpired) => st.expire_account(cx),
                            Err(err) => st.diagnostic_text = Some(err.to_string()),
                        }
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn helper_must_match_and_never_echo_credentials() {
        let output = br#"{"host":"wrong.test","cookie_header":".ASPXAUTH=hidden"}"#;
        for data in [output.as_slice(), b"hidden"] {
            assert!(
                !parse_helper(data, "right.test")
                    .unwrap_err()
                    .contains("hidden")
            );
        }
    }
}
