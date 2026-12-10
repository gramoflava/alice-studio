use anyhow::{bail, Context, Result};
use eventsource_stream::Eventsource;
use futures_util::StreamExt;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCallFunction {
    pub name: String,
    pub arguments: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub function: ToolCallFunction,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub role: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Vec<ToolCall>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
}

impl Message {
    pub fn system(text: impl Into<String>) -> Self {
        Self {
            role: "system".into(),
            content: Some(text.into()),
            tool_calls: None,
            tool_call_id: None,
        }
    }

    pub fn system_note(text: impl Into<String>) -> Self {
        Self {
            role: "user".into(),
            content: Some(text.into()),
            tool_calls: None,
            tool_call_id: None,
        }
    }

    pub fn user(text: impl Into<String>) -> Self {
        Self {
            role: "user".into(),
            content: Some(text.into()),
            tool_calls: None,
            tool_call_id: None,
        }
    }

    pub fn assistant(text: Option<String>, tool_calls: Option<Vec<ToolCall>>) -> Self {
        Self {
            role: "assistant".into(),
            content: text,
            tool_calls,
            tool_call_id: None,
        }
    }

    pub fn tool_result(tool_call_id: impl Into<String>, content: impl Into<String>) -> Self {
        Self {
            role: "tool".into(),
            content: Some(content.into()),
            tool_calls: None,
            tool_call_id: Some(tool_call_id.into()),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ChatRequest {
    pub model: String,
    pub messages: Vec<Message>,
    pub tools: Vec<Value>,
    pub temperature: f32,
    pub max_tokens: u32,
}

#[derive(Debug, Clone)]
pub struct ChatResponse {
    pub content: String,
    pub reasoning: String,
    pub tool_calls: Vec<ToolCall>,
    pub finish_reason: Option<String>,
}

/// Heuristic check for OpenAI-compatible errors indicating a configured model was deleted or is unavailable.
pub fn is_model_unavailable_error(msg: &str) -> bool {
    let l = msg.to_ascii_lowercase();
    (l.contains("model")
        && (l.contains("not found")
            || l.contains("does not exist")
            || l.contains("unavailable")
            || l.contains("not loaded")
            || l.contains("no such")
            || l.contains("unknown model")
            || l.contains("invalid model")
            || l.contains("deleted")))
        || (l.contains("http 404") && l.contains("chat/completions"))
}

/// Splits leading `<think>...</think>` blocks emitted inline by some local reasoning servers.
fn split_inline_think_tags(raw: &str) -> (String, String) {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("<think>") {
        if let Some((think, after)) = rest.split_once("</think>") {
            return (after.trim().to_string(), think.trim().to_string());
        }
    }
    (raw.to_string(), String::new())
}

#[derive(Debug, Clone)]
pub struct LlmClient {
    http: Client,
    endpoint: String,
    api_key: String,
}

impl LlmClient {
    pub fn new(endpoint: impl Into<String>, api_key: impl Into<String>) -> Self {
        let http = Client::builder()
            .timeout(std::time::Duration::from_secs(600))
            .build()
            .expect("reqwest client build");
        Self {
            http,
            endpoint: endpoint.into().trim_end_matches('/').to_string(),
            api_key: api_key.into(),
        }
    }

    fn auth(&self, req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        if self.api_key.trim().is_empty() {
            req
        } else {
            req.bearer_auth(self.api_key.trim())
        }
    }

    pub async fn fetch_models(&self) -> Result<Vec<String>> {
        let url = format!("{}/models", self.endpoint);
        let resp = self
            .auth(self.http.get(&url))
            .send()
            .await
            .with_context(|| format!("failed to reach {url}"))?;
        let status = resp.status();
        let body: Value = resp
            .json()
            .await
            .with_context(|| format!("invalid JSON from {url} (HTTP {status})"))?;
        if !status.is_success() {
            bail!("GET {url} failed ({status}): {body}");
        }
        let mut models: Vec<String> = body
            .get("data")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|m| m.get("id").and_then(Value::as_str).map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        models.sort();
        models.dedup();
        Ok(models)
    }

    pub async fn chat_once(&self, req: &ChatRequest) -> Result<ChatResponse> {
        self.chat_stream(req, |_| {}).await
    }

    pub async fn chat_stream<F>(&self, req: &ChatRequest, mut on_token: F) -> Result<ChatResponse>
    where
        F: FnMut(String),
    {
        let url = format!("{}/chat/completions", self.endpoint);
        let mut payload = serde_json::json!({
            "model": req.model,
            "messages": req.messages,
            "temperature": req.temperature,
            "max_tokens": req.max_tokens,
            "stream": true,
        });
        if !req.tools.is_empty() {
            payload["tools"] = Value::Array(req.tools.clone());
        }

        let resp = self
            .auth(self.http.post(&url).json(&payload))
            .send()
            .await
            .with_context(|| format!("request to {url} failed"))?;

        let status = resp.status();
        if !status.is_success() {
            let err_text = resp.text().await.unwrap_or_default();
            bail!("POST {url} returned HTTP {status}: {err_text}");
        }

        let content_type = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_ascii_lowercase();

        // Fallback for servers that ignore stream=true and return JSON directly
        if content_type.contains("application/json") {
            let body: Value = resp.json().await?;
            return parse_non_streaming(&body, &mut on_token);
        }

        let mut content = String::new();
        let mut reasoning = String::new();
        let mut finish_reason: Option<String> = None;
        let mut tc_acc: BTreeMap<usize, (String, String, String)> = BTreeMap::new();

        let mut stream = resp.bytes_stream().eventsource();
        while let Some(ev) = stream.next().await {
            let ev = ev.context("SSE stream error")?;
            let data = ev.data.trim();
            if data.is_empty() || data == "[DONE]" {
                continue;
            }
            let chunk: Value = match serde_json::from_str(data) {
                Ok(v) => v,
                Err(_) => continue,
            };
            let Some(choice) = chunk.get("choices").and_then(Value::as_array).and_then(|a| a.first()) else {
                continue;
            };
            if let Some(fr) = choice.get("finish_reason").and_then(Value::as_str) {
                finish_reason = Some(fr.to_string());
            }
            let Some(delta) = choice.get("delta") else {
                continue;
            };
            if let Some(rtok) = delta
                .get("reasoning_content")
                .or_else(|| delta.get("reasoning"))
                .and_then(Value::as_str)
            {
                if !rtok.is_empty() {
                    reasoning.push_str(rtok);
                }
            }
            if let Some(tok) = delta.get("content").and_then(Value::as_str) {
                if !tok.is_empty() {
                    content.push_str(tok);
                    on_token(tok.to_string());
                }
            }
            if let Some(tcs) = delta.get("tool_calls").and_then(Value::as_array) {
                for tc in tcs {
                    let idx = tc.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                    let entry = tc_acc
                        .entry(idx)
                        .or_insert_with(|| (String::new(), String::new(), String::new()));
                    if let Some(id) = tc.get("id").and_then(Value::as_str) {
                        entry.0.push_str(id);
                    }
                    if let Some(f) = tc.get("function") {
                        if let Some(name) = f.get("name").and_then(Value::as_str) {
                            entry.1.push_str(name);
                        }
                        if let Some(args) = f.get("arguments").and_then(Value::as_str) {
                            entry.2.push_str(args);
                        }
                    }
                }
            }
        }

        let tool_calls = tc_acc
            .into_iter()
            .map(|(idx, (id, name, arguments))| ToolCall {
                id: if id.is_empty() {
                    format!("call_{idx}")
                } else {
                    id
                },
                kind: "function".to_string(),
                function: ToolCallFunction { name, arguments },
            })
            .collect();

        let (clean_content, inline_think) = split_inline_think_tags(&content);
        if reasoning.is_empty() && !inline_think.is_empty() {
            reasoning = inline_think;
        }

        Ok(ChatResponse {
            content: clean_content,
            reasoning,
            tool_calls,
            finish_reason,
        })
    }
}

fn parse_non_streaming<F>(body: &Value, on_token: &mut F) -> Result<ChatResponse>
where
    F: FnMut(String),
{
    let choice = body
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .context("missing choices[0] in chat response")?;
    let finish_reason = choice
        .get("finish_reason")
        .and_then(Value::as_str)
        .map(String::from);
    let msg = choice.get("message").context("missing choice.message")?;
    let raw_content = msg
        .get("content")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let mut reasoning = msg
        .get("reasoning_content")
        .or_else(|| msg.get("reasoning"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let (content, inline_think) = split_inline_think_tags(&raw_content);
    if reasoning.is_empty() && !inline_think.is_empty() {
        reasoning = inline_think;
    }
    if !content.is_empty() {
        on_token(content.clone());
    }
    let tool_calls: Vec<ToolCall> = msg
        .get("tool_calls")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();
    Ok(ChatResponse {
        content,
        reasoning,
        tool_calls,
        finish_reason,
    })
}
