use crate::auth::{self, RelayClient, DESKTOP_TOKEN_NAME};
use crate::codex_config;
use crate::installer;
use crate::mirror;
use crate::types::{
    AccountState, AppSnapshot, ConnectivityResult, RelayStatus, StepProgressEvent,
};
use tauri::{AppHandle, Emitter};
use tauri_plugin_opener::OpenerExt;

fn emit_step(app: &AppHandle, step: &str, status: &str, message: impl Into<String>, progress: Option<f64>) {
    let _ = app.emit(
        "install-progress",
        StepProgressEvent {
            step: step.to_string(),
            status: status.to_string(),
            message: message.into(),
            progress,
        },
    );
}

#[tauri::command]
pub async fn get_relay_status() -> Result<RelayStatus, String> {
    let client = RelayClient::new(auth::relay_base_url())?;
    client.fetch_status().await
}

#[tauri::command]
pub async fn get_app_snapshot() -> Result<AppSnapshot, String> {
    let platform = installer::detect_platform();
    let client = RelayClient::new(auth::relay_base_url())?;
    let relay_status = client.fetch_status().await.ok();
    let quota_per_unit = relay_status
        .as_ref()
        .map(|s| s.quota_per_unit)
        .unwrap_or(500_000.0);
    let display_in_currency = relay_status
        .as_ref()
        .map(|s| s.display_in_currency)
        .unwrap_or(true);

    let (manifest_opt, manifest_error) = match mirror::fetch_manifest(&mirror::manifest_url()).await {
        Ok(m) => (Some(m), None),
        Err(err) => (None, Some(err)),
    };

    let remote_version = manifest_opt.as_ref().map(|m| m.version.as_str());
    let requires_admin = manifest_opt
        .as_ref()
        .and_then(|m| m.artifact_for(platform))
        .and_then(|a| a.requires_admin)
        .unwrap_or(false);
    let install = installer::detect_install(remote_version, requires_admin);

    let account = match auth::load_session() {
        Some(session) => match client.get_self(&session).await {
            Ok(user) => {
                let has_token = client
                    .list_tokens(&session)
                    .await
                    .ok()
                    .and_then(|items| auth::find_desktop_token_id(&items, DESKTOP_TOKEN_NAME))
                    .is_some();
                AccountState {
                    logged_in: true,
                    user_id: Some(user.id),
                    username: Some(user.username),
                    display_name: Some(user.display_name),
                    email: Some(user.email),
                    quota: user.quota,
                    used_quota: user.used_quota,
                    quota_per_unit,
                    display_in_currency,
                    token_name: DESKTOP_TOKEN_NAME.to_string(),
                    has_token,
                }
            }
            Err(err) if err == "SESSION_EXPIRED" => {
                let _ = auth::clear_session();
                AccountState {
                    logged_in: false,
                    user_id: None,
                    username: None,
                    display_name: None,
                    email: None,
                    quota: 0,
                    used_quota: 0,
                    quota_per_unit,
                    display_in_currency,
                    token_name: DESKTOP_TOKEN_NAME.to_string(),
                    has_token: false,
                }
            }
            Err(_) => AccountState {
                logged_in: true,
                user_id: Some(session.user_id),
                username: Some(session.username),
                display_name: None,
                email: None,
                quota: 0,
                used_quota: 0,
                quota_per_unit,
                display_in_currency,
                token_name: DESKTOP_TOKEN_NAME.to_string(),
                has_token: false,
            },
        },
        None => AccountState {
            logged_in: false,
            user_id: None,
            username: None,
            display_name: None,
            email: None,
            quota: 0,
            used_quota: 0,
            quota_per_unit,
            display_in_currency,
            token_name: DESKTOP_TOKEN_NAME.to_string(),
            has_token: false,
        },
    };

    let codex_home = codex_config::default_codex_home()?;
    let config = codex_config::inspect_config(&codex_home, &client.v1_base_url());

    Ok(AppSnapshot {
        platform,
        install,
        account,
        config,
        manifest_error,
    })
}

#[tauri::command]
pub async fn login(username: String, password: String) -> Result<AppSnapshot, String> {
    let client = RelayClient::new(auth::relay_base_url())?;
    let (session, _user) = client.login(&username, &password).await?;
    auth::save_session(&session)?;
    get_app_snapshot().await
}

#[tauri::command]
pub async fn send_email_code(email: String) -> Result<(), String> {
    let client = RelayClient::new(auth::relay_base_url())?;
    client.send_email_code(&email).await
}

#[tauri::command]
pub async fn register(
    username: String,
    password: String,
    email: String,
    verification_code: String,
) -> Result<AppSnapshot, String> {
    let client = RelayClient::new(auth::relay_base_url())?;
    let (session, _user) = client
        .register(&username, &password, &email, &verification_code)
        .await?;
    auth::save_session(&session)?;
    get_app_snapshot().await
}

#[tauri::command]
pub async fn logout() -> Result<(), String> {
    auth::clear_session()
}

#[tauri::command]
pub async fn redeem_code(key: String) -> Result<i64, String> {
    let session = auth::load_session().ok_or_else(|| "请先登录".to_string())?;
    let client = RelayClient::new(auth::relay_base_url())?;
    client.redeem_code(&session, &key).await
}

#[tauri::command]
pub async fn open_web_topup(app: AppHandle) -> Result<(), String> {
    let url = format!("{}/console/topup", auth::relay_base_url());
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| format!("打开浏览器失败: {e}"))
}

