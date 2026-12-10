use anyhow::{Context, Result};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use crate::tools;

pub const SPACE_FILE: &str = ".alice-space.json";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BookSettings {
    pub writer_gateway: String,
    pub writer_model: String,
    pub default_voice: String,
    pub default_seven_style: String,
    pub target_words: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BibleCharacter {
    pub id: String,
    pub name: String,
    pub color: String,
    pub arc: String,
    pub optional_facts: Vec<String>,
}

impl Default for BibleCharacter {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            color: "#be185d".into(),
            arc: String::new(),
            optional_facts: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BibleArtifact {
    pub id: String,
    pub name: String,
    pub color: String,
    pub start_pct: u8,
    pub end_pct: u8,
    pub note: String,
}

impl Default for BibleArtifact {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            color: "#0f766e".into(),
            start_pct: 5,
            end_pct: 95,
            note: String::new(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BibleMeta {
    pub premise: String,
    pub characters: Vec<BibleCharacter>,
    pub artifacts: Vec<BibleArtifact>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BeatFact {
    pub text: String,
    pub checked: bool,
    pub by: String, // "auto" | "human"
    pub optional: bool,
}

impl Default for BeatFact {
    fn default() -> Self {
        Self {
            text: String::new(),
            checked: true,
            by: "human".into(),
            optional: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BeatSevenCard {
    pub style: String,
    pub prompt: String,
    pub swatch: String,
    pub image_path: String,
}

impl Default for BeatSevenCard {
    fn default() -> Self {
        Self {
            style: "Editorial pencil sketch".into(),
            prompt: String::new(),
            swatch: "linear-gradient(135deg,#3b4252,#7c6f64,#d49b54)".into(),
            image_path: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BeatBlock {
    pub id: String,
    pub title: String,
    pub entities: Vec<String>,
    pub picked: String, // "A" | "B"
    pub var_a: String,
    pub var_b: String,
    pub note: String,
    pub facts: Vec<BeatFact>,
    pub seven: Option<BeatSevenCard>,
}

impl Default for BeatBlock {
    fn default() -> Self {
        Self {
            id: String::new(),
            title: "New Beat".into(),
            entities: Vec::new(),
            picked: "A".into(),
            var_a: String::new(),
            var_b: String::new(),
            note: String::new(),
            facts: Vec::new(),
            seven: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ChapterTake {
    pub id: String,
    pub model: String,
    pub gateway: String,
    pub voice: String,
    pub temperature: f32,
    pub words: usize,
    pub created_at: String,
    pub is_canon: bool,
    pub thinking: String,
    pub prose: String,
}

impl Default for ChapterTake {
    fn default() -> Self {
        Self {
            id: String::new(),
            model: String::new(),
            gateway: String::new(),
            voice: "default".into(),
            temperature: 0.85,
            words: 0,
            created_at: String::new(),
            is_canon: false,
            thinking: String::new(),
            prose: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ChapterSpaceNode {
    pub id: String,
    pub number: u32,
    pub title: String,
    pub rel_path: Option<String>, // None for uncommitted branch/draft node
    pub branch_id: String,
    pub branch_label: String,
    pub parent_id: Option<String>,
    pub location: String,
    pub day_label: String,
    pub time_slot: f32,
    pub primary_char: String,
    pub is_parallel: bool,
    pub entities: Vec<String>,
    pub predraft_version: u32,
    pub beats: Vec<BeatBlock>,
    pub takes: Vec<ChapterTake>,
}

impl Default for ChapterSpaceNode {
    fn default() -> Self {
        Self {
            id: String::new(),
            number: 1,
            title: String::new(),
            rel_path: None,
            branch_id: "main".into(),
            branch_label: "Canon".into(),
            parent_id: None,
            location: "Main Arc".into(),
            day_label: "Day 1".into(),
            time_slot: 0.0,
            primary_char: String::new(),
            is_parallel: false,
            entities: Vec::new(),
            predraft_version: 1,
            beats: Vec::new(),
            takes: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct RoughIdea {
    pub id: String,
    pub chapter_num: u32,
    pub parent_node_id: String,
    pub parent_label: String,
    pub title: String,
    pub status: String, // "rough" | "bouncing" | "ready" | "parked"
    pub notes: String,
    pub alice_feedback: String,
}

impl Default for RoughIdea {
    fn default() -> Self {
        Self {
            id: String::new(),
            chapter_num: 1,
            parent_node_id: String::new(),
            parent_label: "Canon".into(),
            title: "Rough idea".into(),
            status: "rough".into(),
            notes: String::new(),
            alice_feedback: String::new(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct StudioSpace {
    pub book_settings: BookSettings,
    pub bible: BibleMeta,
    pub nodes: Vec<ChapterSpaceNode>,
    pub rough_ideas: Vec<RoughIdea>,
}

const CHAR_PALETTE: &[&str] = &[
    "#be185d", "#0f766e", "#b45309", "#6d28d9", "#1d4ed8", "#c2410c", "#15803d",
];

impl StudioSpace {
    pub fn load_or_init(workspace: &Path, book: &str) -> Result<Self> {
        let rel_dir = format!("Books/{book}");
        let book_dir = tools::resolve_safe_path(workspace, &rel_dir)?;
        let space_path = book_dir.join(SPACE_FILE);

        let mut space = if space_path.is_file() {
            let raw = fs::read_to_string(&space_path)
                .with_context(|| format!("failed reading {}", space_path.display()))?;
            serde_json::from_str::<StudioSpace>(&raw).unwrap_or_default()
        } else {
            StudioSpace::default()
        };

        // Always sync Bible metadata if empty from Bible.md
        if space.bible.premise.is_empty() && space.bible.characters.is_empty() {
            hydrate_bible_from_md(&book_dir.join("Bible.md"), &mut space.bible);
        }
        if space.book_settings.target_words == 0 {
            space.book_settings.target_words = 2200;
        }
        if space.book_settings.default_seven_style.is_empty() {
            space.book_settings.default_seven_style = "editorial-pencil".into();
        }

        // Discover real chapter .md files on disk and ensure each has a node in space.nodes
        let disk_chapters = scan_disk_chapters(&book_dir, book);
        let mut by_path: BTreeMap<String, usize> = BTreeMap::new();
        for (idx, n) in space.nodes.iter().enumerate() {
            if let Some(rp) = &n.rel_path {
                by_path.insert(rp.clone(), idx);
            }
        }

        let default_entities: Vec<String> = space
            .bible
            .characters
            .iter()
            .take(2)
            .map(|c| c.id.clone())
            .collect();
        let default_char = default_entities.first().cloned().unwrap_or_default();

        let mut prev_id: Option<String> = None;
        for (i, dch) in disk_chapters.iter().enumerate() {
            if let Some(&idx) = by_path.get(&dch.rel_path) {
                let node = &mut space.nodes[idx];
                node.number = dch.number;
                node.title = dch.title.clone();
                // Keep Canon take synced with disk file
                if let Some(canon) = node.takes.iter_mut().find(|t| t.is_canon) {
                    canon.prose = dch.content.clone();
                    canon.words = dch.words;
                } else {
                    node.takes.insert(
                        0,
                        ChapterTake {
                            id: format!("{}-canon", node.id),
                            model: "disk".into(),
                            gateway: "canon".into(),
                            voice: "book-default".into(),
                            temperature: 0.85,
                            words: dch.words,
                            created_at: "On disk".into(),
                            is_canon: true,
                            thinking: String::new(),
                            prose: dch.content.clone(),
                        },
                    );
                }
                prev_id = Some(node.id.clone());
            } else {
                let id = format!("ch{}", dch.number);
                let first_para = dch
                    .content
                    .split("\n\n")
                    .find(|p| !p.trim().is_empty() && !p.trim().starts_with('#'))
                    .map(|p| p.trim().chars().take(180).collect::<String>())
                    .unwrap_or_else(|| "Opening beat of this chapter.".into());
                let node = ChapterSpaceNode {
                    id: id.clone(),
                    number: dch.number,
                    title: dch.title.clone(),
                    rel_path: Some(dch.rel_path.clone()),
                    branch_id: "main".into(),
                    branch_label: "Canon".into(),
                    parent_id: prev_id.clone(),
                    location: "Unassigned Location".into(),
                    day_label: format!("Chapter {:02}", dch.number),
                    time_slot: i as f32,
                    primary_char: default_char.clone(),
                    is_parallel: false,
                    entities: default_entities.clone(),
                    predraft_version: 1,
                    beats: vec![BeatBlock {
                        id: format!("{id}-b1"),
                        title: "1. Opening Scene Beat".into(),
                        entities: default_entities.clone(),
                        picked: "A".into(),
                        var_a: first_para,
                        var_b: "Alternate framing or angle for this scene — edit or ask Alice to pitch a second direction.".into(),
                        note: String::new(),
                        facts: Vec::new(),
                        seven: None,
                    }],
                    takes: vec![ChapterTake {
                        id: format!("{id}-canon"),
                        model: "canon-file".into(),
                        gateway: "disk".into(),
                        voice: "book-default".into(),
                        temperature: 0.85,
                        words: dch.words,
                        created_at: "On disk".into(),
                        is_canon: true,
                        thinking: String::new(),
                        prose: dch.content.clone(),
                    }],
                };
                space.nodes.push(node);
                prev_id = Some(id);
            }
        }

        // If a brand new book has zero chapters yet, seed a Chapter 01 planning card so the canvas isn't empty
        if space.nodes.is_empty() {
            space.nodes.push(ChapterSpaceNode {
                id: "ch1".into(),
                number: 1,
                title: "Chapter 01 (Unwritten)".into(),
                rel_path: None,
                branch_id: "main".into(),
                branch_label: "Planning".into(),
                parent_id: None,
                location: "Opening".into(),
                day_label: "Day 1".into(),
                time_slot: 0.0,
                primary_char: default_char,
                is_parallel: false,
                entities: default_entities.clone(),
                predraft_version: 1,
                beats: vec![BeatBlock {
                    id: "ch1-b1".into(),
                    title: "1. Opening Hook".into(),
                    entities: default_entities,
                    picked: "A".into(),
                    var_a: "Sketch your opening image or ask Alice to pitch two Chapter 1 directions.".into(),
                    var_b: "Second direction to compare before compiling.".into(),
                    note: String::new(),
                    facts: Vec::new(),
                    seven: None,
                }],
                takes: Vec::new(),
            });
        }

        Ok(space)
    }

    pub fn save(&self, workspace: &Path, book: &str) -> Result<()> {
        let rel_dir = format!("Books/{book}");
        let book_dir = tools::resolve_safe_path(workspace, &rel_dir)?;
        fs::create_dir_all(&book_dir)?;
        let space_path = book_dir.join(SPACE_FILE);
        let json = serde_json::to_string_pretty(self)?;
        fs::write(&space_path, json)?;
        Ok(())
    }
}

struct DiskChapter {
    number: u32,
    title: String,
    rel_path: String,
    content: String,
    words: usize,
}

fn scan_disk_chapters(book_dir: &Path, book: &str) -> Vec<DiskChapter> {
    let re = Regex::new(r"^(\d+)\s*-\s*(.+)\.md$").unwrap();
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(book_dir) else {
        return out;
    };
    for e in rd.flatten() {
        let p = e.path();
        if !p.is_file() {
            continue;
        }
        let Some(fname) = p.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if let Some(caps) = re.captures(fname) {
            let number: u32 = caps[1].parse().unwrap_or(0);
            let title = caps[2].trim().to_string();
            let content = fs::read_to_string(&p).unwrap_or_default();
            let words = content.split_whitespace().count();
            out.push(DiskChapter {
                number,
                title,
                rel_path: format!("Books/{book}/{fname}"),
                content,
                words,
            });
        }
    }
    out.sort_by_key(|c| c.number);
    out
}

fn hydrate_bible_from_md(bible_path: &Path, meta: &mut BibleMeta) {
    let Ok(raw) = fs::read_to_string(bible_path) else {
        return;
    };
    let mut section = "";
    let mut premise_lines = Vec::new();
    let bold_re = Regex::new(r"^\s*[-*]\s+\*\*([^*]+)\*\*\s*[—–:-]?\s*(.*)$").unwrap();

    for line in raw.lines() {
        let t = line.trim();
        if let Some(h) = t.strip_prefix("## ") {
            let hl = h.to_ascii_lowercase();
            section = if hl.contains("premise") {
                "premise"
            } else if hl.contains("character") {
                "characters"
            } else if hl.contains("world") || hl.contains("rule") || hl.contains("artifact") {
                "world"
            } else {
                ""
            };
            continue;
        }
        if t.is_empty() {
            continue;
        }
        match section {
            "premise" => premise_lines.push(t.to_string()),
            "characters" => {
                if let Some(caps) = bold_re.captures(line) {
                    let name = caps[1].trim().to_string();
                    let desc = caps[2].trim().to_string();
                    let id = name
                        .to_ascii_lowercase()
                        .chars()
                        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                        .collect::<String>()
                        .trim_matches('-')
                        .to_string();
                    let color = CHAR_PALETTE[meta.characters.len() % CHAR_PALETTE.len()].to_string();
                    let short_arc: String = desc.chars().take(120).collect();
                    meta.characters.push(BibleCharacter {
                        id,
                        name,
                        color,
                        arc: short_arc,
                        optional_facts: Vec::new(),
                    });
                }
            }
            "world" => {
                if meta.artifacts.len() < 5 {
                    if let Some(caps) = bold_re.captures(line) {
                        let name = caps[1].trim().to_string();
                        let note: String = caps[2].trim().chars().take(90).collect();
                        let id = format!("art-{}", meta.artifacts.len() + 1);
                        let color = CHAR_PALETTE[(meta.artifacts.len() + 3) % CHAR_PALETTE.len()].to_string();
                        meta.artifacts.push(BibleArtifact {
                            id,
                            name,
                            color,
                            start_pct: 5,
                            end_pct: 95,
                            note,
                        });
                    }
                }
            }
            _ => {}
        }
    }
    meta.premise = premise_lines.join(" ");
}
