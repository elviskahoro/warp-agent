//! LLM provider resolution for the embedded stack.
//!
//! The gateway hands sandbox agents an OpenAI-compatible gateway config via
//! `taskSecrets.gateway` (`baseUrl` + `credential.apiKey` + `modelId`).
//! Provider presets only fix the default base URL / key env var / model;
//! explicit `WARP_LLM_*` env always wins, so any OpenAI-compatible endpoint
//! (local proxy, Vercel AI Gateway, …) works unchanged.
//!
//! Env (first set wins):
//! - `WARP_LLM_PROVIDER`: `vercel` (default when a Vercel key is present or
//!   unset with no custom URL), `openai`, `anthropic`, `custom`
//! - `WARP_LLM_GATEWAY_URL`: base URL override (required for `custom`)
//! - `WARP_LLM_GATEWAY_KEY` → provider key env (`AI_GATEWAY_API_KEY` for
//!   Vercel, `OPENAI_API_KEY`, `ANTHROPIC_API_KEY`)
//! - `WARP_LLM_MODEL_ID`: model slug, e.g. `anthropic/claude-sonnet-4.5`
//! - `WARP_LLM_PROTOCOL`: wire protocol string (default `OPENAI_RESPONSES`)

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LlmGatewayConfig {
    pub provider: String,
    pub base_url: String,
    pub api_key: String,
    pub model_id: String,
    pub protocol: String,
}

pub const VERCEL_BASE_URL: &str = "https://ai-gateway.vercel.sh/v1";
pub const VERCEL_DEFAULT_MODEL: &str = "anthropic/claude-sonnet-4.5";
const LEGACY_BASE_URL: &str = "http://127.0.0.1:8787/v1";
const LEGACY_MODEL_ID: &str = "3d465513-3896-4a6f-b42a-e0d35911fed7";

fn preset(provider: &str) -> (Option<&'static str>, &'static [&'static str], Option<&'static str>) {
    match provider {
        "vercel" => (
            Some(VERCEL_BASE_URL),
            &["AI_GATEWAY_API_KEY", "VERCEL_AI_GATEWAY_API_KEY"],
            Some(VERCEL_DEFAULT_MODEL),
        ),
        "openai" => (Some("https://api.openai.com/v1"), &["OPENAI_API_KEY"], None),
        "anthropic" => (
            Some("https://api.anthropic.com/v1"),
            &["ANTHROPIC_API_KEY"],
            None,
        ),
        _ => (None, &[], None),
    }
}

/// Pure resolution over an env lookup so tests never touch process env.
pub fn resolve_with<F: Fn(&str) -> Option<String>>(get: F) -> LlmGatewayConfig {
    let explicit_provider = get("WARP_LLM_PROVIDER").map(|v| v.to_lowercase());
    let provider = match explicit_provider.as_deref() {
        Some(p) => p.to_string(),
        None if get("AI_GATEWAY_API_KEY").is_some()
            || get("VERCEL_AI_GATEWAY_API_KEY").is_some() =>
        {
            "vercel".into()
        }
        None if get("WARP_LLM_GATEWAY_URL").is_some() => "custom".into(),
        None => "legacy".into(),
    };
    let (preset_url, key_envs, preset_model) = preset(&provider);
    let base_url = get("WARP_LLM_GATEWAY_URL")
        .or_else(|| preset_url.map(str::to_string))
        .unwrap_or_else(|| LEGACY_BASE_URL.into());
    let api_key = get("WARP_LLM_GATEWAY_KEY")
        .or_else(|| key_envs.iter().find_map(|k| get(k)))
        .unwrap_or_else(|| "embedded".into());
    let model_id = get("WARP_LLM_MODEL_ID")
        .or_else(|| preset_model.map(str::to_string))
        .unwrap_or_else(|| LEGACY_MODEL_ID.into());
    let protocol =
        get("WARP_LLM_PROTOCOL").unwrap_or_else(|| "OPENAI_RESPONSES".into());
    LlmGatewayConfig {
        provider,
        base_url,
        api_key,
        model_id,
        protocol,
    }
}

/// `KEY=value` lines saved by the Warp client's "Connect provider" modal
/// (`~/.warp-embedded/llm-provider.env`). Env vars always win over the file.
fn saved_file_env() -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    let Some(home) = std::env::var_os("HOME") else {
        return map;
    };
    let path = std::path::PathBuf::from(home)
        .join(".warp-embedded")
        .join("llm-provider.env");
    let Ok(contents) = std::fs::read_to_string(path) else {
        return map;
    };
    for line in contents.lines() {
        if let Some((k, v)) = line.split_once('=') {
            let v = v.trim();
            if !v.is_empty() {
                map.insert(k.trim().to_string(), v.to_string());
            }
        }
    }
    map
}

pub fn resolve() -> LlmGatewayConfig {
    let saved = saved_file_env();
    resolve_with(|k| {
        std::env::var(k)
            .ok()
            .filter(|v| !v.is_empty())
            .or_else(|| saved.get(k).cloned())
    })
}

/// Model choices offered in the LLM picker when a provider key is configured.
/// Vercel AI Gateway slugs are `provider/model`; the picker `provider` enum
/// is the underlying vendor, derived from the slug prefix when known.
pub fn picker_models(cfg: &LlmGatewayConfig) -> Vec<(String, String, &'static str)> {
    let mut models = vec![(cfg.model_id.clone(), "Vercel AI Gateway".into(), vendor(&cfg.model_id))];
    if cfg.provider == "vercel" {
        for slug in [VERCEL_DEFAULT_MODEL, "openai/gpt-5", "google/gemini-2.5-pro"] {
            if slug != cfg.model_id {
                models.push((slug.into(), "Vercel AI Gateway".into(), vendor(slug)));
            }
        }
    }
    models
}

fn vendor(slug: &str) -> &'static str {
    match slug.split('/').next().unwrap_or("") {
        "anthropic" => "ANTHROPIC",
        "openai" => "OPENAI",
        "google" => "GOOGLE",
        "x-ai" | "xai" => "XAI",
        _ => "UNKNOWN",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn vercel_key_selects_vercel_preset() {
        let e = env(&[("AI_GATEWAY_API_KEY", "vck_1")]);
        let cfg = resolve_with(|k| e.get(k).cloned());
        assert_eq!(cfg.provider, "vercel");
        assert_eq!(cfg.base_url, VERCEL_BASE_URL);
        assert_eq!(cfg.api_key, "vck_1");
        assert_eq!(cfg.model_id, VERCEL_DEFAULT_MODEL);
    }

    #[test]
    fn explicit_env_beats_preset() {
        let e = env(&[
            ("WARP_LLM_PROVIDER", "vercel"),
            ("WARP_LLM_GATEWAY_KEY", "k2"),
            ("AI_GATEWAY_API_KEY", "k1"),
            ("WARP_LLM_MODEL_ID", "openai/gpt-5"),
            ("WARP_LLM_GATEWAY_URL", "https://example.test/v1"),
        ]);
        let cfg = resolve_with(|k| e.get(k).cloned());
        assert_eq!(cfg.api_key, "k2");
        assert_eq!(cfg.model_id, "openai/gpt-5");
        assert_eq!(cfg.base_url, "https://example.test/v1");
        assert_eq!(picker_models(&cfg)[0].2, "OPENAI");
    }

    #[test]
    fn no_env_keeps_legacy_local_default() {
        let cfg = resolve_with(|_| None);
        assert_eq!(cfg.provider, "legacy");
        assert_eq!(cfg.base_url, LEGACY_BASE_URL);
        assert_eq!(cfg.model_id, LEGACY_MODEL_ID);
    }
}
