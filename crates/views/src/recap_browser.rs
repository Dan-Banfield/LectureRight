//! Panopto ReCap Lecture Browser workspace:
//! Newcastle University SSO onboarding, searchable/filterable lecture Cards,
//! and one-click "Generate Notes" with live progress.

use gpui::{
    App, Entity, FontWeight, IntoElement, ParentElement, SharedString, Styled, div,
    prelude::FluentBuilder as _, px, relative,
};
use state::{ActiveModal, AppState, AuthStatus, LectureSort};
use ui::{
    ActiveTheme as _, Badge, Button, Card, Icon, Input, Scrollbar, Scroller, SonoraTextExt as _,
    TabBar, Text, TextInputState,
};

pub fn render_recap_browser(
    app_state: &Entity<AppState>,
    search_input: &Entity<TextInputState>,
    browser_scroll: &Scrollbar,
    cx: &App,
) -> impl IntoElement {
    let theme = cx.theme().clone();
    let st = app_state.read(cx);

    let auth = st.auth.clone();
    let host = st
        .session
        .as_ref()
        .map(|s| s.host.clone())
        .unwrap_or_else(|| st.settings.panopto_host.clone());
    let model = if st.settings.agent_model.is_empty() {
        st.settings.agent.label().to_owned()
    } else {
        format!(
            "{} · {}",
            st.settings.agent.label(),
            st.settings.agent_model
        )
    };
    let loading = st.recap_loading;
    let error = st.recap_error.clone();
    let folders = st.recap_folders.clone();
    let folder_filter = st.recap_folder_filter.clone();
    let sort = st.recap_sort;
    let lectures = st.filtered_recap_lectures();
    let library = st.library.clone();
    let generation_banner = st.generation.as_ref().map(|g| {
        (
            g.title.clone(),
            g.module_name.clone(),
            g.stage.label().to_string(),
            g.stage.progress(),
            g.session_id.clone(),
            g.job_id.clone(),
        )
    });

    if matches!(auth, AuthStatus::SignedOut | AuthStatus::SigningIn) {
        let signing_in = matches!(auth, AuthStatus::SigningIn);
        let st_sso = app_state.clone();
        let st_cookie = app_state.clone();
        let retry = app_state.clone();
        let stop = app_state.clone();
        let allow_retry = error.is_some() && !signing_in;

        return div()
            .size_full()
            .bg(theme.background)
            .flex()
            .items_center()
            .justify_center()
            .p(px(28.0))
            .child(
                div()
                    .w(px(520.0))
                    .p(px(28.0))
                    .rounded(theme.modal_radius())
                    .bg(theme.secondary)
                    .border_1()
                    .border_color(theme.border)
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(Badge::text("NEWCASTLE RECAP").tint(theme.status_info))
                                    .child(Badge::text(model)),
                            )
                            .child(
                                div()
                                    .text_step(Text::Title, theme.font_size)
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme.foreground)
                                    .child("Sign in to Panopto ReCap"),
                            )
                            .child(
                                div()
                                    .text_size(Text::Body.size(theme.font_size))
                                    .line_height(relative(1.5))
                                    .text_color(theme.muted_foreground)
                                    .child(format!(
                                        "Connect to {host} to browse your recorded lectures, transcribe lecture audio locally, and distil exam-ready study notes using your selected local CLI agent."
                                    )),
                            ),
                    )
                    .when(allow_retry, |d| {
                        d.child(
                            Button::new("retry-session")
                                .secondary()
                                .label("Retry saved session")
                                .on_click(move |_, _, cx| {
                                    retry.update(cx, |s, cx| s.retry_saved_session(cx))
                                }),
                        )
                    })
                    .when(signing_in || allow_retry, |d| {
                        d.child(
                            Button::new("cancel-session")
                                .ghost()
                                .label("Disconnect and forget session")
                                .on_click(move |_, _, cx| {
                                    stop.update(cx, |s, cx| s.sign_out(cx))
                                }),
                        )
                    })
                    .when_some(error, |d, err| {
                        d.child(
                            div()
                                .p(px(12.0))
                                .rounded(theme.radius)
                                .bg(theme.status_error.opacity(0.10))
                                .border_1()
                                .border_color(theme.status_error.opacity(0.35))
                                .text_step(Text::Small, theme.font_size)
                                .text_color(theme.status_error)
                                .child(err),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(
                                Button::new("onboard-sso")
                                    .primary()
                                    .large()
                                    .icon(Icon::ExternalLink)
                                    .label(if signing_in {
                                        "Checking ReCap sign-in…"
                                    } else {
                                        "Sign in with Newcastle ReCap"
                                    })
                                    .disabled(signing_in)
                                    .w_full()
                                    .on_click(move |_, _, cx| {
                                        st_sso.update(cx, |s, cx| s.sign_in_with_webview(cx));
                                    }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .gap(px(8.0))
                                    .child(
                                        Button::new("onboard-cookie")
                                            .outline()
                                            .icon(Icon::Key)
                                            .label("Paste Session Cookie")
                                            .flex_1()
                                            .on_click(move |_, _, cx| {
                                                st_cookie.update(cx, |s, cx| {
                                                    s.open_modal(ActiveModal::PasteCookie, cx);
                                                });
                                            }),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .text_step(Text::Tiny, theme.font_size)
                            .text_color(theme.muted_foreground)
                            .child("Cookies are stored privately on this device and sent to your ReCap host."),
                    ),
            );
    }

    // Authenticated ReCap Browser
    let st_refresh = app_state.clone();
    let st_sort = app_state.clone();
    let st_search = app_state.clone();
    let st_cancel = app_state.clone();
    let st_signout = app_state.clone();

    let mut folder_labels: Vec<SharedString> = vec![SharedString::from("All Modules")];
    let mut folder_ids: Vec<Option<String>> = vec![None];
    for f in folders.iter().take(8) {
        let short = f
            .module_code
            .clone()
            .unwrap_or_else(|| f.display_name.clone());
        folder_labels.push(SharedString::from(short));
        folder_ids.push(Some(f.id.clone()));
    }
    // Keep the selected overflow folder represented in the segmented control.
    if let Some(selected) = folders
        .iter()
        .skip(8)
        .find(|f| Some(&f.id) == folder_filter.as_ref())
    {
        folder_labels.pop();
        folder_ids.pop();
        folder_labels.push(SharedString::from(
            selected
                .module_code
                .clone()
                .unwrap_or_else(|| selected.display_name.clone()),
        ));
        folder_ids.push(Some(selected.id.clone()));
    }
    let chosen_tab = folder_ids
        .iter()
        .position(|id| id == &folder_filter)
        .unwrap_or(0);
    let st_filter = app_state.clone();
    let overflow = app_state.clone();
    let overflow_title = folders
        .iter()
        .skip(8)
        .find(|f| Some(&f.id) == folder_filter.as_ref())
        .map(|f| f.display_name.clone())
        .unwrap_or_else(|| "More modules…".into());

    let mut list_col = div()
        .w_full()
        .max_w(px(960.0))
        .mx_auto()
        .px(px(28.0))
        .py(px(24.0))
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .text_step(Text::Title, theme.font_size)
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.foreground)
                        .child("Panopto ReCap Lectures"),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            Button::new("recap-refresh")
                                .secondary()
                                .small()
                                .icon(Icon::Refresh)
                                .label("Refresh")
                                .disabled(loading)
                                .on_click(move |_, _, cx| {
                                    st_refresh.update(cx, |s, cx| s.refresh_recap(cx));
                                }),
                        )
                        .child(
                            Button::new("recap-sort")
                                .outline()
                                .small()
                                .label(match sort {
                                    LectureSort::Newest => "Sort: Newest",
                                    LectureSort::Title => "Sort: Title",
                                })
                                .on_click(move |_, _, cx| {
                                    st_sort.update(cx, |s, cx| {
                                        let next = match s.recap_sort {
                                            LectureSort::Newest => LectureSort::Title,
                                            LectureSort::Title => LectureSort::Newest,
                                        };
                                        s.set_recap_sort(next, cx);
                                    });
                                }),
                        )
                        .child(
                            Button::new("recap-signout")
                                .ghost()
                                .small()
                                .icon(Icon::LogOut)
                                .aria_label_text("Sign out of ReCap")
                                .on_click(move |_, _, cx| {
                                    st_signout.update(cx, |s, cx| s.sign_out(cx));
                                }),
                        ),
                ),
        )
        .when_some(
            generation_banner.clone(),
            |d, (title, module, stage, prog, _, job_id)| {
                d.child(
                    div()
                        .w_full()
                        .p(px(14.0))
                        .rounded(theme.radius)
                        .bg(theme.table_active)
                        .border_1()
                        .border_color(theme.table_active_border)
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .gap(px(12.0))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .child(
                                            div()
                                                .text_step(Text::Label, theme.font_size)
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(theme.foreground)
                                                .child(format!("{stage} — {title}")),
                                        )
                                        .child(
                                            div()
                                                .text_step(Text::Small, theme.font_size)
                                                .text_color(theme.muted_foreground)
                                                .child(module),
                                        ),
                                )
                                .child(
                                    Button::new("gen-cancel")
                                        .outline()
                                        .small()
                                        .label("Cancel")
                                        .on_click(move |_, _, cx| {
                                            st_cancel.update(cx, |s, cx| {
                                                s.cancel_generation(&job_id, cx)
                                            });
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .w_full()
                                .h(px(4.0))
                                .rounded(px(999.0))
                                .bg(theme.muted)
                                .overflow_hidden()
                                .child(
                                    div()
                                        .h_full()
                                        .w(relative(prog))
                                        .rounded(px(999.0))
                                        .bg(theme.progress_bar),
                                ),
                        ),
                )
            },
        )
        .when_some(error, |d, err| {
            d.child(
                div()
                    .p(px(12.0))
                    .rounded(theme.radius)
                    .bg(theme.status_error.opacity(0.10))
                    .border_1()
                    .border_color(theme.status_error.opacity(0.35))
                    .text_step(Text::Small, theme.font_size)
                    .text_color(theme.status_error)
                    .child(err),
            )
        })
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    Input::new("recap-search-input", search_input)
                        .icon(Icon::Search)
                        .on_change(move |val, _, cx| {
                            let q = val.to_string();
                            st_search.update(cx, |s, cx| s.set_recap_search(q, cx));
                        }),
                )
                .when(folders.len() > 8, |d| {
                    d.child(
                        Button::new("overflow-modules")
                            .outline()
                            .small()
                            .label(overflow_title)
                            .on_click(move |_, _, cx| {
                                overflow.update(cx, |s, cx| s.open_modal(ActiveModal::Folders, cx))
                            }),
                    )
                })
                .when(folder_labels.len() > 1, |d| {
                    let ids_clone = folder_ids.clone();
                    d.child(TabBar::segmented(
                        "recap-module-tabs",
                        folder_labels,
                        chosen_tab,
                        move |idx, _, cx| {
                            let target = ids_clone.get(idx).cloned().flatten();
                            st_filter.update(cx, |s, cx| s.set_recap_folder_filter(target, cx));
                        },
                    ))
                }),
        );

    if loading && lectures.is_empty() {
        for i in 0..6 {
            list_col = list_col.child(Card::skeleton(
                SharedString::from(format!("lec-skel-{i}")),
                cx,
            ));
        }
    } else if lectures.is_empty() {
        list_col = list_col.child(
            div()
                .p(px(28.0))
                .rounded(theme.radius)
                .bg(theme.secondary)
                .border_1()
                .border_color(theme.border)
                .flex()
                .flex_col()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .text_step(Text::Heading, theme.font_size)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.foreground)
                        .child("No lectures matched"),
                )
                .child(
                    div()
                        .text_step(Text::Small, theme.font_size)
                        .text_color(theme.muted_foreground)
                        .child("Try clearing your search filter or clicking Refresh."),
                ),
        );
    } else {
        let active_gen_session = generation_banner.as_ref().and_then(|g| g.4.clone());
        let any_generating = generation_banner.is_some();

        for lec in lectures {
            let existing = library.find_note_by_session(&host, &lec.id).cloned();
            let progress = lectureright_core::storage::session_key(&host, &lec.id);
            let is_this_gen = active_gen_session.as_deref() == Some(lec.id.as_str());
            let mut meta_parts = Vec::new();
            if let Some(date) = &lec.start_time {
                meta_parts.push(date.clone());
            }
            if let Some(secs) = lec.duration_seconds {
                let mins = (secs / 60).max(1);
                meta_parts.push(format!("{mins} min"));
            }

            let trailing: gpui::AnyElement = if let Some(saved) = existing {
                let st_open = app_state.clone();
                let note_id = saved.id.clone();
                let st_regen = app_state.clone();
                let lec_regen = lec.clone();
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(Badge::text("Notes Ready").tint(theme.status_success))
                    .child(
                        Button::new(SharedString::from(format!("open-{}", lec.id)))
                            .secondary()
                            .small()
                            .label("Open Notes")
                            .on_click(move |_, _, cx| {
                                st_open.update(cx, |s, cx| s.open_note(&note_id, cx));
                            }),
                    )
                    .child(
                        Button::new(SharedString::from(format!("regen-{}", lec.id)))
                            .ghost()
                            .small()
                            .icon(Icon::Refresh)
                            .disabled(any_generating)
                            .aria_label_text("Regenerate notes")
                            .on_click(move |_, _, cx| {
                                st_regen.update(cx, |s, cx| {
                                    s.generate_notes_for_lecture(lec_regen.clone(), cx);
                                });
                            }),
                    )
                    .into_any_element()
            } else {
                let st_gen = app_state.clone();
                let lec_clone = lec.clone();
                Button::new(SharedString::from(format!("gen-{}", lec.id)))
                    .primary()
                    .small()
                    .icon(Icon::Sparkles)
                    .label(if is_this_gen {
                        "Generating…"
                    } else {
                        "Generate Notes"
                    })
                    .disabled(any_generating)
                    .on_click(move |_, _, cx| {
                        st_gen.update(cx, |s, cx| {
                            s.generate_notes_for_lecture(lec_clone.clone(), cx);
                        });
                    })
                    .into_any_element()
            };

            list_col = list_col.child(
                Card::new(SharedString::from(format!("lec-{}", lec.id)), lec.title)
                    .when(library.completed.contains(&progress), |card| {
                        card.bg(theme.status_success.opacity(0.12))
                            .border_color(theme.status_success.opacity(0.35))
                    })
                    .meta(meta_parts.join(" · "))
                    .trailing(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(crate::completion_button(app_state, progress, cx))
                            .child(trailing),
                    ),
            );
        }
    }

    if st.next_page.is_some() {
        let more = app_state.clone();
        list_col = list_col.child(
            Button::new("load-more")
                .secondary()
                .label(if loading {
                    "Loading…"
                } else {
                    "Load more lectures"
                })
                .disabled(loading)
                .on_click(move |_, _, cx| more.update(cx, |s, cx| s.load_more(cx))),
        );
    }
    list_col = list_col.child(div().h(px(40.0)));

    div().size_full().bg(theme.background).child(
        Scroller::new("recap-browser-scroller", browser_scroll)
            .always_bounce(true)
            .child(list_col),
    )
}
