//! Native cache routing, adapted from wnddd839/kiro.cache sessionpin and normalize.
//! Copyright (c) 2026 wnddd839. BSD-3-Clause, see LICENSE.kiro-cache.
use axum::{body::Bytes, http::HeaderMap};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, sync::{Mutex, OnceLock}, time::{Duration, Instant}};
use uuid::Uuid;

struct Session {
    id: String,
    history: Vec<Vec<u8>>,
    system: String,
    tools: Vec<u8>,
    thinking: Option<Value>,
    effort: Option<Value>,
    touched: Instant,
}
static SESSIONS: OnceLock<Mutex<HashMap<Vec<u8>, Session>>> = OnceLock::new();

fn fingerprint(value: &Value) -> Vec<u8> {
    Sha256::digest(serde_json::to_vec(value).unwrap_or_default()).to_vec()
}

fn canonicalize(value: &mut Value) {
    match value {
        Value::Object(map) => {
            for child in map.values_mut() { canonicalize(child); }
            map.sort_keys();
        }
        Value::Array(items) => { for child in items { canonicalize(child); } }
        _ => {}
    }
}

fn history_content(value: &mut Value) {
    match value {
        Value::Object(map) => {
            map.remove("cache_control");
            for child in map.values_mut() { history_content(child); }
        }
        Value::Array(items) => {
            items.retain(|v| !matches!(v.get("type").and_then(Value::as_str), Some("thinking" | "redacted_thinking")));
            for child in items { history_content(child); }
        }
        _ => {}
    }
}

