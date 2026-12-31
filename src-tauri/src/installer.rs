use crate::types::{ArtifactInfo, InstallMode, InstallState, PlatformId};
use std::path::Path;

pub fn detect_platform() -> PlatformId {
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    return PlatformId::MacosArm64;
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    return PlatformId::MacosX64;
    #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
    return PlatformId::WindowsArm64;
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    return PlatformId::WindowsX64;
    #[cfg(not(any(
        all(target_os = "macos", target_arch = "aarch64"),
        all(target_os = "macos", target_arch = "x86_64"),
        all(target_os = "windows", target_arch = "aarch64"),
        all(target_os = "windows", target_arch = "x86_64"),
    )))]
    return PlatformId::MacosArm64;
}

pub fn is_admin() -> bool {
    #[cfg(target_os = "windows")]
    {
        use std::process::Command;
        let script = "([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)";
        Command::new("powershell")
            .args(["-NoProfile", "-Command", script])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    }
    #[cfg(not(target_os = "windows"))]
    {
        true
    }
}

pub fn detect_install(remote_version: Option<&str>, requires_admin: bool) -> InstallState {
    let admin = is_admin();
    #[cfg(target_os = "macos")]
    {
        let candidates = [
            Some(std::path::PathBuf::from("/Applications/ChatGPT.app")),
            dirs::home_dir().map(|h| h.join("Applications").join("ChatGPT.app")),
            Some(std::path::PathBuf::from("/Applications/Codex.app")),
            dirs::home_dir().map(|h| h.join("Applications").join("Codex.app")),
        ];
        for app_path in candidates.into_iter().flatten() {
            if app_path.is_dir() && is_codex_macos_bundle(&app_path) {
                let local_version = read_macos_app_version(&app_path);
                let update_available = match (local_version.as_deref(), remote_version) {
                    (Some(local), Some(remote)) => local != remote,
                    _ => false,
                };
                return InstallState {
                    installed: true,
                    mode: InstallMode::App,
                    local_version,
                    remote_version: remote_version.map(ToOwned::to_owned),
                    install_path: Some(app_path.display().to_string()),
                    is_admin: admin,
                    requires_admin,
                    update_available,
                };
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        if let Some((ver, path)) = detect_windows_msix() {
            let update_available = match (ver.as_deref(), remote_version) {
                (Some(local), Some(remote)) => local != remote,
                _ => false,
            };
            return InstallState {
                installed: true,
                mode: InstallMode::Msix,
                local_version: ver,
                remote_version: remote_version.map(ToOwned::to_owned),
                install_path: Some(path),
                is_admin: admin,
                requires_admin,
                update_available,
            };
        }
        if let Some(local_data) = dirs::data_local_dir() {
            let portable_dir = local_data.join("Programs").join("Codex");
            let launcher = portable_dir.join("LaunchCodex.cmd");
            if launcher.exists() {
                let ver = std::fs::read_to_string(portable_dir.join("version.json"))
                    .ok()
                    .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
                    .and_then(|v| v.get("version").and_then(|x| x.as_str()).map(ToOwned::to_owned));
                let update_available = match (ver.as_deref(), remote_version) {
                    (Some(local), Some(remote)) => local != remote,
                    _ => false,
                };
                return InstallState {
                    installed: true,
                    mode: InstallMode::Portable,
                    local_version: ver,
                    remote_version: remote_version.map(ToOwned::to_owned),
                    install_path: Some(portable_dir.display().to_string()),
                    is_admin: admin,
                    requires_admin,
                    update_available,
                };
            }
        }
    }

    InstallState {
        installed: false,
        mode: InstallMode::None,
        local_version: None,
        remote_version: remote_version.map(ToOwned::to_owned),
        install_path: None,
        is_admin: admin,
        requires_admin,
        update_available: false,
    }
}

#[cfg(target_os = "macos")]
fn is_codex_macos_bundle(app_path: &Path) -> bool {
    let plist = app_path.join("Contents/Info.plist");
    if !plist.exists() {
        return false;
    }
    let output = std::process::Command::new("/usr/libexec/PlistBuddy")
        .args(["-c", "Print :CFBundleIdentifier"])
        .arg(&plist)
        .output();
    match output {
        Ok(out) if out.status.success() => {
            String::from_utf8_lossy(&out.stdout).trim() == "com.openai.codex"
        }
        _ => false,
    }
}

#[cfg(target_os = "macos")]
fn read_macos_app_version(app_path: &Path) -> Option<String> {
    let plist = app_path.join("Contents/Info.plist");
    if !plist.exists() {
        return None;
    }
    let output = std::process::Command::new("/usr/libexec/PlistBuddy")
        .args(["-c", "Print :CFBundleShortVersionString"])
        .arg(&plist)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let version = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if version.is_empty() {
        None
    } else {
        Some(version)
    }
}

#[cfg(target_os = "windows")]
fn detect_windows_msix() -> Option<(Option<String>, String)> {
    let script = r#"$p = Get-AppxPackage -Name 'OpenAI.Codex' | Select-Object -First 1; if ($p) { "$($p.Version)`t$($p.InstallLocation)" }"#;
    let output = std::process::Command::new("powershell")
        .args(["-NoProfile", "-Command", script])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let line = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if line.is_empty() {
        return None;
    }
    let mut parts = line.splitn(2, '\t');
    let version = parts.next().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let location = parts.next().unwrap_or("").trim().to_string();
    Some((version, location))
}

pub fn install_package(downloaded_path: &Path, artifact: &ArtifactInfo, target_version: &str) -> Result<String, String> {
    #[cfg(target_os = "macos")]
    {
        let _ = artifact;
        let _ = target_version;
        install_macos_dmg(downloaded_path)
    }
    #[cfg(target_os = "windows")]
    {
        if is_admin() || !artifact.requires_admin.unwrap_or(false) {
            install_windows_msix(downloaded_path)
        } else {
            install_windows_portable(downloaded_path, target_version)
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = (downloaded_path, artifact, target_version);
        Err("当前操作系统暂不支持自动安装 Codex".to_string())
    }
}

#[cfg(target_os = "macos")]
fn install_macos_dmg(dmg_path: &Path) -> Result<String, String> {
    use std::process::Command;

    let mount_dir = tempfile::tempdir().map_err(|e| format!("创建临时挂载目录失败: {e}"))?;
    let mount_path = mount_dir.path().to_path_buf();

    let attach = Command::new("hdiutil")
        .args(["attach", "-nobrowse", "-readonly", "-mountpoint"])
        .arg(&mount_path)
        .arg(dmg_path)
        .output()
        .map_err(|e| format!("挂载 DMG 失败: {e}"))?;
    if !attach.status.success() {
        return Err(format!(
            "挂载 DMG 失败: {}",
            String::from_utf8_lossy(&attach.stderr).trim()
        ));
    }

    let result = (|| -> Result<String, String> {
        let mut src_app = None;
        for entry in std::fs::read_dir(&mount_path).map_err(|e| format!("读取 DMG 内容失败: {e}"))? {
            let entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("app") {
                src_app = Some(path);
                break;
            }
        }
        let src_app = src_app.ok_or_else(|| "DMG 中未找到 .app 应用".to_string())?;
        let app_name = src_app
            .file_name()
            .ok_or_else(|| "无效的应用名称".to_string())?;

        // Prefer /Applications; fall back to ~/Applications if not writable.
        let system_apps = Path::new("/Applications");
        let target_root = if is_dir_writable(system_apps) {
            system_apps.to_path_buf()
        } else {
            let user_apps = dirs::home_dir()
                .ok_or_else(|| "无法定位用户主目录".to_string())?
                .join("Applications");
            std::fs::create_dir_all(&user_apps)
                .map_err(|e| format!("创建 ~/Applications 失败: {e}"))?;
            user_apps
        };

        let app_name_str = app_name.to_string_lossy();
        let target_app = target_root.join(app_name);
        let staging_app = target_root.join(format!(".xygate-staging-{app_name_str}"));
        let old_app = target_root.join(format!(".xygate-old-{app_name_str}"));
        let _ = std::fs::remove_dir_all(&staging_app);
        let _ = std::fs::remove_dir_all(&old_app);

        let ditto = Command::new("ditto")
            .arg(&src_app)
            .arg(&staging_app)
            .output()
            .map_err(|e| format!("复制应用失败: {e}"))?;
        if !ditto.status.success() {
            let _ = std::fs::remove_dir_all(&staging_app);
            return Err(format!(
                "复制应用失败: {}",
                String::from_utf8_lossy(&ditto.stderr).trim()
            ));
        }

        if target_app.exists() {
            std::fs::rename(&target_app, &old_app)
                .map_err(|e| format!("备份旧版应用失败: {e}"))?;
            if let Err(e) = std::fs::rename(&staging_app, &target_app) {
                let _ = std::fs::rename(&old_app, &target_app);
                return Err(format!("切换新版应用失败: {e}"));
            }
            let _ = std::fs::remove_dir_all(&old_app);
        } else {
            std::fs::rename(&staging_app, &target_app)
                .map_err(|e| format!("安装应用失败: {e}"))?;
        }

        Ok(target_app.display().to_string())
    })();

    let _ = Command::new("hdiutil")
        .args(["detach", "-force"])
        .arg(&mount_path)
        .output();

    result
}

#[cfg(target_os = "macos")]
fn is_dir_writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".xygate-write-test-{}", std::process::id()));
    match std::fs::File::create(&probe) {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

#[cfg(target_os = "windows")]
fn install_windows_msix(msix_path: &Path) -> Result<String, String> {
    let path_str = msix_path.display().to_string().replace('\'', "''");
    let script = format!("Add-AppxPackage -Path '{path_str}' -ForceApplicationShutdown");
    let output = std::process::Command::new("powershell")
        .args(["-NoProfile", "-Command", &script])
        .output()
        .map_err(|e| format!("调用 Add-AppxPackage 失败: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "MSIX 安装失败: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(msix_path.display().to_string())
}

#[cfg(target_os = "windows")]
fn install_windows_portable(msix_path: &Path, target_version: &str) -> Result<String, String> {
    let local_data = dirs::data_local_dir().ok_or_else(|| "无法定位 LocalAppData".to_string())?;
    let programs_dir = local_data.join("Programs");
    let target_dir = programs_dir.join("Codex");
    let staging_dir = programs_dir.join("Codex.xygate-staging");
    let old_dir = programs_dir.join("Codex.xygate-old");

    let _ = std::fs::remove_dir_all(&staging_dir);
    let _ = std::fs::remove_dir_all(&old_dir);
    std::fs::create_dir_all(&staging_dir).map_err(|e| format!("创建便携目录失败: {e}"))?;

    let file = std::fs::File::open(msix_path).map_err(|e| format!("打开 MSIX 失败: {e}"))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("解析 MSIX 压缩包失败: {e}"))?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel_path) = entry.enclosed_name() else {
            continue;
        };
        let out_path = staging_dir.join(rel_path);
        if entry.is_dir() {
            std::fs::create_dir_all(&out_path).map_err(|e| e.to_string())?;
        } else {
            if let Some(parent) = out_path.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let mut out_file = std::fs::File::create(&out_path).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut out_file).map_err(|e| e.to_string())?;
        }
    }

    let exe_rel = if staging_dir.join("app").join("Codex.exe").exists() {
        "app\\Codex.exe"
    } else {
        "app\\ChatGPT.exe"
    };
    let launcher_content = format!(
        "@echo off\r\nsetlocal\r\nstart \"\" \"%~dp0{exe_rel}\"\r\n"
    );
    std::fs::write(staging_dir.join("LaunchCodex.cmd"), launcher_content)
        .map_err(|e| format!("写入便携启动器失败: {e}"))?;
    let version_json = serde_json::json!({ "version": target_version }).to_string();
    std::fs::write(staging_dir.join("version.json"), version_json)
        .map_err(|e| format!("写入版本信息失败: {e}"))?;

    if target_dir.exists() {
        std::fs::rename(&target_dir, &old_dir).map_err(|e| format!("备份旧版便携目录失败: {e}"))?;
        if let Err(e) = std::fs::rename(&staging_dir, &target_dir) {
            let _ = std::fs::rename(&old_dir, &target_dir);
            return Err(format!("切换新版便携目录失败: {e}"));
        }
        let _ = std::fs::remove_dir_all(&old_dir);
    } else {
        std::fs::rename(&staging_dir, &target_dir).map_err(|e| format!("落盘便携目录失败: {e}"))?;
    }

    Ok(target_dir.display().to_string())
}

