//! Agent and model pickers used by the Settings modal.

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, InteractiveElement, IntoElement,
    ParentElement, Render, ScrollHandle, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder as _, px,
};
use lectureright_core::{
    agents::{LocalAgent, available_models, installed_agents, resolve_binary},
    storage::AppSettings,
};
use ui::{ActiveTheme as _, Button, Icon, Input, SonoraTextExt as _, Text, TextInputState};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Picker {
    Agent,
    Model,
}

pub struct AgentSettings {
    installed: Vec<LocalAgent>,
    selected: LocalAgent,
    model: Entity<TextInputState>,
    models: Vec<String>,
    loading: bool,
    catalog_available: bool,
    revision: u64,
    open: Option<Picker>,
    filter: String,
    highlighted: Option<usize>,
    agent_focus: FocusHandle,
    agent_scroll: ScrollHandle,
    model_scroll: ScrollHandle,
}

impl AgentSettings {
    pub fn new(settings: &AppSettings, cx: &mut Context<Self>) -> Self {
        Self {
            installed: vec![],
            selected: LocalAgent {
                kind: settings.agent,
                binary: settings.agent_binary.clone(),
            },
            model: cx.new(|cx| {
                TextInputState::new("CLI default (or enter model ID)", cx)
                    .tab_stop()
                    .with_value(settings.agent_model.clone())
            }),
            models: vec![],
            loading: false,
            catalog_available: false,
            revision: 0,
            open: None,
            filter: String::new(),
            highlighted: None,
            agent_focus: cx.focus_handle().tab_stop(true),
            agent_scroll: ScrollHandle::new(),
            model_scroll: ScrollHandle::new(),
        }
    }

    pub fn reset(&mut self, settings: &AppSettings, cx: &mut Context<Self>) {
        self.selected = LocalAgent {
            kind: settings.agent,
            binary: settings.agent_binary.clone(),
        };
        self.model.update(cx, |input, cx| {
            input.set_value(settings.agent_model.clone(), cx)
        });
        self.open = None;
        self.filter.clear();
        self.refresh(cx);
    }

    pub fn save(&self, settings: &mut AppSettings, cx: &App) {
        settings.agent = self.selected.kind;
        settings.agent_binary = self.selected.binary.clone();
        settings.agent_model = self.model.read(cx).value().trim().to_owned();
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.installed = installed_agents();
        if let Some(binary) = resolve_binary(&self.selected.binary) {
            self.selected.binary = binary;
            if !self.installed.contains(&self.selected) {
                self.installed.push(self.selected.clone());
            }
        }
        self.load_models(cx);
    }

