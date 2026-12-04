use anyhow::{Context, Result};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Persona {
    Alice,
    Cheshire,
    Caterpillar,
    WhiteRabbit,
    Seven,
}

impl Persona {
    pub fn as_str(&self) -> &'static str {
        match self {
            Persona::Alice => "alice",
            Persona::Cheshire => "cheshire",
            Persona::Caterpillar => "caterpillar",
            Persona::WhiteRabbit => "white-rabbit",
            Persona::Seven => "seven",
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            Persona::Alice => "Alice",
            Persona::Cheshire => "Cheshire",
            Persona::Caterpillar => "Caterpillar",
            Persona::WhiteRabbit => "White Rabbit",
            Persona::Seven => "Seven",
        }
    }

    pub fn from_role(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "alice" => Some(Persona::Alice),
            "cheshire" => Some(Persona::Cheshire),
            "caterpillar" => Some(Persona::Caterpillar),
            "white-rabbit" | "white_rabbit" | "whiterabbit" => Some(Persona::WhiteRabbit),
            "seven" | "painter" | "illustrator" => Some(Persona::Seven),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersonaConfig {
    pub model: String,
    pub temperature: f32,
    pub max_tokens: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersonasConfig {
    pub alice: PersonaConfig,
    pub cheshire: PersonaConfig,
    pub caterpillar: PersonaConfig,
    #[serde(rename = "white-rabbit")]
    pub white_rabbit: PersonaConfig,
    #[serde(default, alias = "painter")]
    pub seven: Option<PersonaConfig>,
}

pub const SAMPLE_BOOKS: &[&str] = &[
    "A Sky Made of Nerves",
    "An Atlas of Absences",
    "Bee",
    "The Quiet Helm",
    "The Salt Clock",
    "The Winter Relay",
];

pub fn is_sample_book(name: &str) -> bool {
    SAMPLE_BOOKS
        .iter()
        .any(|s| s.eq_ignore_ascii_case(name.trim()))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub endpoint: String,
    #[serde(default)]
    pub api_key: String,
    #[serde(default = "default_context_window")]
    pub context_window: usize,
    #[serde(default = "default_compact_ratio")]
    pub compact_ratio: f32,
    #[serde(default = "default_show_samples")]
    pub show_samples: bool,
    pub personas: PersonasConfig,
}

fn default_context_window() -> usize {
    64_000
}

fn default_compact_ratio() -> f32 {
    0.65
}

fn default_show_samples() -> bool {
    true
}

impl Config {
    pub fn config_path() -> Result<PathBuf> {
        let dirs = ProjectDirs::from("info", "gramoflava", "alice-studio")
            .context("could not resolve platform config directory")?;
        Ok(dirs.config_dir().join("config.toml"))
    }

    pub fn sessions_dir() -> Result<PathBuf> {
        let dirs = ProjectDirs::from("info", "gramoflava", "alice-studio")
            .context("could not resolve platform data directory")?;
        Ok(dirs.data_local_dir().join("sessions"))
    }

    pub fn load() -> Result<Option<Self>> {
        let path = Self::config_path()?;
        if !path.exists() {
            return Ok(None);
        }
        let raw = fs::read_to_string(&path)
            .with_context(|| format!("failed to read config at {}", path.display()))?;
        let cfg: Config = toml::from_str(&raw)
            .with_context(|| format!("failed to parse config at {}", path.display()))?;
        Ok(Some(cfg))
    }

    pub fn save(&self) -> Result<PathBuf> {
        let path = Self::config_path()?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let serialized = toml::to_string_pretty(self)?;
        fs::write(&path, serialized)?;
        Ok(path)
    }

    pub fn persona(&self, p: Persona) -> &PersonaConfig {
        match p {
            Persona::Alice => &self.personas.alice,
            Persona::Cheshire => &self.personas.cheshire,
            Persona::Caterpillar => &self.personas.caterpillar,
            Persona::WhiteRabbit => &self.personas.white_rabbit,
            Persona::Seven => self
                .personas
                .seven
                .as_ref()
                .unwrap_or(&self.personas.alice),
        }
    }

    pub fn normalized_endpoint(&self) -> String {
        self.endpoint.trim_end_matches('/').to_string()
    }
}
