use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlatformId {
    #[serde(rename = "macos-arm64")]
    MacosArm64,
    #[serde(rename = "macos-x64")]
    MacosX64,
    #[serde(rename = "windows-x64")]
    WindowsX64,
    #[serde(rename = "windows-arm64")]
    WindowsArm64,
}

impl PlatformId {
    pub fn as_str(self) -> &'static str {
        match self {
            PlatformId::MacosArm64 => "macos-arm64",
            PlatformId::MacosX64 => "macos-x64",
            PlatformId::WindowsX64 => "windows-x64",
            PlatformId::WindowsArm64 => "windows-arm64",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InstallMode {
    None,
    App,
    Msix,
    Portable,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallState {
    pub installed: bool,
    pub mode: InstallMode,
    pub local_version: Option<String>,
    pub remote_version: Option<String>,
    pub install_path: Option<String>,
    pub is_admin: bool,
    pub requires_admin: bool,
    pub update_available: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountState {
    pub logged_in: bool,
    pub user_id: Option<i64>,
    pub username: Option<String>,
    pub display_name: Option<String>,
    pub email: Option<String>,
    pub quota: i64,
    pub used_quota: i64,
    pub quota_per_unit: f64,
    pub display_in_currency: bool,
    pub token_name: String,
    pub has_token: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigState {
    pub configured: bool,
    pub has_api_key: bool,
    pub base_url: Option<String>,
    pub has_backup: bool,
    pub connectivity_ok: Option<bool>,
    pub connectivity_message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelayStatus {
    pub system_name: String,
    pub base_url: String,
    pub email_verification: bool,
    pub turnstile_check: bool,
    pub quota_per_unit: f64,
    pub display_in_currency: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSnapshot {
    pub platform: PlatformId,
    pub install: InstallState,
    pub account: AccountState,
    pub config: ConfigState,
    pub manifest_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub schema_version: u32,
    pub app: String,
    pub version: String,
    pub published_at: String,
    pub artifacts: HashMap<String, ArtifactInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactInfo {
    pub filename: String,
    pub url: String,
    #[serde(default)]
    pub fallback_urls: Vec<String>,
    pub sha256: String,
    pub size: u64,
    #[serde(default)]
    pub msix_version: Option<String>,
    #[serde(default)]
    pub requires_admin: Option<bool>,
}

impl Manifest {
    pub fn artifact_for(&self, platform: PlatformId) -> Option<&ArtifactInfo> {
        self.artifacts.get(platform.as_str())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StepProgressEvent {
    pub step: String,
    pub status: String, // "running" | "done" | "skipped" | "error"
    pub message: String,
    pub progress: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectivityResult {
    pub ok: bool,
    pub status_code: Option<u16>,
    pub message: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_parses_and_selects_platform() {
        let raw = r#"{
            "schemaVersion": 1,
            "app": "codex",
            "version": "26.915.31029",
            "publishedAt": "2026-12-31T01:00:00Z",
            "artifacts": {
                "macos-arm64": {
                    "filename": "Codex-mac-arm64.dmg",
                    "url": "https://xygate.xyz/downloads/codex/26.915.31029/Codex-mac-arm64.dmg",
                    "fallbackUrls": [],
                    "sha256": "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
                    "size": 123456
                },
                "windows-x64": {
                    "filename": "OpenAI.Codex_26.915.3509.0_x64__2p2nqsd0c76g0.Msix",
                    "url": "https://xygate.xyz/downloads/codex/26.915.31029/OpenAI.Codex_26.915.3509.0_x64__2p2nqsd0c76g0.Msix",
                    "fallbackUrls": ["https://backup.xygate.xyz/codex.msix"],
                    "sha256": "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210",
                    "size": 654321,
                    "msixVersion": "26.915.3509.0",
                    "requiresAdmin": true
                }
            }
        }"#;

        let manifest: Manifest = serde_json::from_str(raw).unwrap();
        assert_eq!(manifest.schema_version, 1);
        assert_eq!(manifest.version, "26.915.31029");
        let mac = manifest.artifact_for(PlatformId::MacosArm64).unwrap();
        assert_eq!(mac.filename, "Codex-mac-arm64.dmg");
        assert!(manifest.artifact_for(PlatformId::MacosX64).is_none());
        let win = manifest.artifact_for(PlatformId::WindowsX64).unwrap();
        assert_eq!(win.requires_admin, Some(true));
        assert_eq!(win.msix_version.as_deref(), Some("26.915.3509.0"));
        assert_eq!(win.fallback_urls.len(), 1);
    }
}
