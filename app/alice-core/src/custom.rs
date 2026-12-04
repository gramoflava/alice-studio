use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Current schema version for `custom/studio.toml`.
/// Bump this when changing keys or layout so `alice-studio doctor` can guide users through upgrades.
pub const CURRENT_CUSTOM_SCHEMA: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LintConfig {
    pub min_words: Option<usize>,
    pub max_words: Option<usize>,
    pub max_em_dashes: usize,
    pub max_semicolons: usize,
    pub max_watch_per_1k: f64,
    pub max_still_count: usize,
    pub min_repeat_count: usize,
    pub max_chain_words: usize,
    pub max_chain_commas: usize,
    pub min_rhythm_cv: f64,
    pub check_title_echo: bool,
    pub extra_stop_words: Vec<String>,
    pub banned_phrases: Vec<String>,
}

impl Default for LintConfig {
    fn default() -> Self {
        Self {
            min_words: None,
            max_words: None,
            max_em_dashes: 6,
            max_semicolons: 4,
            max_watch_per_1k: 6.0,
            max_still_count: 8,
            min_repeat_count: 7,
            max_chain_words: 35,
            max_chain_commas: 4,
            min_rhythm_cv: 0.30,
            check_title_echo: true,
            extra_stop_words: Vec::new(),
            banned_phrases: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CheshireConfig {
    /// Allowed file extensions for chapter prose passed to Cheshire.
    pub prose_extensions: Vec<String>,
    /// Additional filenames/substrings blocked by Cheshire's context firewall.
    pub extra_blocked_names: Vec<String>,
    /// Optional short focus directive appended to Cheshire's instructions.
    pub extra_focus: String,
}

impl Default for CheshireConfig {
    fn default() -> Self {
        Self {
            prose_extensions: vec!["md".into(), "txt".into()],
            extra_blocked_names: Vec::new(),
            extra_focus: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomToml {
    pub schema_version: u32,
    pub lint: LintConfig,
    pub cheshire: CheshireConfig,
}

impl Default for CustomToml {
    fn default() -> Self {
        Self {
            schema_version: CURRENT_CUSTOM_SCHEMA,
            lint: LintConfig::default(),
            cheshire: CheshireConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct CustomLayer {
    pub dir: PathBuf,
    pub exists: bool,
    pub toml: CustomToml,
    pub unknown_keys: Vec<String>,
    pub craft_extra: Option<String>,
    pub custom_voices: Vec<PathBuf>,
}

impl CustomLayer {
    pub fn load(workspace_root: &Path) -> Result<Self> {
        let dir = workspace_root.join("custom");
        if !dir.is_dir() {
            return Ok(Self {
                dir,
                exists: false,
                toml: CustomToml::default(),
                unknown_keys: Vec::new(),
                craft_extra: None,
                custom_voices: Vec::new(),
            });
        }

        let toml_path = dir.join("studio.toml");
        let mut unknown_keys = Vec::new();
        let parsed_toml = if toml_path.is_file() {
            let raw = fs::read_to_string(&toml_path)
                .with_context(|| format!("failed to read {}", toml_path.display()))?;
            if let Ok(val) = raw.parse::<toml::Value>() {
                collect_unknown_keys(&val, &mut unknown_keys);
            }
            toml::from_str::<CustomToml>(&raw)
                .with_context(|| format!("failed to parse {}", toml_path.display()))?
        } else {
            CustomToml::default()
        };

        let craft_path = dir.join("craft.md");
        let craft_extra = if craft_path.is_file() {
            let s = fs::read_to_string(&craft_path)?;
            let trimmed = s.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        } else {
            None
        };

        let mut custom_voices = Vec::new();
        let voices_dir = dir.join("voices");
        if voices_dir.is_dir() {
            for e in fs::read_dir(&voices_dir)? {
                let e = e?;
                let p = e.path();
                if p.is_file() && p.extension().and_then(|x| x.to_str()) == Some("md") {
                    custom_voices.push(p);
                }
            }
            custom_voices.sort();
        }

        Ok(Self {
            dir,
            exists: true,
            toml: parsed_toml,
            unknown_keys,
            craft_extra,
            custom_voices,
        })
    }

    /// Loads optional user override text for a crew role (`custom/crew/<role>.md`),
    /// plus `cheshire.extra_focus` if role == "cheshire".
    pub fn crew_addition(&self, role_slug: &str) -> Option<String> {
        let mut parts = Vec::new();
        let p = self.dir.join("crew").join(format!("{role_slug}.md"));
        if p.is_file() {
            if let Ok(raw) = fs::read_to_string(&p) {
                let t = raw.trim();
                if !t.is_empty() {
                    parts.push(t.to_string());
                }
            }
        }
        if role_slug == "cheshire" && !self.toml.cheshire.extra_focus.trim().is_empty() {
            parts.push(self.toml.cheshire.extra_focus.trim().to_string());
        }
        if parts.is_empty() {
            None
        } else {
            Some(parts.join("\n\n"))
        }
    }
}

fn collect_unknown_keys(val: &toml::Value, out: &mut Vec<String>) {
    let Some(tbl) = val.as_table() else { return };
    let top_allowed: HashSet<&str> = ["schema_version", "lint", "cheshire"].into_iter().collect();
    let lint_allowed: HashSet<&str> = [
        "min_words",
        "max_words",
        "max_em_dashes",
        "max_semicolons",
        "max_watch_per_1k",
        "max_still_count",
        "min_repeat_count",
        "max_chain_words",
        "max_chain_commas",
        "min_rhythm_cv",
        "check_title_echo",
        "extra_stop_words",
        "banned_phrases",
    ]
    .into_iter()
    .collect();
    let cheshire_allowed: HashSet<&str> = [
        "prose_extensions",
        "extra_blocked_names",
        "extra_focus",
    ]
    .into_iter()
    .collect();

    for (k, v) in tbl {
        if !top_allowed.contains(k.as_str()) {
            out.push(k.clone());
            continue;
        }
        if k == "lint" {
            if let Some(lt) = v.as_table() {
                for lk in lt.keys() {
                    if !lint_allowed.contains(lk.as_str()) {
                        out.push(format!("lint.{lk}"));
                    }
                }
            }
        }
        if k == "cheshire" {
            if let Some(ct) = v.as_table() {
                for ck in ct.keys() {
                    if !cheshire_allowed.contains(ck.as_str()) {
                        out.push(format!("cheshire.{ck}"));
                    }
                }
            }
        }
    }
}

/// Scaffolds `custom/` with commented starter templates without ever overwriting existing user files.
pub fn init_custom(workspace_root: &Path) -> Result<Vec<PathBuf>> {
    let base = workspace_root.join("custom");
    fs::create_dir_all(base.join("crew"))?;
    fs::create_dir_all(base.join("voices"))?;

    let mut created = Vec::new();

    let files: Vec<(PathBuf, &str)> = vec![
        (
            base.join("studio.toml"),
            r#"# Alice Studio — User Customizations (never overwritten by alice-studio updates)
# Run `alice-studio doctor` after updating alice-studio to check compatibility.

schema_version = 1

[lint]
# Uncomment any static check you want to tune:
# min_words = 1800
# max_words = 3200
max_em_dashes = 6
max_semicolons = 4
max_watch_per_1k = 6.0
max_still_count = 8
min_repeat_count = 7
max_chain_words = 35
max_chain_commas = 4
min_rhythm_cv = 0.30
check_title_echo = true

# Words ignored by content-word repetition warnings (e.g. main character names):
extra_stop_words = []

# Custom clichés or phrases you want flagged as warnings:
banned_phrases = []

[cheshire]
# File extensions Cheshire treats as chapter prose:
prose_extensions = ["md", "txt"]

# Extra filenames/substrings blocked from Cheshire's unbiased cold-read:
extra_blocked_names = []

# Optional short note appended to Cheshire's cold-read instructions:
extra_focus = ""
"#,
        ),
        (
            base.join("craft.md"),
            r#"# Custom Craft Rules (optional)

# Rules written here are appended beneath `studio/craft.md` for Alice.
# Example:
# - Prefer British English spelling.
# - Keep chapters under 2,500 words with at most two scene breaks.
"#,
        ),
        (
            base.join("crew").join("cheshire.md"),
            r#"# Custom Cheshire Rules (optional)

# Instructions written here are appended to `studio/crew/cheshire.md`.
# Use this to tell Cheshire what to pay extra attention to in your books
# (e.g. "flag any scene where dialogue turns expository", "check that every
# chapter ends on a physical action rather than interior reflection").
"#,
        ),
        (
            base.join("voices").join("example-voice.md"),
            r#"# Voice: Example Custom Voice

Add as many `.md` voice packs as you want in `custom/voices/`.
Alice discovers them automatically alongside `studio/voices/`.

- **POV & tense:** Close third, past tense.
- **Rhythm:** Dry, economical sentences; longer lines only when tension peaks.
- **Dialogue:** Subtext-heavy, minimal dialogue tags.
- **Does:** Anchors emotion in small physical habits and weather.
- **Never:** Explains jokes, stacks three adjectives, or summarizes themes.
"#,
        ),
    ];

    for (path, content) in files {
        if !path.exists() {
            fs::write(&path, content)?;
            created.push(path);
        }
    }

    Ok(created)
}

#[derive(Debug, Clone)]
pub struct DoctorCheck {
    pub level: &'static str, // "OK" | "WARN" | "ACTION"
    pub title: String,
    pub detail: String,
}

/// Inspects workspace + `custom/` compatibility and returns actionable upgrade guidance.
pub fn run_doctor(workspace_root: &Path) -> Vec<DoctorCheck> {
    let mut checks = Vec::new();

    if workspace_root.join("AGENTS.md").is_file() && workspace_root.join("studio").is_dir() {
        checks.push(DoctorCheck {
            level: "OK",
            title: "Studio base".into(),
            detail: format!("Found AGENTS.md + studio/ at {}", workspace_root.display()),
        });
    } else {
        checks.push(DoctorCheck {
            level: "ACTION",
            title: "Studio base missing".into(),
            detail: "Expected AGENTS.md and studio/ in workspace root.".into(),
        });
    }

    match CustomLayer::load(workspace_root) {
        Err(e) => {
            checks.push(DoctorCheck {
                level: "ACTION",
                title: "custom/studio.toml parse error".into(),
                detail: format!("{e}. Fix syntax or regenerate with `alice-studio init-custom`."),
            });
        }
        Ok(layer) => {
            if !layer.exists {
                checks.push(DoctorCheck {
                    level: "OK",
                    title: "User customizations".into(),
                    detail: "No custom/ folder yet (using stock studio/ defaults). Run `alice-studio init-custom` to create one.".into(),
                });
                return checks;
            }

            if layer.toml.schema_version < CURRENT_CUSTOM_SCHEMA {
                checks.push(DoctorCheck {
                    level: "ACTION",
                    title: format!(
                        "custom/studio.toml schema v{} is behind current v{}",
                        layer.toml.schema_version, CURRENT_CUSTOM_SCHEMA
                    ),
                    detail: "Review any warnings below, update keys if needed, and bump `schema_version` in custom/studio.toml.".into(),
                });
            } else if layer.toml.schema_version > CURRENT_CUSTOM_SCHEMA {
                checks.push(DoctorCheck {
                    level: "WARN",
                    title: format!(
                        "custom/studio.toml schema v{} is newer than this binary (v{})",
                        layer.toml.schema_version, CURRENT_CUSTOM_SCHEMA
                    ),
                    detail: "Rebuild `alice-studio` (`cd app && cargo build --release`) so it understands newer custom keys.".into(),
                });
            } else {
                checks.push(DoctorCheck {
                    level: "OK",
                    title: format!("custom/studio.toml schema v{}", layer.toml.schema_version),
                    detail: "Up to date with this version of alice-studio.".into(),
                });
            }

            if !layer.unknown_keys.is_empty() {
                checks.push(DoctorCheck {
                    level: "WARN",
                    title: "Unrecognized keys in custom/studio.toml".into(),
                    detail: format!(
                        "Ignored keys: {}. These may be typos or renamed in a newer alice-studio release.",
                        layer.unknown_keys.join(", ")
                    ),
                });
            }

            // Validate custom/crew/ filenames against known roles in studio/crew/
            let crew_dir = layer.dir.join("crew");
            if crew_dir.is_dir() {
                let valid_roles: HashSet<String> = fs::read_dir(workspace_root.join("studio").join("crew"))
                    .ok()
                    .map(|rd| {
                        rd.filter_map(|e| e.ok())
                            .filter_map(|e| e.path().file_name().map(|n| n.to_string_lossy().to_string()))
                            .collect()
                    })
                    .unwrap_or_default();
                if let Ok(rd) = fs::read_dir(&crew_dir) {
                    for e in rd.filter_map(|x| x.ok()) {
                        let name = e.file_name().to_string_lossy().to_string();
                        if name.starts_with('.') {
                            continue;
                        }
                        if !valid_roles.contains(&name) {
                            let mut expected: Vec<_> = valid_roles.iter().cloned().collect();
                            expected.sort();
                            checks.push(DoctorCheck {
                                level: "WARN",
                                title: format!("Unused file custom/crew/{name}"),
                                detail: format!(
                                    "Does not match any active crew role in studio/crew/ ({}). Rename or remove it.",
                                    expected.join(", ")
                                ),
                            });
                        } else {
                            checks.push(DoctorCheck {
                                level: "OK",
                                title: format!("Custom crew overlay: custom/crew/{name}"),
                                detail: "Active (appended to stock role instructions).".into(),
                            });
                        }
                    }
                }
            }

            if layer.craft_extra.is_some() {
                checks.push(DoctorCheck {
                    level: "OK",
                    title: "Custom craft rules: custom/craft.md".into(),
                    detail: "Active (appended to studio/craft.md).".into(),
                });
            }

            if !layer.custom_voices.is_empty() {
                let names: Vec<String> = layer
                    .custom_voices
                    .iter()
                    .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
                    .collect();
                checks.push(DoctorCheck {
                    level: "OK",
                    title: format!("Custom voices ({})", names.len()),
                    detail: names.join(", "),
                });
            }
        }
    }

    checks
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn init_custom_is_idempotent_and_doctor_passes() {
        let tmp = TempDir::new().unwrap();
        fs::write(tmp.path().join("AGENTS.md"), "# Agents").unwrap();
        fs::create_dir_all(tmp.path().join("studio/crew")).unwrap();
        fs::write(tmp.path().join("studio/crew/cheshire.md"), "# Cheshire").unwrap();

        let created = init_custom(tmp.path()).unwrap();
        assert_eq!(created.len(), 4);
        // Second call must never overwrite existing files
        let second = init_custom(tmp.path()).unwrap();
        assert!(second.is_empty());

        let checks = run_doctor(tmp.path());
        assert!(checks.iter().all(|c| c.level == "OK"), "checks: {checks:?}");
    }

    #[test]
    fn doctor_flags_unknown_keys_and_stale_crew_files() {
        let tmp = TempDir::new().unwrap();
        fs::write(tmp.path().join("AGENTS.md"), "# Agents").unwrap();
        fs::create_dir_all(tmp.path().join("studio/crew")).unwrap();
        fs::write(tmp.path().join("studio/crew/cheshire.md"), "# Cheshire").unwrap();
        fs::create_dir_all(tmp.path().join("custom/crew")).unwrap();
        fs::write(
            tmp.path().join("custom/studio.toml"),
            "schema_version = 1\n[lint]\nmax_em_dashes = 3\nobsolete_flag = true\n",
        )
        .unwrap();
        fs::write(tmp.path().join("custom/crew/hatter.md"), "# Old role").unwrap();

        let checks = run_doctor(tmp.path());
        assert!(checks.iter().any(|c| c.level == "WARN" && c.detail.contains("lint.obsolete_flag")));
        assert!(checks.iter().any(|c| c.level == "WARN" && c.title.contains("hatter.md")));
    }
}
