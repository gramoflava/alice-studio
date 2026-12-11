use anyhow::{bail, Context, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use uuid::Uuid;

use crate::config::Config;
use crate::llm::Message;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionMeta {
    pub id: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub title: String,
    pub message_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum SessionRecord {
    Meta {
        id: String,
        created_at: DateTime<Utc>,
        title: String,
    },
    Message {
        ts: DateTime<Utc>,
        message: Message,
    },
    Compacted {
        ts: DateTime<Utc>,
        summary: String,
    },
}

#[derive(Debug, Clone)]
pub struct Session {
    pub id: String,
    pub created_at: DateTime<Utc>,
    pub title: String,
    pub messages: Vec<Message>,
    path: PathBuf,
    persisted: bool,
}

impl Session {
    pub fn create(title: impl Into<String>) -> Result<Self> {
        let dir = Config::sessions_dir()?;
        fs::create_dir_all(&dir)?;
        let id = format!(
            "{}-{}",
            Utc::now().format("%Y%m%d-%H%M%S"),
            &Uuid::new_v4().to_string()[..6]
        );
        let path = dir.join(format!("{id}.jsonl"));
        let created_at = Utc::now();
        let title = title.into();
        Ok(Self {
            id,
            created_at,
            title,
            messages: Vec::new(),
            path,
            persisted: false,
        })
    }

    fn safe_id(id: &str) -> Result<String> {
        let trimmed = id.trim();
        if trimmed.is_empty()
            || !trimmed
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            bail!("invalid session id: {:?}", id);
        }
        Ok(trimmed.to_string())
    }

    pub fn load(id: &str) -> Result<Self> {
        let safe = Self::safe_id(id)?;
        let dir = Config::sessions_dir()?;
        let path = dir.join(format!("{safe}.jsonl"));
        let raw = fs::read_to_string(&path)
            .with_context(|| format!("session not found: {}", path.display()))?;
        let mut created_at = Utc::now();
        let mut title = id.to_string();
        let mut messages = Vec::new();
        for line in raw.lines() {
            if line.trim().is_empty() {
                continue;
            }
            let rec: SessionRecord = serde_json::from_str(line)?;
            match rec {
                SessionRecord::Meta {
                    created_at: c,
                    title: t,
                    ..
                } => {
                    created_at = c;
                    title = t;
                }
                SessionRecord::Message { message, .. } => {
                    messages.push(message);
                }
                SessionRecord::Compacted { summary, .. } => {
                    messages.clear();
                    messages.push(Message::system_note(format!(
                        "[Earlier session summary]\n{summary}"
                    )));
                }
            }
        }
        Ok(Self {
            id: safe,
            created_at,
            title,
            messages,
            path,
            persisted: true,
        })
    }

    pub fn delete(id: &str) -> Result<bool> {
        let safe = Self::safe_id(id)?;
        let dir = Config::sessions_dir()?;
        let path = dir.join(format!("{safe}.jsonl"));
        if path.is_file() {
            fs::remove_file(&path)
                .with_context(|| format!("failed to delete session {}", path.display()))?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    pub fn raw_jsonl(id: &str) -> Result<String> {
        let safe = Self::safe_id(id)?;
        let dir = Config::sessions_dir()?;
        let path = dir.join(format!("{safe}.jsonl"));
        fs::read_to_string(&path)
            .with_context(|| format!("session not found: {}", path.display()))
    }

    pub fn list_all() -> Result<Vec<SessionMeta>> {
        let dir = Config::sessions_dir()?;
        if !dir.exists() {
            return Ok(Vec::new());
        }
        let mut items = Vec::new();
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) != Some("jsonl") {
                continue;
            }
            let id = p
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            if let Ok(s) = Self::load(&id) {
                if s.messages.is_empty() {
                    let _ = fs::remove_file(&p);
                    continue;
                }
                let updated_at = entry
                    .metadata()
                    .and_then(|m| m.modified())
                    .map(DateTime::<Utc>::from)
                    .unwrap_or(s.created_at);
                items.push(SessionMeta {
                    id: s.id,
                    created_at: s.created_at,
                    updated_at,
                    title: s.title,
                    message_count: s.messages.len(),
                });
            }
        }
        items.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        Ok(items)
    }

    fn ensure_persisted(&mut self) -> Result<()> {
        if !self.persisted {
            self.write_record(&SessionRecord::Meta {
                id: self.id.clone(),
                created_at: self.created_at,
                title: self.title.clone(),
            })?;
            self.persisted = true;
        }
        Ok(())
    }

    pub fn push(&mut self, msg: Message) -> Result<()> {
        self.ensure_persisted()?;
        self.write_record(&SessionRecord::Message {
            ts: Utc::now(),
            message: msg.clone(),
        })?;
        self.messages.push(msg);
        Ok(())
    }

    pub fn replace_with_compacted(&mut self, summary: String, keep_tail: Vec<Message>) -> Result<()> {
        self.ensure_persisted()?;
        self.write_record(&SessionRecord::Compacted {
            ts: Utc::now(),
            summary: summary.clone(),
        })?;
        self.messages.clear();
        self.messages.push(Message::system_note(format!(
            "[Earlier session summary]\n{summary}"
        )));
        for m in keep_tail {
            self.push(m)?;
        }
        Ok(())
    }

    pub fn estimated_tokens(&self) -> usize {
        self.messages
            .iter()
            .map(|m| {
                let content_len = m.content.as_deref().map(str::len).unwrap_or(0);
                let tools_len = m
                    .tool_calls
                    .as_ref()
                    .map(|tc| serde_json::to_string(tc).map(|s| s.len()).unwrap_or(0))
                    .unwrap_or(0);
                (content_len + tools_len) / 4 + 8
            })
            .sum()
    }

    fn write_record(&self, rec: &SessionRecord) -> Result<()> {
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        let line = serde_json::to_string(rec)?;
        writeln!(f, "{line}")?;
        Ok(())
    }
}
