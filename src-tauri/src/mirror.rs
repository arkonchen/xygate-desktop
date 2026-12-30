use crate::types::{ArtifactInfo, Manifest};
use futures_util::StreamExt;
use reqwest::header::RANGE;
use reqwest::Client;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::fs::{self, OpenOptions};
use tokio::io::AsyncWriteExt;

pub const DEFAULT_MANIFEST_URL: &str = "https://xygate.xyz/downloads/codex/latest/manifest.json";

pub fn manifest_url() -> String {
    std::env::var("XYGATE_MANIFEST_URL")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_MANIFEST_URL.to_string())
}

pub async fn fetch_manifest(url: &str) -> Result<Manifest, String> {
    let client = Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent("xygate-desktop/0.1.0")
        .build()
        .map_err(|e| format!("初始化下载客户端失败: {e}"))?;
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("拉取版本清单失败: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("拉取版本清单返回 HTTP {}", resp.status().as_u16()));
    }
    let manifest: Manifest = resp
        .json()
        .await
        .map_err(|e| format!("解析版本清单失败: {e}"))?;
    if manifest.schema_version != 1 {
        return Err(format!("不支持的清单版本: {}", manifest.schema_version));
    }
    Ok(manifest)
}

pub fn sha256_file_sync(path: &Path) -> Result<String, String> {
    use std::io::Read;
    let mut file =
        std::fs::File::open(path).map_err(|e| format!("打开校验文件失败 {}: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("读取校验文件失败 {}: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

pub fn verify_file_integrity(path: &Path, expected_sha256: &str, expected_size: u64) -> Result<(), String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("读取文件属性失败: {e}"))?;
    if expected_size > 0 && meta.len() != expected_size {
        return Err(format!(
            "文件大小不匹配: 期望 {expected_size} 字节，实际 {} 字节",
            meta.len()
        ));
    }
    let actual_sha = sha256_file_sync(path)?;
    if !actual_sha.eq_ignore_ascii_case(expected_sha256.trim()) {
        return Err(format!(
            "SHA-256 校验失败: 期望 {expected_sha256}，实际 {actual_sha}"
        ));
    }
    Ok(())
}

pub async fn download_and_verify<F>(
    artifact: &ArtifactInfo,
    cache_dir: &Path,
    mut on_progress: F,
) -> Result<PathBuf, String>
where
    F: FnMut(u64, u64),
{
    fs::create_dir_all(cache_dir)
        .await
        .map_err(|e| format!("创建下载缓存目录失败: {e}"))?;

    let final_path = cache_dir.join(&artifact.filename);
    if final_path.exists() {
        if verify_file_integrity(&final_path, &artifact.sha256, artifact.size).is_ok() {
            on_progress(artifact.size, artifact.size);
            return Ok(final_path);
        }
        let _ = fs::remove_file(&final_path).await;
    }

    let part_path = cache_dir.join(format!("{}.part", artifact.filename));
    let mut candidate_urls = Vec::with_capacity(1 + artifact.fallback_urls.len());
    candidate_urls.push(artifact.url.as_str());
    for u in &artifact.fallback_urls {
        candidate_urls.push(u.as_str());
    }

    let client = Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .user_agent("xygate-desktop/0.1.0")
        .build()
        .map_err(|e| format!("创建下载客户端失败: {e}"))?;

    let mut last_error = String::new();
    for url in candidate_urls {
        match download_from_url(&client, url, &part_path, artifact, &mut on_progress).await {
            Ok(()) => {
                if let Err(err) = verify_file_integrity(&part_path, &artifact.sha256, artifact.size) {
                    let _ = fs::remove_file(&part_path).await;
                    last_error = err;
                    continue;
                }
                if final_path.exists() {
                    let _ = fs::remove_file(&final_path).await;
                }
                fs::rename(&part_path, &final_path)
                    .await
                    .map_err(|e| format!("原子落盘安装包失败: {e}"))?;
                return Ok(final_path);
            }
            Err(err) => {
                last_error = err;
            }
        }
    }

    Err(format!("下载安装包失败: {last_error}"))
}

async fn download_from_url<F>(
    client: &Client,
    url: &str,
    part_path: &Path,
    artifact: &ArtifactInfo,
    on_progress: &mut F,
) -> Result<(), String>
where
    F: FnMut(u64, u64),
{
    let existing_len = fs::metadata(part_path).await.map(|m| m.len()).unwrap_or(0);
    let mut req = client.get(url);
    if existing_len > 0 && existing_len < artifact.size {
        req = req.header(RANGE, format!("bytes={existing_len}-"));
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("请求 {url} 失败: {e}"))?;
    let status = resp.status();
    if status.as_u16() == 416 && existing_len == artifact.size {
        on_progress(existing_len, artifact.size);
        return Ok(());
    }
    if !status.is_success() {
        return Err(format!("下载源返回 HTTP {}", status.as_u16()));
    }

    let resume = status.as_u16() == 206 && existing_len > 0;
    let mut file = if resume {
        OpenOptions::new()
            .append(true)
            .open(part_path)
            .await
            .map_err(|e| format!("打开断点文件失败: {e}"))?
    } else {
        OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(part_path)
            .await
            .map_err(|e| format!("创建临时下载文件失败: {e}"))?
    };

    let mut downloaded = if resume { existing_len } else { 0 };
    let total = artifact.size;
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let bytes = chunk.map_err(|e| format!("读取下载流中断: {e}"))?;
        file.write_all(&bytes)
            .await
            .map_err(|e| format!("写入下载文件失败: {e}"))?;
        downloaded += bytes.len() as u64;
        on_progress(downloaded, total);
    }
    file.flush()
        .await
        .map_err(|e| format!("刷新下载文件失败: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::tempdir;

    #[test]
    fn verifies_matching_sha256_and_rejects_mismatch() {
        let dir = tempdir().unwrap();
        let file_path = dir.path().join("sample.bin");
        let payload = b"xygate-test-installer-bytes";
        let mut f = std::fs::File::create(&file_path).unwrap();
        f.write_all(payload).unwrap();

        let digest = sha256_file_sync(&file_path).unwrap();
        assert!(verify_file_integrity(&file_path, &digest, payload.len() as u64).is_ok());
        assert!(verify_file_integrity(&file_path, &"0".repeat(64), payload.len() as u64).is_err());
        assert!(verify_file_integrity(&file_path, &digest, 999).is_err());
    }
}
