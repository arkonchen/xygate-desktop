use crate::types::ConfigState;
use serde_json::{Map, Value};
use std::fs;
use std::path::{Path, PathBuf};
use toml_edit::{value, DocumentMut, Item, Table};

pub const PROVIDER_ID: &str = "xygate";
pub const PROVIDER_NAME: &str = "xygate";
pub const WIRE_API: &str = "responses";
pub const API_KEY_ENV: &str = "OPENAI_API_KEY";

pub fn default_codex_home() -> Result<PathBuf, String> {
    dirs::home_dir()
        .map(|h| h.join(".codex"))
        .ok_or_else(|| "无法定位用户主目录".to_string())
}

fn config_paths(codex_home: &Path) -> (PathBuf, PathBuf, PathBuf, PathBuf) {
    (
        codex_home.join("config.toml"),
        codex_home.join("auth.json"),
        codex_home.join("config.toml.xygate.bak"),
        codex_home.join("auth.json.xygate.bak"),
    )
}

pub fn inspect_config(codex_home: &Path, expected_base_url: &str) -> ConfigState {
    let (config_path, auth_path, config_bak, auth_bak) = config_paths(codex_home);

    let mut configured = false;
    let mut base_url = None;
    if let Ok(raw) = fs::read_to_string(&config_path) {
        if let Ok(doc) = raw.parse::<DocumentMut>() {
            let provider = doc
                .get("model_provider")
                .and_then(Item::as_str)
                .unwrap_or("");
            let provider_table = doc
                .get("model_providers")
                .and_then(Item::as_table)
                .and_then(|t| t.get(PROVIDER_ID))
                .and_then(Item::as_table);
            let url = provider_table
                .and_then(|t| t.get("base_url"))
                .and_then(Item::as_str)
                .map(ToOwned::to_owned);
            let has_stale_env_key = provider_table
                .and_then(|t| t.get("env_key"))
                .is_some();
            if let Some(ref u) = url {
                configured = provider == PROVIDER_ID && u == expected_base_url && !has_stale_env_key;
            }
            base_url = url;
        }
    }

    let has_api_key = fs::read_to_string(&auth_path)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.get(API_KEY_ENV).and_then(Value::as_str).map(|k| !k.trim().is_empty()))
        .unwrap_or(false);

    ConfigState {
        configured: configured && has_api_key,
        has_api_key,
        base_url,
        has_backup: config_bak.exists() || auth_bak.exists(),
        connectivity_ok: None,
        connectivity_message: None,
    }
}

pub fn apply_config(codex_home: &Path, base_url: &str, api_key: &str) -> Result<(), String> {
    fs::create_dir_all(codex_home).map_err(|e| format!("创建 ~/.codex 目录失败: {e}"))?;
    let (config_path, auth_path, config_bak, auth_bak) = config_paths(codex_home);

    // Save backups only once so repeated runs never overwrite the user's original config.
    if config_path.exists() && !config_bak.exists() {
        fs::copy(&config_path, &config_bak).map_err(|e| format!("备份 config.toml 失败: {e}"))?;
    }
    if auth_path.exists() && !auth_bak.exists() {
        fs::copy(&auth_path, &auth_bak).map_err(|e| format!("备份 auth.json 失败: {e}"))?;
    }

    let mut doc = if config_path.exists() {
        let raw = fs::read_to_string(&config_path).map_err(|e| format!("读取 config.toml 失败: {e}"))?;
        raw.parse::<DocumentMut>()
            .map_err(|e| format!("解析现有 config.toml 失败: {e}"))?
    } else {
        DocumentMut::new()
    };

    doc["model_provider"] = value(PROVIDER_ID);

    if !doc.contains_key("model_providers") || !doc["model_providers"].is_table() {
        let mut t = Table::new();
        t.set_implicit(true);
        doc["model_providers"] = Item::Table(t);
    }
    let providers = doc["model_providers"]
        .as_table_mut()
        .ok_or_else(|| "model_providers 不是有效 TOML 表".to_string())?;
    if !providers.contains_key(PROVIDER_ID) || !providers[PROVIDER_ID].is_table() {
        providers.insert(PROVIDER_ID, Item::Table(Table::new()));
    }
    let xygate_table = providers[PROVIDER_ID]
        .as_table_mut()
        .ok_or_else(|| "model_providers.xygate 不是有效 TOML 表".to_string())?;
    xygate_table["name"] = value(PROVIDER_NAME);
    xygate_table["base_url"] = value(base_url.trim_end_matches('/'));
    xygate_table["wire_api"] = value(WIRE_API);
    // Do not set env_key: GUI apps lack OPENAI_API_KEY in OS env, and Codex
    // reads ~/.codex/auth.json automatically when requires_openai_auth = true.
    xygate_table.remove("env_key");
    xygate_table["requires_openai_auth"] = value(true);

    write_file_atomic(&config_path, doc.to_string().as_bytes(), false)?;

    let mut auth_obj = if auth_path.exists() {
        let raw = fs::read_to_string(&auth_path).map_err(|e| format!("读取 auth.json 失败: {e}"))?;
        match serde_json::from_str::<Value>(&raw) {
            Ok(Value::Object(map)) => map,
            _ => Map::new(),
        }
    } else {
        Map::new()
    };
    auth_obj.insert(API_KEY_ENV.to_string(), Value::String(api_key.trim().to_string()));
    let auth_bytes = serde_json::to_vec_pretty(&Value::Object(auth_obj))
        .map_err(|e| format!("序列化 auth.json 失败: {e}"))?;
    write_file_atomic(&auth_path, &auth_bytes, true)?;

    Ok(())
}