    fn load_models(&mut self, cx: &mut Context<Self>) {
        self.revision += 1;
        self.models.clear();
        self.catalog_available = false;
        self.loading = resolve_binary(&self.selected.binary).is_some();
        self.highlighted = None;
        cx.notify();
        if !self.loading {
            return;
        }
        let revision = self.revision;
        let agent = self.selected.clone();
        let result = state::runtime::spawn_tokio(async move { available_models(&agent).await });
        cx.spawn(async move |this, cx| {
            let models = result.await.ok().flatten();
            let _ = this.update(cx, |this, cx| {
                if this.revision == revision {
                    this.loading = false;
                    this.catalog_available = models.is_some();
                    this.models = models.unwrap_or_default();
                    this.highlighted = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn select_agent(&mut self, agent: LocalAgent, cx: &mut Context<Self>) {
        self.open = None;
        if self.selected != agent {
            self.selected = agent;
            self.filter.clear();
            self.model.update(cx, |input, cx| input.clear(cx));
            self.load_models(cx);
        }
        cx.notify();
    }

    fn select_model(&mut self, model: String, cx: &mut Context<Self>) {
        self.model
            .update(cx, |input, cx| input.set_value(model, cx));
        self.open = None;
        self.filter.clear();
        self.highlighted = None;
        cx.notify();
    }

    fn model_choices(&self) -> Vec<String> {
        let filter = self.filter.to_lowercase();
        std::iter::once(String::new())
            .chain(self.models.iter().cloned())
            .filter(|value| {
                let label = if value.is_empty() {
                    "CLI default"
                } else {
                    value
                };
                label.to_lowercase().contains(&filter)
            })
            .collect()
    }

    fn toggle(&mut self, picker: Picker, cx: &mut Context<Self>) {
        self.open = if self.open == Some(picker) {
            None
        } else {
            Some(picker)
        };
        self.filter.clear();
        self.highlighted = None;
        cx.notify();
    }

    fn navigate(&mut self, picker: Picker, down: bool, cx: &mut Context<Self>) {
        if self.open != Some(picker) {
            self.open = Some(picker);
            self.filter.clear();
            self.highlighted = None;
        }
        let count = match picker {
            Picker::Agent => self.installed.len(),
            Picker::Model => self.model_choices().len(),
        };
        if count > 0 {
            self.highlighted = Some(match self.highlighted {
                Some(index) if down => (index + 1) % count,
                Some(index) => (index + count - 1) % count,
                None if down => 0,
                None => count - 1,
            });
        }
        if let Some(index) = self.highlighted {
            match picker {
                Picker::Agent => &self.agent_scroll,
                Picker::Model => &self.model_scroll,
            }
            .scroll_to_item(index);
        }
        cx.notify();
    }
}

impl Render for AgentSettings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let agent_open = self.open == Some(Picker::Agent);
        let model_open = self.open == Some(Picker::Model);
        let installed = self.installed.contains(&self.selected);
        let current_model = self.model.read(cx).value().to_owned();
        let picker = cx.entity();
        let model_change = picker.clone();
        let model_submit = picker.clone();
        let model_focus = self.model.read(cx).focus_handle().clone();

        let mut agent_list = div()
            .id("agent-options")
            .role(gpui::accesskit::Role::ListBox)
            .flex()
            .flex_col()
            .max_h(px(180.))
            .overflow_y_scroll()
            .track_scroll(&self.agent_scroll)
            .p(px(4.))
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.secondary);
        for (index, agent) in self.installed.iter().cloned().enumerate() {
            let selected = agent == self.selected;
            let highlighted = self.highlighted == Some(index);
            agent_list = agent_list.child(
                div()
                    .id(("agent-option", index))
                    .role(gpui::accesskit::Role::ListBoxOption)
                    .aria_selected(selected)
                    .flex_none()
                    .px(px(8.))
                    .py(px(6.))
                    .rounded(theme.radius)
                    .cursor_pointer()
                    .hover(|d| d.bg(theme.secondary_hover))
                    .when(highlighted, |d| d.bg(theme.secondary_hover))
                    .child(format!(
                        "{} ({}){}",
                        agent.kind.label(),
                        agent.kind.command(),
                        if selected { "  ✓" } else { "" }
                    ))
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.select_agent(agent.clone(), cx)),
                    ),
            );
        }
        if self.installed.is_empty() {
            agent_list = agent_list.child(
                div()
                    .p(px(8.))
                    .text_color(theme.muted_foreground)
                    .child("No supported CLI agents found"),
            );
        }

        let mut model_list = div()
            .id("model-options")
            .role(gpui::accesskit::Role::ListBox)
            .flex()
            .flex_col()
            .max_h(px(180.))
            .overflow_y_scroll()
            .track_scroll(&self.model_scroll)
            .p(px(4.))
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.secondary);
        let choices = self.model_choices();
        for (index, model) in choices.iter().cloned().enumerate() {
            let selected = model == current_model;
            model_list = model_list.child(
                div()
                    .id(("model-option", index))
                    .role(gpui::accesskit::Role::ListBoxOption)
                    .aria_selected(selected)
                    .flex_none()
                    .px(px(8.))
                    .py(px(6.))
                    .rounded(theme.radius)
                    .cursor_pointer()
                    .hover(|d| d.bg(theme.secondary_hover))
                    .when(self.highlighted == Some(index), |d| {
                        d.bg(theme.secondary_hover)
                    })
                    .child(if model.is_empty() {
                        "CLI default".to_owned()
                    } else {
                        model.clone()
                    })
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.select_model(model.clone(), cx)),
                    ),
            );
        }
        if choices.is_empty() {
            model_list = model_list.child(
                div()
                    .p(px(8.))
                    .text_color(theme.muted_foreground)
                    .child("No matching listed models. Press Enter to use this ID."),
            );
        }
        let catalog_status = if self.loading {
            "Loading models…"
        } else if !installed {
            "Install the selected agent or choose an installed one."
        } else if !self.catalog_available {
            "Model list unavailable. Enter a model ID or use the CLI default."
        } else if self.selected.kind == lectureright_core::agents::AgentKind::Codex {
            "Choose a model or model:effort (e.g. gpt-6.2-sol:medium)."
        } else {
            "Choose a listed model or enter a custom ID."
        };

        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_step(Text::Small, theme.font_size)
                            .text_color(theme.muted_foreground)
                            .child("Local CLI Agent"),
                    )
                    .child(
                        Button::new("refresh-agents")
                            .ghost()
                            .small()
                            .icon(Icon::Refresh)
                            .label("Rescan")
                            .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
                    ),
            )
            .child(
                div()
                    .id("agent-combo")
                    .role(gpui::accesskit::Role::ComboBox)
                    .aria_label("Local CLI Agent")
                    .aria_expanded(agent_open)
                    .track_focus(&self.agent_focus)
                    .flex()
                    .items_center()
                    .justify_between()
                    .h(theme.metrics.field)
                    .px(px(12.))
                    .rounded(theme.radius)
                    .border_1()
                    .border_color(theme.border)
                    .bg(theme.secondary)
                    .cursor_pointer()
                    .hover(|d| d.bg(theme.secondary_hover))
                    .child(format!(
                        "{} ({}){}",
                        self.selected.kind.label(),
                        self.selected.kind.command(),
                        if installed { "" } else { " — unavailable" }
                    ))
                    .child(Icon::ChevronDown.glyph())
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.agent_focus.focus(window, cx);
                        this.toggle(Picker::Agent, cx);
                    }))
                    .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, cx| {
                        match event.keystroke.key.as_str() {
                            "up" | "down" => {
                                this.navigate(Picker::Agent, event.keystroke.key == "down", cx)
                            }
                            "enter" | "space" => {
                                if this.open == Some(Picker::Agent)
                                    && let Some(agent) = this
                                        .highlighted
                                        .and_then(|i| this.installed.get(i))
                                        .cloned()
                                {
                                    this.select_agent(agent, cx);
                                } else {
                                    this.toggle(Picker::Agent, cx);
                                }
                            }
                            "escape" if this.open == Some(Picker::Agent) => {
                                this.open = None;
                                cx.notify();
                            }
                            _ => return,
                        }
                        cx.stop_propagation();
                    })),
            )
            .when(agent_open, |d| d.child(agent_list))
            .child(
                div()
                    .pt(px(4.))
                    .text_step(Text::Small, theme.font_size)
                    .text_color(theme.muted_foreground)
                    .child("Model"),
            )
            .child(
                div()
                    .id("model-combo")
                    .role(gpui::accesskit::Role::EditableComboBox)
                    .aria_label("Model")
                    .aria_expanded(model_open)
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        Input::new("set-model", &self.model)
                            .flex_1()
                            .min_w_0()
                            .on_change(move |value, _, cx| {
                                model_change.update(cx, |this, cx| {
                                    if value != current_model {
                                        this.open = Some(Picker::Model);
                                        this.filter = value.to_owned();
                                        this.highlighted = None;
                                        this.model_scroll.set_offset(gpui::point(px(0.), px(0.)));
                                        cx.notify();
                                    }
                                });
                            })
                            .on_submit(move |value, _, cx| {
                                model_submit.update(cx, |this, cx| {
                                    let selected = if this.open == Some(Picker::Model) {
                                        this.highlighted
                                            .and_then(|i| this.model_choices().get(i).cloned())
                                    } else {
                                        None
                                    };
                                    this.select_model(
                                        selected.unwrap_or_else(|| value.trim().to_owned()),
                                        cx,
                                    );
                                });
                            }),
                    )
                    .child(
                        Button::new("model-combo-open")
                            .secondary()
                            .icon(Icon::ChevronDown)
                            .aria_label_text("Show models")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                model_focus.focus(window, cx);
                                this.toggle(Picker::Model, cx);
                            })),
                    )
                    .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, cx| {
                        match event.keystroke.key.as_str() {
                            "up" | "down" => {
                                this.navigate(Picker::Model, event.keystroke.key == "down", cx)
                            }
                            "escape" if this.open == Some(Picker::Model) => {
                                this.open = None;
                                cx.notify();
                            }
                            _ => return,
                        }
                        cx.stop_propagation();
                    })),
            )
            .when(model_open, |d| d.child(model_list))
            .child(
                div()
                    .text_step(Text::Small, theme.font_size)
                    .text_color(theme.muted_foreground)
                    .child(catalog_status),
            )
    }
}
