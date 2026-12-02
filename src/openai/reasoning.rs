//! Preserve OpenAI reasoning effort for native Claude 5.5 requests.
use serde_json::{json, Value};

pub(super) fn apply_native_claude_effort(effort: Option<&Value>, anthropic: &mut Value) -> bool {
    let model = anthropic.get("model").and_then(Value::as_str).unwrap_or("").to_lowercase();
    let exact55 = ["claude-sonnet-5.5", "claude-sonnet-5-5", "claude-opus-5.5", "claude-opus-5-5"]
        .iter().any(|prefix| model.starts_with(prefix));
    if !exact55 { return false; }
    let Some(effort) = effort.and_then(Value::as_str) else { return false; };
    if !matches!(effort, "low" | "medium" | "high") { return false; }
    anthropic["output_config"] = json!({"effort": effort});
    // Native adaptive mode avoids injecting legacy thinking tags into the prefix.
    anthropic["thinking"] = json!({"type": "adaptive"});
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keeps_explicit_low_in_native_field() {
        for model in ["claude-sonnet-5.5", "claude-opus-5.5"] {
            let mut request = json!({"model": model, "max_tokens": 64000});
            assert!(apply_native_claude_effort(Some(&json!("low")), &mut request));
            assert_eq!(request["output_config"]["effort"], "low");
            assert_eq!(request["thinking"]["type"], "adaptive");
            assert_eq!(request["max_tokens"], 64000);
        }
    }
    #[test]
    fn leaves_legacy_models_and_unspecified_effort_untouched() {
        for model in ["claude-sonnet-4.6", "gpt-5.6-sol", "claude-sonnet-5"] {
            let mut request = json!({"model": model});let before=request.clone();
            assert!(!apply_native_claude_effort(Some(&json!("low")), &mut request));
            assert_eq!(request,before);
        }
        let mut request=json!({"model":"claude-sonnet-5.5"});let before=request.clone();
        assert!(!apply_native_claude_effort(None,&mut request));assert_eq!(request,before);
    }
}