pub fn restore_backup(codex_home: &Path) -> Result<(), String> {
    let (config_path, auth_path, config_bak, auth_bak) = config_paths(codex_home);
    if !config_bak.exists() && !auth_bak.exists() {
        return Err("没有可恢复的备份文件".to_string());
    }
    if config_bak.exists() {
        let bytes = fs::read(&config_bak).map_err(|e| format!("读取 config.toml 备份失败: {e}"))?;
        write_file_atomic(&config_path, &bytes, false)?;
    }
    if auth_bak.exists() {
        let bytes = fs::read(&auth_bak).map_err(|e| format!("读取 auth.json 备份失败: {e}"))?;
        write_file_atomic(&auth_path, &bytes, true)?;
    }
    Ok(())
}

pub fn read_configured_api_key(codex_home: &Path) -> Option<String> {
    let (_, auth_path, _, _) = config_paths(codex_home);
    let raw = fs::read_to_string(auth_path).ok()?;
    let val: Value = serde_json::from_str(&raw).ok()?;
    val.get(API_KEY_ENV)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

fn write_file_atomic(target: &Path, bytes: &[u8], secret: bool) -> Result<(), String> {
    let parent = target
        .parent()
        .ok_or_else(|| format!("无效目标路径: {}", target.display()))?;
    let file_name = target
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("file");
    let tmp_path = parent.join(format!(".{file_name}.xygate-tmp-{}", std::process::id()));

    fs::write(&tmp_path, bytes).map_err(|e| format!("写入临时文件失败: {e}"))?;

    #[cfg(unix)]
    if secret {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp_path, fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    let _ = secret;

    fs::rename(&tmp_path, target).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        format!("原子替换 {} 失败: {e}", target.display())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn preserves_existing_toml_is_idempotent_and_restores_backup() {
        let dir = tempdir().unwrap();
        let home = dir.path();
        let original_toml = r#"model = "gpt-5"
approval_policy = "on-request"

[model_providers.xygate]
name = "xygate"
base_url = "https://xygate.xyz/v1"
wire_api = "responses"
env_key = "OPENAI_API_KEY"
requires_openai_auth = true

[projects."/tmp/demo"]
trust_level = "trusted"
"#;
        fs::write(home.join("config.toml"), original_toml).unwrap();
        fs::write(home.join("auth.json"), r#"{"CUSTOM_KEY":"keep-me"}"#).unwrap();

        let base_url = "https://xygate.xyz/v1";
        apply_config(home, base_url, "sk-first-key").unwrap();
        let first_toml = fs::read_to_string(home.join("config.toml")).unwrap();

        // Second run must keep the same backup and produce identical config.
        apply_config(home, base_url, "sk-first-key").unwrap();
        let second_toml = fs::read_to_string(home.join("config.toml")).unwrap();
        assert_eq!(first_toml, second_toml);
        assert!(second_toml.contains(r#"model = "gpt-5""#));
        assert!(second_toml.contains(r#"approval_policy = "on-request""#));
        assert!(second_toml.contains(r#"trust_level = "trusted""#));
        assert!(second_toml.contains(r#"model_provider = "xygate""#));
        assert!(second_toml.contains(r#"base_url = "https://xygate.xyz/v1""#));
        assert!(second_toml.contains("requires_openai_auth = true"));
        assert!(!second_toml.contains("env_key"));

        let backup_toml = fs::read_to_string(home.join("config.toml.xygate.bak")).unwrap();
        assert_eq!(backup_toml, original_toml);

        let auth_val: Value =
            serde_json::from_str(&fs::read_to_string(home.join("auth.json")).unwrap()).unwrap();
        assert_eq!(auth_val["CUSTOM_KEY"], "keep-me");
        assert_eq!(auth_val["OPENAI_API_KEY"], "sk-first-key");

        let state = inspect_config(home, base_url);
        assert!(state.configured);
        assert!(state.has_api_key);
        assert!(state.has_backup);

        restore_backup(home).unwrap();
        assert_eq!(
            fs::read_to_string(home.join("config.toml")).unwrap(),
            original_toml
        );
        let restored_auth: Value =
            serde_json::from_str(&fs::read_to_string(home.join("auth.json")).unwrap()).unwrap();
        assert!(restored_auth.get("OPENAI_API_KEY").is_none());
        assert_eq!(restored_auth["CUSTOM_KEY"], "keep-me");
    }
}
