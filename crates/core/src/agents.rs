//! Supported local CLI agents and their model catalogs.

use std::{
    env,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::process::Command;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentKind {
    #[default]
    Antigravity,
    Codex,
    Claude,
    Gemini,
    Pi,
    OpenCode,
}

impl AgentKind {
    pub const ALL: [Self; 6] = [
        Self::Antigravity,
        Self::Codex,
        Self::Claude,
        Self::Gemini,
        Self::Pi,
        Self::OpenCode,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Antigravity => "Antigravity",
            Self::Codex => "Codex",
            Self::Claude => "Claude Code",
            Self::Gemini => "Gemini CLI",
            Self::Pi => "Pi",
            Self::OpenCode => "OpenCode",
        }
    }

    pub fn command(self) -> &'static str {
        match self {
            Self::Antigravity => "agy",
            Self::Codex => "codex",
            Self::Claude => "claude",
            Self::Gemini => "gemini",
            Self::Pi => "pi",
            Self::OpenCode => "opencode",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalAgent {
    pub kind: AgentKind,
    pub binary: String,
}

fn executable(path: &Path) -> bool {
    path.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// Resolve executable files without executing them or starting a login shell.
/// Desktop launches can have a narrower PATH than an interactive terminal.
pub fn resolve_binary(binary: &str) -> Option<String> {
    let path = Path::new(binary);
    if path.components().count() > 1 || path.is_absolute() {
        return executable(path)
            .then(|| std::path::absolute(path).ok())
            .flatten()
            .and_then(|path| path.into_os_string().into_string().ok());
    }
    let mut dirs: Vec<PathBuf> = env::var_os("PATH")
        .map(|p| env::split_paths(&p).collect())
        .unwrap_or_default();
    if let Some(home) = dirs::home_dir() {
        dirs.extend(
            [
                ".local/bin",
                ".cargo/bin",
                ".bun/bin",
                ".opencode/bin",
                ".local/share/mise/shims",
            ]
            .map(|dir| home.join(dir)),
        );
    }
    dirs.extend([PathBuf::from("/usr/local/bin"), PathBuf::from("/usr/bin")]);
    dirs.into_iter()
        .map(|dir| dir.join(binary))
        .find(|path| executable(path))
        .and_then(|path| std::path::absolute(path).ok())
        .and_then(|path| path.into_os_string().into_string().ok())
}

pub fn installed_agents() -> Vec<LocalAgent> {
    AgentKind::ALL
        .into_iter()
        .filter_map(|kind| {
            Some(LocalAgent {
                kind,
                binary: resolve_binary(kind.command())?,
            })
        })
        .collect()
}

/// Model listing is best-effort and uses the selected CLI's existing account.
/// Claude's documented aliases are available even without a catalog command.
pub async fn available_models(agent: &LocalAgent) -> Option<Vec<String>> {
    let mut models = if agent.kind == AgentKind::Claude {
        vec![
            "sonnet".into(),
            "opus".into(),
            "haiku".into(),
            "fable".into(),
        ]
    } else {
        match query_models(agent).await {
            Some(models) if !models.is_empty() => models,
            _ if agent.kind == AgentKind::Codex => {
                // Older Codex versions lack `debug models` but maintain a model cache.
                let home = env::var_os("CODEX_HOME")
                    .map(PathBuf::from)
                    .or_else(|| dirs::home_dir().map(|p| p.join(".codex")))?;
                let bytes = tokio::fs::read(home.join("models_cache.json")).await.ok()?;
                parse_models(AgentKind::Codex, &bytes)?
            }
            _ => return None,
        }
    };
    models.sort_unstable();
    models.dedup();
    (!models.is_empty()).then_some(models)
}

async fn query_models(agent: &LocalAgent) -> Option<Vec<String>> {
    let mut cmd = Command::new(&agent.binary);
    cmd.current_dir(env::temp_dir()).env("NO_COLOR", "1");
    match agent.kind {
        AgentKind::Antigravity | AgentKind::OpenCode => {
            cmd.arg("models");
        }
        AgentKind::Codex => {
            cmd.args(["debug", "models"]);
        }
        AgentKind::Gemini => {
            cmd.args(["models", "--output-format", "json"]);
        }
        AgentKind::Pi => {
            cmd.args([
                "--offline",
                "--no-extensions",
                "--no-skills",
                "--list-models",
            ]);
        }
        AgentKind::Claude => return None,
    }
    let (status, out) = tokio::time::timeout(
        Duration::from_secs(12),
        crate::process::run(&mut cmd, &[], true),
    )
    .await
    .ok()?
    .ok()?;
    if !status.success() {
        return None;
    }
    parse_models(agent.kind, &out)
}

// Codex accepts reasoning effort independently of the model slug. Use `model:effort`
// for catalog entries and also understand the GPT `model-effort` shorthand.
pub(crate) fn codex_model_and_effort(selection: &str) -> (&str, Option<&str>) {
    let parts = selection.rsplit_once(':').or_else(|| {
        selection
            .starts_with("gpt-")
            .then(|| selection.rsplit_once('-'))
            .flatten()
    });
    match parts {
        Some((model, effort)) if !model.is_empty() && is_codex_effort(effort) => {
            (model, Some(effort))
        }
        _ => (selection, None),
    }
}

fn is_codex_effort(effort: &str) -> bool {
    matches!(
        effort,
        "none" | "minimal" | "low" | "medium" | "high" | "xhigh" | "max" | "ultra" | "persistent"
    )
}

fn parse_models(kind: AgentKind, out: &[u8]) -> Option<Vec<String>> {
    let out = std::str::from_utf8(out).ok()?;
    if kind == AgentKind::Codex {
        let value: Value = serde_json::from_str(out).ok()?;
        let mut choices = Vec::new();
        for model in value["models"]
            .as_array()?
            .iter()
            .filter(|m| m["visibility"] == "list")
        {
            let Some(slug) = model["slug"].as_str() else {
                continue;
            };
            choices.push(slug.to_owned());
            for effort in model["supported_reasoning_levels"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|level| level["effort"].as_str())
                .filter(|level| is_codex_effort(level))
            {
                choices.push(format!("{slug}:{effort}"));
            }
        }
        return Some(choices);
    }
    if kind == AgentKind::Gemini {
        let value: Value = serde_json::from_str(out).ok()?;
        return Some(
            value
                .as_array()?
                .iter()
                .filter_map(|m| {
                    m["modelId"]
                        .as_str()
                        .or_else(|| m["id"].as_str())
                        .map(str::to_owned)
                })
                .collect(),
        );
    }
    Some(
        out.lines()
            .filter_map(|line| match kind {
                AgentKind::Antigravity => line.split_once('\t').map(|(id, _)| id.to_owned()),
                AgentKind::Pi => {
                    let fields: Vec<_> = line.split_whitespace().collect();
                    (fields.len() >= 6
                        && fields[0] != "provider"
                        && matches!(fields[4], "yes" | "no")
                        && matches!(fields[5], "yes" | "no"))
                    .then(|| format!("{}/{}", fields[0], fields[1]))
                }
                AgentKind::OpenCode => {
                    let id = line.trim();
                    (id.contains('/') && !id.contains(char::is_whitespace)).then(|| id.to_owned())
                }
                _ => None,
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_ids_match_cli_catalogs() {
        assert_eq!(parse_models(AgentKind::Codex, br#"{"models":[{"slug":"chosen","visibility":"list","supported_reasoning_levels":[{"effort":"medium"},{"effort":"high"}]},{"slug":"hidden","visibility":"hide"}]}"#).unwrap(), ["chosen", "chosen:medium", "chosen:high"]);
        assert_eq!(
            parse_models(
                AgentKind::Antigravity,
                b"Fetching available models...\nmodel-high\tModel High\n"
            )
            .unwrap(),
            ["model-high"]
        );
        assert_eq!(parse_models(AgentKind::Pi, b"provider model context max-out thinking images\nollama custom:latest 8K 4K yes no\n").unwrap(), ["ollama/custom:latest"]);
        assert_eq!(
            parse_models(
                AgentKind::Gemini,
                br#"[{"modelId":"auto"},{"id":"gemini-pro"}]"#
            )
            .unwrap(),
            ["auto", "gemini-pro"]
        );
        assert_eq!(
            parse_models(AgentKind::OpenCode, b"provider/model\ninvalid\n").unwrap(),
            ["provider/model"]
        );
    }

    #[test]
    fn codex_model_effort_is_separated_from_model_id() {
        assert_eq!(
            codex_model_and_effort("gpt-6.2-sol-medium"),
            ("gpt-6.2-sol", Some("medium"))
        );
        assert_eq!(
            codex_model_and_effort("gpt-6.2-sol:xhigh"),
            ("gpt-6.2-sol", Some("xhigh"))
        );
        assert_eq!(codex_model_and_effort("gpt-6.2-sol"), ("gpt-6.2-sol", None));
        assert_eq!(
            codex_model_and_effort("custom-medium"),
            ("custom-medium", None)
        );
        assert_eq!(
            codex_model_and_effort("custom:medium"),
            ("custom", Some("medium"))
        );
    }

    #[test]
    fn discovery_requires_executable_files() {
        let dir = tempfile::tempdir().unwrap();
        let binary = dir.path().join("agent");
        std::fs::write(&binary, "fixture").unwrap();
        assert!(resolve_binary(binary.to_str().unwrap()).is_none());
        std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(
            resolve_binary(binary.to_str().unwrap()).unwrap(),
            binary.to_str().unwrap()
        );
        assert!(resolve_binary(dir.path().to_str().unwrap()).is_none());
    }

    #[test]
    fn old_agy_settings_preserve_agent_and_model() {
        use crate::storage::AppSettings;
        let mut old = serde_json::to_value(AppSettings::default()).unwrap();
        let fields = old.as_object_mut().unwrap();
        fields.remove("agent");
        fields.remove("agent_binary");
        fields.remove("agent_model");
        fields.insert("agy_binary".into(), "/custom/agy".into());
        fields.insert("agy_model".into(), "custom-model".into());
        let mut settings: AppSettings = serde_json::from_value(old).unwrap();
        assert_eq!(settings.agent, AgentKind::Antigravity);
        assert_eq!(settings.agent_binary, "/custom/agy");
        assert_eq!(settings.agent_model, "custom-model");
        settings.agent = AgentKind::Pi;
        settings.agent_binary = "pi".into();
        settings.agent_model = "provider/model".into();
        let saved: AppSettings =
            serde_json::from_value(serde_json::to_value(&settings).unwrap()).unwrap();
        assert_eq!(settings, saved);
    }
}