pub fn launch_codex(state: &InstallState) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let target = state
            .install_path
            .as_deref()
            .unwrap_or("/Applications/Codex.app");
        let status = std::process::Command::new("open")
            .args(["-a", target])
            .status()
            .map_err(|e| format!("启动 Codex 失败: {e}"))?;
        if !status.success() {
            return Err("启动 Codex 失败".to_string());
        }
        Ok(())
    }
    #[cfg(target_os = "windows")]
    {
        match state.mode {
            InstallMode::Portable => {
                let dir = state
                    .install_path
                    .as_deref()
                    .ok_or_else(|| "未找到便携版安装路径".to_string())?;
                let launcher = Path::new(dir).join("LaunchCodex.cmd");
                std::process::Command::new("cmd")
                    .args(["/C", &launcher.display().to_string()])
                    .spawn()
                    .map_err(|e| format!("启动便携版 Codex 失败: {e}"))?;
                Ok(())
            }
            InstallMode::Msix => {
                std::process::Command::new("explorer.exe")
                    .arg("shell:AppsFolder\\OpenAI.Codex_2p2nqsd0c76g0!App")
                    .spawn()
                    .map_err(|e| format!("启动 Codex 失败: {e}"))?;
                Ok(())
            }
            _ => Err("尚未安装 Codex".to_string()),
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = state;
        Err("当前操作系统暂不支持启动 Codex".to_string())
    }
}
