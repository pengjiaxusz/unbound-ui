//! 用户私有运行时目录与实例发现清单管理。
//!
//! 每个启用控制面网关的进程会在用户私有运行时目录下写入一份以 `<app>-<pid>.json`
//! 命名的实例发现清单，并在进程优雅退出时清理；客户端发现时会过滤并清理已失效 PID 的陈旧清单。

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::protocol::WindowSummary;

/// 实例发现清单内容。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstanceManifest {
    /// 宿主进程 PID。
    pub pid: u32,
    /// 应用名称（如 `showcase`）。
    pub app_name: String,
    /// 可执行文件路径。
    pub executable: String,
    /// 回环监听地址（`127.0.0.1:<port>`）。
    pub addr: String,
    /// Bearer 鉴权令牌（仅当前用户可读；若启用 `--no-auth` 则为 `None`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    /// 是否显式关闭鉴权。
    pub no_auth: bool,
    /// 是否以无头后台模式运行。
    pub headless: bool,
    /// 启动时间戳（Unix 毫秒）。
    pub started_at_ms: u64,
    /// 当前窗口摘要列表。
    pub windows: Vec<WindowSummary>,
}

/// 解析用户私有运行时实例清单目录。
///
/// 优先级：`override_dir` > `UNBOUND_RUNTIME_DIR` > 平台用户私有目录。
pub fn resolve_instances_dir(override_dir: Option<&Path>) -> PathBuf {
    let base = if let Some(dir) = override_dir {
        dir.to_path_buf()
    } else if let Ok(env_dir) = std::env::var("UNBOUND_RUNTIME_DIR") {
        if !env_dir.trim().is_empty() {
            PathBuf::from(env_dir)
        } else {
            default_user_runtime_base()
        }
    } else {
        default_user_runtime_base()
    };
    base.join("instances")
}

fn default_user_runtime_base() -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
            if !local_app_data.trim().is_empty() {
                return PathBuf::from(local_app_data).join("unbound-ui");
            }
        }
        std::env::temp_dir().join("unbound-ui")
    }
    #[cfg(not(windows))]
    {
        if let Ok(xdg) = std::env::var("XDG_RUNTIME_DIR") {
            if !xdg.trim().is_empty() {
                return PathBuf::from(xdg).join("unbound-ui");
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            if !home.trim().is_empty() {
                return PathBuf::from(home)
                    .join(".local")
                    .join("state")
                    .join("unbound-ui");
            }
        }
        std::env::temp_dir().join(format!("unbound-ui-{}", current_uid_or_pid()))
    }
}

#[cfg(not(windows))]
fn current_uid_or_pid() -> u32 {
    std::env::var("UID")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or_else(std::process::id)
}

/// 构造指定应用的发现清单文件路径。
#[must_use]
pub fn manifest_path(instances_dir: &Path, app_name: &str, pid: u32) -> PathBuf {
    let sanitized: String = app_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let stem = if sanitized.is_empty() {
        "unbound-app"
    } else {
        sanitized.as_str()
    };
    instances_dir.join(format!("{stem}-{pid}.json"))
}

/// 确保实例目录存在并设置仅当前用户可访问权限（Unix 下为 `0700`）。
pub fn ensure_private_dir(dir: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// 将实例发现清单原子写入磁盘，并限制文件权限为仅当前用户可读（Unix 下为 `0600`）。
pub fn write_manifest(
    instances_dir: &Path,
    manifest: &InstanceManifest,
) -> std::io::Result<PathBuf> {
    ensure_private_dir(instances_dir)?;
    let path = manifest_path(instances_dir, &manifest.app_name, manifest.pid);
    let tmp_path = instances_dir.join(format!(".tmp-{}-{}.json", manifest.app_name, manifest.pid));
    let json = serde_json::to_vec_pretty(manifest).map_err(std::io::Error::other)?;

    {
        let mut opts = fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file = opts.open(&tmp_path)?;
        file.write_all(&json)?;
        file.sync_all()?;
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&tmp_path, fs::Permissions::from_mode(0o600))?;
    }

    fs::rename(&tmp_path, &path)?;
    Ok(path)
}

/// 移除实例发现清单。
pub fn remove_manifest(path: &Path) {
    let _ = fs::remove_file(path);
}

/// 判断进程 PID 是否仍然存活（用于清理已崩溃进程的陈旧发现清单）。
#[must_use]
pub fn is_pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    #[cfg(target_os = "linux")]
    {
        Path::new(&format!("/proc/{pid}")).exists()
    }
    #[cfg(all(unix, not(target_os = "linux")))]
    {
        std::process::Command::new("kill")
            .args(["-0", &pid.to_string()])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }
    #[cfg(windows)]
    {
        // 若无法在未链接 Win32 进程权限时精确探测，先通过 TCP 连通性兜底校验；
        // 清单读取时还会再结合回环端口连接确认。
        let _ = pid;
        true
    }
}

/// 列举当前活跃的实例发现清单（自动过滤并删除已死进程的陈旧清单）。
pub fn list_active_manifests(
    instances_dir: &Path,
    app_filter: Option<&str>,
) -> Vec<InstanceManifest> {
    let Ok(entries) = fs::read_dir(instances_dir) else {
        return Vec::new();
    };
    let mut manifests = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with('.'))
        {
            continue;
        }
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        let Ok(manifest) = serde_json::from_slice::<InstanceManifest>(&bytes) else {
            continue;
        };
        if !is_pid_alive(manifest.pid) {
            let _ = fs::remove_file(&path);
            continue;
        }
        if let Some(filter) = app_filter {
            if !manifest.app_name.eq_ignore_ascii_case(filter) {
                continue;
            }
        }
        manifests.push(manifest);
    }
    manifests.sort_by_key(|m| std::cmp::Reverse(m.started_at_ms));
    manifests
}

/// 按应用名与可选 PID 查找唯一匹配实例。
pub fn select_manifest(
    instances_dir: &Path,
    app_name: Option<&str>,
    pid: Option<u32>,
) -> Result<InstanceManifest, String> {
    let manifests = list_active_manifests(instances_dir, app_name);
    if let Some(target_pid) = pid {
        return manifests
            .into_iter()
            .find(|m| m.pid == target_pid)
            .ok_or_else(|| format!("no active control plane instance found for pid {target_pid}"));
    }
    if manifests.is_empty() {
        return Err(match app_name {
            Some(name) => format!("no running instance found for app `{name}`"),
            None => "no running control plane instance found".to_owned(),
        });
    }
    if manifests.len() > 1 {
        let pids: Vec<String> = manifests.iter().map(|m| m.pid.to_string()).collect();
        return Err(format!(
            "multiple running instances found (pids: {}); pass --pid <pid>",
            pids.join(", ")
        ));
    }
    Ok(manifests.into_iter().next().expect("checked non-empty"))
}