#[tauri::command]
pub async fn install_and_configure_codex(app: AppHandle) -> Result<ConnectivityResult, String> {
    let session = auth::load_session().ok_or_else(|| "请先登录".to_string())?;
    let platform = installer::detect_platform();
    let client = RelayClient::new(auth::relay_base_url())?;

    // Step 1: Fetch manifest
    emit_step(&app, "manifest", "running", "正在获取最新版本清单...", None);
    let manifest = match mirror::fetch_manifest(&mirror::manifest_url()).await {
        Ok(m) => m,
        Err(err) => {
            emit_step(&app, "manifest", "error", &err, None);
            return Err(err);
        }
    };
    let artifact = match manifest.artifact_for(platform) {
        Some(a) => a.clone(),
        None => {
            let err = format!("当前平台 ({}) 暂无可用安装包", platform.as_str());
            emit_step(&app, "manifest", "error", &err, None);
            return Err(err);
        }
    };
    emit_step(
        &app,
        "manifest",
        "done",
        format!("检测到最新版本 {}", manifest.version),
        None,
    );

    let current_install =
        installer::detect_install(Some(&manifest.version), artifact.requires_admin.unwrap_or(false));
    let needs_install = !current_install.installed || current_install.update_available;

    if needs_install {
        // Step 2: Download and verify SHA-256
        let cache_dir = dirs::cache_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("xygate-desktop")
            .join("downloads");
        emit_step(&app, "download", "running", "正在下载 Codex 安装包...", Some(0.0));
        let app_dl = app.clone();
        let mut last_pct = 0i32;
        let downloaded_path = mirror::download_and_verify(&artifact, &cache_dir, |done, total| {
            let pct = if total > 0 {
                (done as f64 / total as f64) * 100.0
            } else {
                0.0
            };
            let rounded = pct as i32;
            if rounded != last_pct || done == total {
                last_pct = rounded;
                emit_step(
                    &app_dl,
                    "download",
                    "running",
                    format!("正在下载 Codex 安装包 ({rounded}%)"),
                    Some(pct),
                );
            }
        })
        .await;
        let downloaded_path = match downloaded_path {
            Ok(p) => p,
            Err(err) => {
                emit_step(&app, "download", "error", &err, None);
                return Err(err);
            }
        };
        emit_step(&app, "download", "done", "安装包下载并校验 SHA-256 通过", Some(100.0));

        // Step 3: Install or update Codex
        emit_step(&app, "install", "running", "正在安装 Codex...", None);
        if let Err(err) = installer::install_package(&downloaded_path, &artifact, &manifest.version) {
            emit_step(&app, "install", "error", &err, None);
            return Err(err);
        }
        emit_step(&app, "install", "done", "Codex 安装完成", None);
    } else {
        emit_step(&app, "download", "skipped", "已是最新版本，跳过下载", Some(100.0));
        emit_step(&app, "install", "skipped", "已是最新版本，跳过安装", None);
    }

    // Step 4: Ensure API Key
    emit_step(&app, "token", "running", "正在同步专用 API Key...", None);
    let api_key = match client.ensure_codex_api_key(&session).await {
        Ok(k) => k,
        Err(err) => {
            emit_step(&app, "token", "error", &err, None);
            return Err(err);
        }
    };
    emit_step(&app, "token", "done", format!("已就绪令牌 {DESKTOP_TOKEN_NAME}"), None);

    // Step 5: Atomic config write
    emit_step(&app, "config", "running", "正在写入本地 Codex 配置...", None);
    let codex_home = codex_config::default_codex_home()?;
    if let Err(err) = codex_config::apply_config(&codex_home, &client.v1_base_url(), &api_key) {
        emit_step(&app, "config", "error", &err, None);
        return Err(err);
    }
    emit_step(&app, "config", "done", "已备份原配置并写入中转地址与密钥", None);

    // Step 6: Connectivity test
    emit_step(&app, "verify", "running", "正在检测中转站连通性...", None);
    let result = client.test_connectivity(&api_key).await;
    emit_step(
        &app,
        "verify",
        if result.ok { "done" } else { "error" },
        &result.message,
        None,
    );
    Ok(result)
}

#[tauri::command]
pub async fn sync_api_key_only() -> Result<ConnectivityResult, String> {
    let session = auth::load_session().ok_or_else(|| "请先登录".to_string())?;
    let client = RelayClient::new(auth::relay_base_url())?;
    let api_key = client.ensure_codex_api_key(&session).await?;
    let codex_home = codex_config::default_codex_home()?;
    codex_config::apply_config(&codex_home, &client.v1_base_url(), &api_key)?;
    Ok(client.test_connectivity(&api_key).await)
}

#[tauri::command]
pub async fn test_connectivity() -> Result<ConnectivityResult, String> {
    let codex_home = codex_config::default_codex_home()?;
    let api_key = codex_config::read_configured_api_key(&codex_home)
        .ok_or_else(|| "本地尚未配置 API Key".to_string())?;
    let client = RelayClient::new(auth::relay_base_url())?;
    Ok(client.test_connectivity(&api_key).await)
}

#[tauri::command]
pub async fn restore_codex_backup() -> Result<(), String> {
    let codex_home = codex_config::default_codex_home()?;
    codex_config::restore_backup(&codex_home)
}

#[tauri::command]
pub async fn launch_codex() -> Result<(), String> {
    let state = installer::detect_install(None, false);
    installer::launch_codex(&state)
}
