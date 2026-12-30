use crate::types::{ConnectivityResult, RelayStatus};
use keyring::Entry;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::time::Duration;

pub const DEFAULT_RELAY_BASE_URL: &str = "https://xygate.xyz";
pub const DESKTOP_TOKEN_NAME: &str = "xygate-codex-desktop";
const KEYRING_SERVICE: &str = "xyz.xygate.desktop";
const KEYRING_ACCOUNT: &str = "session";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredSession {
    pub access_token: String,
    pub user_id: i64,
    pub username: String,
}

#[derive(Debug, Clone, Deserialize)]
struct ApiEnvelope<T> {
    success: bool,
    #[serde(default)]
    message: String,
    data: Option<T>,
}

#[derive(Debug, Clone, Deserialize)]
struct StatusPayload {
    #[serde(default)]
    system_name: String,
    #[serde(default)]
    email_verification: bool,
    #[serde(default)]
    turnstile_check: bool,
    #[serde(default = "default_quota_per_unit")]
    quota_per_unit: f64,
    #[serde(default)]
    display_in_currency: bool,
}

fn default_quota_per_unit() -> f64 {
    500_000.0
}

#[derive(Debug, Clone, Deserialize)]
pub struct SelfUser {
    pub id: i64,
    pub username: String,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub quota: i64,
    #[serde(default)]
    pub used_quota: i64,
}

#[derive(Debug, Clone, Deserialize)]
struct LoginPayload {
    #[serde(default)]
    access_token: String,
    user: Option<SelfUser>,
}

#[derive(Debug, Clone, Deserialize)]
struct TokenPage {
    #[serde(default)]
    items: Vec<TokenItem>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TokenItem {
    pub id: i64,
    pub name: String,
    #[serde(default = "default_token_status")]
    pub status: i64,
}

fn default_token_status() -> i64 {
    1
}

#[derive(Debug, Clone, Deserialize)]
struct TokenKeyPayload {
    key: String,
}

pub fn relay_base_url() -> String {
    std::env::var("XYGATE_BASE_URL")
        .ok()
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_RELAY_BASE_URL.to_string())
}

pub fn normalize_api_key(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let stripped = trimmed.strip_prefix("sk-").unwrap_or(trimmed);
    format!("sk-{stripped}")
}

pub fn find_desktop_token_id(items: &[TokenItem], name: &str) -> Option<i64> {
    items
        .iter()
        .find(|t| t.name == name && t.status == 1)
        .map(|t| t.id)
}

pub fn save_session(session: &StoredSession) -> Result<(), String> {
    let entry = Entry::new(KEYRING_SERVICE, KEYRING_ACCOUNT)
        .map_err(|e| format!("无法访问系统钥匙串: {e}"))?;
    let serialized =
        serde_json::to_string(session).map_err(|e| format!("序列化会话失败: {e}"))?;
    entry
        .set_password(&serialized)
        .map_err(|e| format!("保存会话到系统钥匙串失败: {e}"))
}

pub fn load_session() -> Option<StoredSession> {
    let entry = Entry::new(KEYRING_SERVICE, KEYRING_ACCOUNT).ok()?;
    let raw = entry.get_password().ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn clear_session() -> Result<(), String> {
    let entry = Entry::new(KEYRING_SERVICE, KEYRING_ACCOUNT)
        .map_err(|e| format!("无法访问系统钥匙串: {e}"))?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(format!("清除系统钥匙串失败: {e}")),
    }
}

pub struct RelayClient {
    base_url: String,
    http: Client,
}