/// Operates before the existing parser, leaving its validation and error handling intact.
pub fn prepare(raw: &Bytes, headers: &HeaderMap) -> Bytes {
    let Ok(mut request) = serde_json::from_slice::<Value>(raw) else { return raw.clone() };
    canonicalize(&mut request);
    let Some(body) = request.as_object_mut() else { return raw.clone() };
    let header = |name: &str| headers.get(name).and_then(|v| v.to_str().ok()).unwrap_or("");
    if let Some(Value::Array(tools)) = body.get_mut("tools") {
        tools.sort_by(|a,b| a.get("name").and_then(Value::as_str).cmp(&b.get("name").and_then(Value::as_str)));
    }
    if let Some(Value::Array(system)) = body.get_mut("system") {
        system.retain(|v| !v.get("text").and_then(Value::as_str).unwrap_or("").trim_start().starts_with("x-anthropic-billing-header:"));
    }
    let system = match body.get("system") {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(parts)) => parts.iter().filter_map(|v| v.get("text").and_then(Value::as_str)).collect::<Vec<_>>().join("\n"),
        _ => String::new(),
    };
    let Some(messages) = body.get("messages").and_then(Value::as_array) else { return raw.clone() };
    let mut history = Vec::new();
    for message in messages {
        let mut m = message.clone();
        history_content(&mut m);
        if m.get("role").and_then(Value::as_str) == Some("assistant") && m.get("content").and_then(Value::as_array).is_some_and(Vec::is_empty) { continue }
        history.push(fingerprint(&m));
    }
    let explicit = [header("x-session-id"), header("x-conversation-id")].into_iter().find(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| body.get("prompt_cache_key").and_then(Value::as_str).map(str::to_owned))
        .or_else(|| body.get("metadata").and_then(|v| v.get("user_id")).and_then(Value::as_str).map(str::to_owned));
    let seed = explicit.unwrap_or_else(|| format!("{}:{:?}", system, history.first()));
    let key = fingerprint(&json!([header("authorization"),header("x-api-key"),body.get("model"),seed]));
    let tools = fingerprint(body.get("tools").unwrap_or(&Value::Null));
    let now = Instant::now();
    let mut sessions = SESSIONS.get_or_init(|| Mutex::new(HashMap::new())).lock().unwrap_or_else(|e| e.into_inner());
    sessions.retain(|_,s| now.duration_since(s.touched)<Duration::from_secs(86400));
    if sessions.len()>=1024 && !sessions.contains_key(&key) {
        if let Some(oldest) = sessions.iter().min_by_key(|(_,s)|s.touched).map(|(k,_)|k.clone()) { sessions.remove(&oldest); }
    }
    let thinking = body.get("thinking").cloned();
    let effort = body.get("output_config").and_then(|v| v.get("effort")).cloned();
    let session = sessions.entry(key).or_insert_with(|| Session {
        id: Uuid::new_v4().to_string(), history: Vec::new(), system: system.clone(), tools: tools.clone(),
        thinking: thinking.clone(), effort: effort.clone(), touched: now,
    });
    if !history.starts_with(&session.history) || !system.starts_with(&session.system) || tools!=session.tools {
        session.id=Uuid::new_v4().to_string(); session.thinking=thinking; session.effort=effort;
    }
    session.history=history; session.system=system; session.tools=tools; session.touched=now;
    let metadata=body.entry("metadata").or_insert_with(|| json!({}));
    if !metadata.is_object() { return raw.clone() }
    metadata["user_id"]=json!(session.id);
    match &session.thinking { Some(v)=>{body.insert("thinking".into(),v.clone());}, None=>{body.remove("thinking");} }
    if let Some(effort)=&session.effort {
        let output=body.entry("output_config").or_insert_with(||json!({}));
        if output.is_object() { output["effort"]=effort.clone(); }
    }
    serde_json::to_vec(&request).map(Bytes::from).unwrap_or_else(|_| raw.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn request(session:&str, messages:Value, system:&str, effort:&str)->Value {
        let mut headers=HeaderMap::new();headers.insert("x-session-id",session.parse().unwrap());
        let raw=Bytes::from(serde_json::to_vec(&json!({"model":"sonnet","system":system,"messages":messages,"output_config":{"effort":effort},"max_tokens":64000})).unwrap());
        serde_json::from_slice(&prepare(&raw,&headers)).unwrap()
    }
    #[test]
    fn append_edit_and_effort_pin() {
        let seed=Uuid::new_v4().to_string();let first=json!([{"role":"user","content":"hello"}]);
        let a=request(&seed,first.clone(),"system","low");
        let b=request(&seed,json!([{"role":"user","content":"hello"},{"role":"assistant","content":"yes"},{"role":"user","content":"next"}]),"system append","high");
        assert_eq!(a["metadata"],b["metadata"]);assert_eq!(b["output_config"]["effort"],"low");assert_eq!(b["max_tokens"],64000);
        let c=request(&seed,first,"system","high");assert_ne!(b["metadata"],c["metadata"]);
    }
    #[test]
    fn isolate_sessions() {
        let msgs=json!([{"role":"user","content":"hello"}]);
        assert_ne!(request(&Uuid::new_v4().to_string(),msgs.clone(),"sys","low")["metadata"],request(&Uuid::new_v4().to_string(),msgs,"sys","low")["metadata"]);
    }
    #[test]
    fn system_replacement_rotates() {
        let session=Uuid::new_v4().to_string();let msgs=json!([{"role":"user","content":"hello"}]);
        assert_ne!(request(&session,msgs.clone(),"old","low")["metadata"],request(&session,msgs,"new","low")["metadata"]);
    }
    #[test]
    fn cache_breakpoints_and_thinking_are_not_history_edits() {
        let session=Uuid::new_v4().to_string();
        let first=request(&session,json!([{"role":"user","content":[{"type":"text","text":"hello","cache_control":{"type":"ephemeral"}}]}]),"sys","low");
        let second=request(&session,json!([{"role":"user","content":[{"type":"text","text":"hello"}]},{"role":"assistant","content":[{"type":"thinking","thinking":"private"}]}]),"sys","low");
        assert_eq!(first["metadata"],second["metadata"]);
    }
}
