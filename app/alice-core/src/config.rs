use anyhow::{Context, Result};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

use crate::llm::LlmClient;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Persona {
    Alice,
    Writer,
    Cheshire,
    Caterpillar,
    WhiteRabbit,
    Seven,
}

impl Persona {
    pub const ALL: [Persona; 6] = [
        Persona::Alice,
        Persona::Writer,
        Persona::Cheshire,
        Persona::Caterpillar,
        Persona::WhiteRabbit,
        Persona::Seven,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            Persona::Alice => "alice",
            Persona::Writer => "writer",
            Persona::Cheshire => "cheshire",
            Persona::Caterpillar => "caterpillar",
            Persona::WhiteRabbit => "white-rabbit",
            Persona::Seven => "seven",
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            Persona::Alice => "Alice",
            Persona::Writer => "Writer",
            Persona::Cheshire => "Cheshire",
            Persona::Caterpillar => "Caterpillar",
            Persona::WhiteRabbit => "White Rabbit",
            Persona::Seven => "Seven",
        }
    }

    pub fn role_label(&self) -> &'static str {
        match self {
            Persona::Alice => "director & studio lead",
            Persona::Writer => "prose novelist",
            Persona::Cheshire => "cold-reader",
            Persona::Caterpillar => "continuity",
            Persona::WhiteRabbit => "fact scout",
            Persona::Seven => "image prompts",
        }
    }

    pub fn default_temperature(&self) -> f32 {
        match self {
            Persona::Alice => 0.65,
            Persona::Writer => 0.85,
            Persona::Cheshire => 0.35,
            Persona::Caterpillar => 0.15,
            Persona::WhiteRabbit => 0.2,
            Persona::Seven => 0.65,
        }
    }

    pub fn default_max_tokens(&self) -> u32 {
        match self {
            Persona::Alice => 8192,
            Persona::Writer => 8192,
            Persona::Cheshire => 2048,
            Persona::Caterpillar => 3072,
            Persona::WhiteRabbit => 1536,
            Persona::Seven => 1536,
        }
    }

    pub fn from_role(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "alice" | "director" => Some(Persona::Alice),
            "writer" | "novelist" | "ghostwriter" | "scribe" => Some(Persona::Writer),
            "cheshire" => Some(Persona::Cheshire),
            "caterpillar" => Some(Persona::Caterpillar),
            "white-rabbit" | "white_rabbit" | "whiterabbit" => Some(Persona::WhiteRabbit),
            "seven" | "painter" | "illustrator" => Some(Persona::Seven),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GatewayConfig {
    pub name: String,
    pub endpoint: String,
    #[serde(default)]
    pub api_key: String,
}

impl GatewayConfig {
    pub fn normalized_endpoint(&self) -> String {
        self.endpoint.trim().trim_end_matches('/').to_string()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersonaConfig {
    #[serde(default)]
    pub gateway: String,
    pub model: String,
    #[serde(default)]
    pub temperature: Option<f32>,
    #[serde(default)]
    pub context_window: Option<usize>,
    #[serde(default = "default_max_tokens")]
    pub max_tokens: u32,
}

fn default_max_tokens() -> u32 {
    4096
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersonasConfig {
    pub alice: PersonaConfig,
    #[serde(default)]
    pub writer: Option<PersonaConfig>,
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
pub struct SevenStylePreset {
    pub id: String,
    pub name: String,
    pub preprompt: String,
    #[serde(default)]
    pub swatch: String,
}

pub fn default_seven_styles() -> Vec<SevenStylePreset> {
    vec![
        SevenStylePreset {
            id: "editorial-pencil".into(),
            name: "Editorial pencil sketch".into(),
            preprompt: "Editorial graphite and charcoal pencil sketch on warm off-white cotton paper, expressive architectural hatching, subtle amber watercolor wash accent, literary bookplate illustration style, no text or watermarks.".into(),
            swatch: "linear-gradient(135deg, #e7e2d8 0%, #9b9589 60%, #d49b54 100%)".into(),
        },
        SevenStylePreset {
            id: "watercolor".into(),
            name: "Watercolor".into(),
            preprompt: "Loose atmospheric watercolor and ink-line illustration, wet-on-wet washes of slate indigo, sea-green, and rust ochre, visible cold-press paper grain, luminous rim light, delicate hand-drawn linework, no text.".into(),
            swatch: "linear-gradient(135deg, #4f7cac 0%, #90b4ce 50%, #d9825b 100%)".into(),
        },
        SevenStylePreset {
            id: "risograph".into(),
            name: "Risograph print".into(),
            preprompt: "Two-color risograph print on warm cream stock, deep teal and vermilion halftone grain, mid-century literary bookplate composition, crisp geometric shadows, no text.".into(),
            swatch: "linear-gradient(135deg, #16697a 0%, #db504a 100%)".into(),
        },
        SevenStylePreset {
            id: "cinematic-35mm".into(),
            name: "Cinematic 35mm still".into(),
            preprompt: "Anamorphic 35mm film still, muted tungsten practical lighting, subtle halation and fine Kodak Vision3 grain, lived-in practical set design, shallow depth of field, no text.".into(),
            swatch: "linear-gradient(135deg, #1f2421 0%, #495867 55%, #e09f3e 100%)".into(),
        },
    ]
}

pub fn default_canvas_orientation() -> String {
    "flow-horizontal".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    /// Legacy single-endpoint fields kept for backward-compat migration on load.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub endpoint: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub api_key: String,
    #[serde(default)]
    pub gateways: Vec<GatewayConfig>,
    #[serde(default = "default_context_window")]
    pub context_window: usize,
    #[serde(default = "default_compact_ratio")]
    pub compact_ratio: f32,
    #[serde(default = "default_show_samples")]
    pub show_samples: bool,
    /// `"flow-horizontal"` (Flow/Time horizontal, Location/Character vertical swimlanes)
    /// or `"flow-vertical"` (Flow/Time vertical, Location/Character horizontal swimlanes).
    #[serde(default = "default_canvas_orientation")]
    pub canvas_orientation: String,
    #[serde(default = "default_seven_styles")]
    pub seven_styles: Vec<SevenStylePreset>,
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

    pub fn normalize(&mut self) {
        if self.gateways.is_empty() && !self.endpoint.trim().is_empty() {
            self.gateways.push(GatewayConfig {
                name: "local".to_string(),
                endpoint: self.endpoint.trim().trim_end_matches('/').to_string(),
                api_key: self.api_key.clone(),
            });
        }
        for g in &mut self.gateways {
            g.name = g.name.trim().to_string();
            g.endpoint = g.normalized_endpoint();
        }
        self.gateways
            .retain(|g| !g.name.is_empty() && !g.endpoint.is_empty());

        let default_gw = self.default_gateway_name();
        let fill_gw = |p: &mut PersonaConfig| {
            if p.gateway.trim().is_empty() {
                p.gateway = default_gw.clone();
            }
        };
        fill_gw(&mut self.personas.alice);
        if let Some(w) = &mut self.personas.writer {
            fill_gw(w);
        }
        fill_gw(&mut self.personas.cheshire);
        fill_gw(&mut self.personas.caterpillar);
        fill_gw(&mut self.personas.white_rabbit);
        if let Some(s) = &mut self.personas.seven {
            fill_gw(s);
        }
        if self.seven_styles.is_empty() {
            self.seven_styles = default_seven_styles();
        }
        if self.canvas_orientation != "flow-horizontal" && self.canvas_orientation != "flow-vertical" {
            self.canvas_orientation = default_canvas_orientation();
        }
    }

    pub fn load() -> Result<Option<Self>> {
        let path = Self::config_path()?;
        if !path.exists() {
            return Ok(None);
        }
        let raw = fs::read_to_string(&path)
            .with_context(|| format!("failed to read config at {}", path.display()))?;
        let mut cfg: Config = toml::from_str(&raw)
            .with_context(|| format!("failed to parse config at {}", path.display()))?;
        cfg.normalize();
        Ok(Some(cfg))
    }

    pub fn save(&self) -> Result<PathBuf> {
        let mut to_save = self.clone();
        to_save.normalize();
        if !to_save.gateways.is_empty() {
            to_save.endpoint.clear();
            to_save.api_key.clear();
        }
        let path = Self::config_path()?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let serialized = toml::to_string_pretty(&to_save)?;
        fs::write(&path, serialized)?;
        Ok(path)
    }

    pub fn default_gateway_name(&self) -> String {
        self.gateways
            .first()
            .map(|g| g.name.clone())
            .unwrap_or_else(|| "local".to_string())
    }

    pub fn find_gateway(&self, name: &str) -> Option<&GatewayConfig> {
        let target = name.trim();
        if target.is_empty() {
            return self.gateways.first();
        }
        self.gateways
            .iter()
            .find(|g| g.name.eq_ignore_ascii_case(target))
            .or_else(|| self.gateways.first())
    }

    pub fn resolve_gateway(&self, name: &str) -> GatewayConfig {
        if let Some(g) = self.find_gateway(name) {
            return g.clone();
        }
        GatewayConfig {
            name: "local".to_string(),
            endpoint: self.endpoint.trim().trim_end_matches('/').to_string(),
            api_key: self.api_key.clone(),
        }
    }

    pub fn persona(&self, p: Persona) -> &PersonaConfig {
        match p {
            Persona::Alice => &self.personas.alice,
            Persona::Writer => self
                .personas
                .writer
                .as_ref()
                .unwrap_or(&self.personas.alice),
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

    pub fn set_persona_model(&mut self, p: Persona, gateway: String, model: String) {
        let fallback = self.personas.alice.clone();
        let slot = match p {
            Persona::Alice => &mut self.personas.alice,
            Persona::Writer => self.personas.writer.get_or_insert(fallback),
            Persona::Cheshire => &mut self.personas.cheshire,
            Persona::Caterpillar => &mut self.personas.caterpillar,
            Persona::WhiteRabbit => &mut self.personas.white_rabbit,
            Persona::Seven => self.personas.seven.get_or_insert(fallback),
        };
        slot.gateway = gateway;
        slot.model = model;
    }

    pub fn find_seven_style(&self, id: &str) -> Option<&SevenStylePreset> {
        self.seven_styles.iter().find(|s| s.id == id)
    }

    pub fn gateway_for(&self, p: Persona) -> GatewayConfig {
        let pcfg = self.persona(p);
        self.resolve_gateway(&pcfg.gateway)
    }

    pub fn client_for(&self, p: Persona) -> LlmClient {
        let gw = self.gateway_for(p);
        LlmClient::new(gw.normalized_endpoint(), gw.api_key)
    }

    pub fn effective_temperature(&self, p: Persona) -> f32 {
        self.persona(p)
            .temperature
            .unwrap_or_else(|| p.default_temperature())
    }

    pub fn effective_context_window(&self, p: Persona) -> usize {
        self.persona(p)
            .context_window
            .filter(|&n| n > 0)
            .unwrap_or(self.context_window)
    }

    pub fn normalized_endpoint(&self) -> String {
        self.resolve_gateway("").normalized_endpoint()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_legacy_single_endpoint_config() {
        let raw = r#"
endpoint = "http://127.0.0.1:1114/v1/"
api_key = "secret"
context_window = 64000
show_samples = true

[personas.alice]
model = "qwen3.8-flash-next"
temperature = 0.7
max_tokens = 8192

[personas.cheshire]
model = "inkling-2-mini"
temperature = 0.35
max_tokens = 2048

[personas.caterpillar]
model = "inkling-2-mini"
temperature = 0.1
max_tokens = 3072

[personas.white-rabbit]
model = "gemma-4-26b-a4b"
temperature = 0.2
max_tokens = 1536
"#;
        let mut cfg: Config = toml::from_str(raw).unwrap();
        cfg.normalize();
        assert_eq!(cfg.gateways.len(), 1);
        assert_eq!(cfg.gateways[0].name, "local");
        assert_eq!(cfg.gateways[0].endpoint, "http://127.0.0.1:1114/v1");
        assert_eq!(cfg.gateways[0].api_key, "secret");
        assert_eq!(cfg.persona(Persona::Writer).model, "qwen3.8-flash-next");
        assert_eq!(cfg.gateway_for(Persona::Alice).name, "local");
        assert_eq!(cfg.effective_context_window(Persona::Alice), 64_000);
    }

    #[test]
    fn resolves_multi_gateway_and_persona_overrides() {
        let raw = r#"
context_window = 64000

[[gateways]]
name = "local"
endpoint = "http://127.0.0.1:1114/v1"
api_key = ""

[[gateways]]
name = "openrouter"
endpoint = "https://openrouter.ai/api/v1"
api_key = "sk-or-test"

[personas.alice]
gateway = "local"
model = "qwen3.8-flash-next"
context_window = 32000

[personas.writer]
gateway = "openrouter"
model = "thedrummer/cydonia-24b"
temperature = 0.95

[personas.cheshire]
gateway = "local"
model = "inkling-2-mini"

[personas.caterpillar]
gateway = "local"
model = "inkling-2-mini"

[personas.white-rabbit]
gateway = "openrouter"
model = "perplexity/sonar"
"#;
        let mut cfg: Config = toml::from_str(raw).unwrap();
        cfg.normalize();
        assert_eq!(cfg.gateway_for(Persona::Alice).name, "local");
        assert_eq!(cfg.gateway_for(Persona::Writer).name, "openrouter");
        assert_eq!(cfg.gateway_for(Persona::Writer).api_key, "sk-or-test");
        assert_eq!(cfg.effective_context_window(Persona::Alice), 32_000);
        assert_eq!(cfg.effective_context_window(Persona::Writer), 64_000);
        assert!((cfg.effective_temperature(Persona::Writer) - 0.95).abs() < 1e-5);
        assert!((cfg.effective_temperature(Persona::Alice) - 0.65).abs() < 1e-5);
    }
}