impl RelayClient {
    pub fn new(base_url: String) -> Result<Self, String> {
        let http = Client::builder()
            .timeout(Duration::from_secs(30))
            .user_agent("xygate-desktop/0.1.0")
            .build()
            .map_err(|e| format!("初始化 HTTP 客户端失败: {e}"))?;
        Ok(Self {
            base_url: base_url.trim_end_matches('/').to_string(),
            http,
        })
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    pub fn v1_base_url(&self) -> String {
        format!("{}/v1", self.base_url)
    }

    pub async fn fetch_status(&self) -> Result<RelayStatus, String> {
        let url = format!("{}/api/status", self.base_url);
        let resp = self
            .http
            .get(&url)
            .send()
            .await
            .map_err(|e| format!("连接中转站失败: {e}"))?;
        let env: ApiEnvelope<StatusPayload> = resp
            .json()
            .await
            .map_err(|e| format!("解析站点状态失败: {e}"))?;
        if !env.success {
            return Err(format!("获取站点状态失败: {}", env.message));
        }
        let data = env.data.ok_or_else(|| "站点状态响应为空".to_string())?;
        Ok(RelayStatus {
            system_name: if data.system_name.is_empty() {
                "xygate".to_string()
            } else {
                data.system_name
            },
            base_url: self.base_url.clone(),
            email_verification: data.email_verification,
            turnstile_check: data.turnstile_check,
            quota_per_unit: if data.quota_per_unit > 0.0 {
                data.quota_per_unit
            } else {
                500_000.0
            },
            display_in_currency: data.display_in_currency,
        })
    }

    pub async fn login(
        &self,
        username: &str,
        password: &str,
    ) -> Result<(StoredSession, SelfUser), String> {
        let url = format!("{}/api/user/login", self.base_url);
        let resp = self
            .http
            .post(&url)
            .json(&json!({
                "username": username.trim(),
                "password": password,
            }))
            .send()
            .await
            .map_err(|e| format!("登录请求失败: {e}"))?;
        let status = resp.status();
        let env: ApiEnvelope<LoginPayload> = resp
            .json()
            .await
            .map_err(|e| format!("解析登录响应失败 (HTTP {status}): {e}"))?;
        if !env.success {
            return Err(if env.message.is_empty() {
                format!("登录失败 (HTTP {status})")
            } else {
                env.message
            });
        }
        let payload = env.data.ok_or_else(|| "登录响应缺少数据".to_string())?;
        let user = payload
            .user
            .ok_or_else(|| "该账号可能开启了二次验证，请先在网页端完成验证后重试".to_string())?;
        if payload.access_token.is_empty() {
            return Err("登录响应缺少 access_token".to_string());
        }
        let session = StoredSession {
            access_token: payload.access_token,
            user_id: user.id,
            username: user.username.clone(),
        };
        Ok((session, user))
    }

    pub async fn send_email_code(&self, email: &str) -> Result<(), String> {
        let url = format!("{}/api/verification", self.base_url);
        let resp = self
            .http
            .get(&url)
            .query(&[("email", email.trim())])
            .send()
            .await
            .map_err(|e| format!("发送验证码失败: {e}"))?;
        let env: ApiEnvelope<serde_json::Value> = resp
            .json()
            .await
            .map_err(|e| format!("解析验证码响应失败: {e}"))?;
        if !env.success {
            return Err(if env.message.is_empty() {
                "发送验证码失败".to_string()
            } else {
                env.message
            });
        }
        Ok(())
    }

    pub async fn register(
        &self,
        username: &str,
        password: &str,
        email: &str,
        verification_code: &str,
    ) -> Result<(StoredSession, SelfUser), String> {
        let url = format!("{}/api/user/register", self.base_url);
        let resp = self
            .http
            .post(&url)
            .json(&json!({
                "username": username.trim(),
                "password": password,
                "email": email.trim(),
                "verification_code": verification_code.trim(),
            }))
            .send()
            .await
            .map_err(|e| format!("注册请求失败: {e}"))?;
        let env: ApiEnvelope<serde_json::Value> = resp
            .json()
            .await
            .map_err(|e| format!("解析注册响应失败: {e}"))?;
        if !env.success {
            return Err(if env.message.is_empty() {
                "注册失败".to_string()
            } else {
                env.message
            });
        }
        self.login(username, password).await
    }

    pub async fn get_self(&self, session: &StoredSession) -> Result<SelfUser, String> {
        let url = format!("{}/api/user/self", self.base_url);
        let resp = self
            .http
            .get(&url)
            .bearer_auth(&session.access_token)
            .header("New-Api-User", session.user_id.to_string())
            .send()
            .await
            .map_err(|e| format!("查询用户信息失败: {e}"))?;
        let status = resp.status();
        if status.as_u16() == 401 {
            return Err("SESSION_EXPIRED".to_string());
        }
        let env: ApiEnvelope<SelfUser> = resp
            .json()
            .await
            .map_err(|e| format!("解析用户信息失败: {e}"))?;
        if !env.success {
            return Err(env.message);
        }
        env.data.ok_or_else(|| "用户信息响应为空".to_string())
    }

    pub async fn redeem_code(&self, session: &StoredSession, key: &str) -> Result<i64, String> {
        let url = format!("{}/api/user/topup", self.base_url);
        let resp = self
            .http
            .post(&url)
            .bearer_auth(&session.access_token)
            .header("New-Api-User", session.user_id.to_string())
            .json(&json!({ "key": key.trim() }))
            .send()
            .await
            .map_err(|e| format!("兑换请求失败: {e}"))?;
        let env: ApiEnvelope<i64> = resp
            .json()
            .await
            .map_err(|e| format!("解析兑换结果失败: {e}"))?;
        if !env.success {
            return Err(if env.message.is_empty() {
                "兑换码无效或已使用".to_string()
            } else {
                env.message
            });
        }
        Ok(env.data.unwrap_or(0))
    }

    pub async fn list_tokens(&self, session: &StoredSession) -> Result<Vec<TokenItem>, String> {
        let url = format!("{}/api/token/", self.base_url);
        let resp = self
            .http
            .get(&url)
            .query(&[("p", "1"), ("page_size", "100")])
            .bearer_auth(&session.access_token)
            .header("New-Api-User", session.user_id.to_string())
            .send()
            .await
            .map_err(|e| format!("查询令牌列表失败: {e}"))?;
        let env: ApiEnvelope<TokenPage> = resp
            .json()
            .await
            .map_err(|e| format!("解析令牌列表失败: {e}"))?;
        if !env.success {
            return Err(if env.message.is_empty() {
                "查询令牌列表失败".to_string()
            } else {
                env.message
            });
        }
        Ok(env.data.map(|p| p.items).unwrap_or_default())
    }

    pub async fn ensure_codex_api_key(&self, session: &StoredSession) -> Result<String, String> {
        let items = self.list_tokens(session).await?;
        let token_id = match find_desktop_token_id(&items, DESKTOP_TOKEN_NAME) {
            Some(id) => id,
            None => {
                let create_url = format!("{}/api/token/", self.base_url);
                let resp = self
                    .http
                    .post(&create_url)
                    .bearer_auth(&session.access_token)
                    .header("New-Api-User", session.user_id.to_string())
                    .json(&json!({
                        "name": DESKTOP_TOKEN_NAME,
                        "remain_quota": 0,
                        "expired_time": -1,
                        "unlimited_quota": true,
                        "model_limits_enabled": false,
                        "model_limits": "",
                        "group": "",
                    }))
                    .send()
                    .await
                    .map_err(|e| format!("创建桌面端 API Key 失败: {e}"))?;
                let env: ApiEnvelope<serde_json::Value> = resp
                    .json()
                    .await
                    .map_err(|e| format!("解析创建令牌响应失败: {e}"))?;
                if !env.success {
                    return Err(if env.message.is_empty() {
                        "创建桌面端 API Key 失败".to_string()
                    } else {
                        env.message
                    });
                }
                let refreshed = self.list_tokens(session).await?;
                find_desktop_token_id(&refreshed, DESKTOP_TOKEN_NAME)
                    .ok_or_else(|| "已创建令牌但未能重新查找到 ID".to_string())?
            }
        };

        let key_url = format!("{}/api/token/{token_id}/key", self.base_url);
        let resp = self
            .http
            .post(&key_url)
            .bearer_auth(&session.access_token)
            .header("New-Api-User", session.user_id.to_string())
            .send()
            .await
            .map_err(|e| format!("读取 API Key 明文失败: {e}"))?;
        let env: ApiEnvelope<TokenKeyPayload> = resp
            .json()
            .await
            .map_err(|e| format!("解析 API Key 响应失败: {e}"))?;
        if !env.success {
            return Err(if env.message.is_empty() {
                "读取 API Key 失败".to_string()
            } else {
                env.message
            });
        }
        let raw_key = env
            .data
            .map(|d| d.key)
            .ok_or_else(|| "API Key 响应为空".to_string())?;
        let normalized = normalize_api_key(&raw_key);
        if normalized.is_empty() {
            return Err("API Key 为空".to_string());
        }
        Ok(normalized)
    }

    pub async fn test_connectivity(&self, api_key: &str) -> ConnectivityResult {
        let url = format!("{}/v1/models", self.base_url);
        let normalized = normalize_api_key(api_key);
        match self
            .http
            .get(&url)
            .bearer_auth(normalized)
            .timeout(Duration::from_secs(12))
            .send()
            .await
        {
            Ok(resp) => {
                let code = resp.status().as_u16();
                if resp.status().is_success() {
                    ConnectivityResult {
                        ok: true,
                        status_code: Some(code),
                        message: "中转站连通正常，API Key 验证通过".to_string(),
                    }
                } else {
                    ConnectivityResult {
                        ok: false,
                        status_code: Some(code),
                        message: format!("中转站返回 HTTP {code}，请检查余额或密钥状态"),
                    }
                }
            }
            Err(e) => ConnectivityResult {
                ok: false,
                status_code: None,
                message: format!("连接中转站失败: {e}"),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_api_key_prefix_idempotently() {
        assert_eq!(normalize_api_key("abc123"), "sk-abc123");
        assert_eq!(normalize_api_key("sk-abc123"), "sk-abc123");
        assert_eq!(normalize_api_key("  sk-xyz  "), "sk-xyz");
        assert_eq!(normalize_api_key("   "), "");
    }

    #[test]
    fn finds_only_enabled_desktop_token() {
        let items = vec![
            TokenItem {
                id: 1,
                name: "other".to_string(),
                status: 1,
            },
            TokenItem {
                id: 2,
                name: DESKTOP_TOKEN_NAME.to_string(),
                status: 2,
            },
            TokenItem {
                id: 3,
                name: DESKTOP_TOKEN_NAME.to_string(),
                status: 1,
            },
        ];
        assert_eq!(find_desktop_token_id(&items, DESKTOP_TOKEN_NAME), Some(3));
        assert_eq!(find_desktop_token_id(&items[..2], DESKTOP_TOKEN_NAME), None);
    }
}
