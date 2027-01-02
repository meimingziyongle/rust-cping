//! 更新检查与自更新（B 方案：启动轮询一次 → 关于页手动更新 → 下载校验 → 提示替换）。
//!
//! 离线优先原则：
//! - 只在程序启动后后台检查一次，失败静默忽略，不影响任何离线功能；
//! - 只有用户在「关于」里点击「立即更新」才会下载，绝不自动下载；
//! - 不引入后台轮询、遥测或第三方服务，只请求 GitHub Releases 的本仓库地址。

use eframe::egui;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub(crate) const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
/// 最新 Release 的 GitHub API 地址（仓库固定）。
const LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/meimingziyongle/rust-cping/releases/latest";
/// 只接受主程序这一个发布资产，避免误替换成其它文件。
const ASSET_NAME: &str = "rscping-gui.exe";
/// 发行说明展示上限（避免过长的更新说明撑爆关于窗口）。
const NOTES_MAX_LINES: usize = 6;
const NOTES_MAX_CHARS: usize = 420;

/// 一次可用更新的信息。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct UpdateInfo {
    /// 去掉 `v` 前缀的版本号，例如 `0.4.0`。
    pub version: String,
    /// 清理后的发行说明（纯文本，最多 [`NOTES_MAX_LINES`] 行）。
    pub notes: String,
    /// `rscping-gui.exe` 的下载地址。
    pub url: String,
    /// 资产字节数（0 表示未知）。
    pub size: u64,
    /// GitHub 提供的 `sha256:...` 摘要（旧资产可能没有）。
    pub digest: Option<String>,
}

/// 更新流程状态机。
#[derive(Clone, Debug)]
pub(crate) enum UpdateStatus {
    /// 正在检查（仅启动后的一小段时间）。
    Checking,
    /// 已是最新版本。
    UpToDate,
    /// 未获取到更新信息（离线 / 超时 / 限流）：界面只做中性提示，不报错。
    Unavailable,
    /// 发现新版本，等待用户点击「立即更新」。
    Available(UpdateInfo),
    /// 正在下载更新包。
    Downloading { info: UpdateInfo, downloaded: u64 },
    /// 更新包已下载并校验通过，等待用户确认替换。
    Ready { info: UpdateInfo, file: PathBuf },
    /// 下载或校验失败，可在关于页重试。
    Failed { info: UpdateInfo, message: String },
}

impl UpdateStatus {
    /// 是否有待用户处理的更新（用于「关于」入口红点与关于页 logo 提示）。
    pub(crate) fn pending(&self) -> bool {
        matches!(
            self,
            Self::Available(_)
                | Self::Downloading { .. }
                | Self::Ready { .. }
                | Self::Failed { .. }
        )
    }
}

/// 跨线程共享的更新状态持有者：后台线程写，UI 线程读。
pub(crate) struct Updater {
    ctx: egui::Context,
    status: Mutex<UpdateStatus>,
}

impl Updater {
    pub(crate) fn new(ctx: &egui::Context) -> Self {
        Self {
            ctx: ctx.clone(),
            status: Mutex::new(UpdateStatus::UpToDate),
        }
    }

    fn set(&self, st: UpdateStatus) {
        if let Ok(mut guard) = self.status.lock() {
            *guard = st;
        }
        // 后台线程状态变化后唤醒界面重绘（空闲时不会额外刷帧）。
        self.ctx.request_repaint();
    }

    pub(crate) fn status(&self) -> UpdateStatus {
        self.status
            .lock()
            .map(|g| g.clone())
            .unwrap_or(UpdateStatus::Unavailable)
    }

    /// 启动时自动调用一次，也可由用户在关于页点击版本号手动触发：
    /// 在后台线程检查是否有新版本，不阻塞界面、不重试。
    /// 已有检查/下载在途时不重复发起，避免打断进行中的流程。
    pub(crate) fn spawn_check(self: &Arc<Self>) {
        if matches!(
            self.status(),
            UpdateStatus::Checking | UpdateStatus::Downloading { .. } | UpdateStatus::Ready { .. }
        ) {
            return;
        }
        self.set(UpdateStatus::Checking);
        let this = Arc::clone(self);
        std::thread::spawn(move || {
            let st = match check_latest() {
                Ok(Some(info)) => UpdateStatus::Available(info),
                Ok(None) => UpdateStatus::UpToDate,
                Err(_) => UpdateStatus::Unavailable,
            };
            this.set(st);
        });
    }

    /// 用户在关于页点击「立即更新」后调用：下载并校验更新包（可重试）。
    pub(crate) fn start_download(self: &Arc<Self>) {
        let info = match self.status() {
            UpdateStatus::Available(info) | UpdateStatus::Failed { info, .. } => info,
            _ => return,
        };
        self.set(UpdateStatus::Downloading {
            info: info.clone(),
            downloaded: 0,
        });
        let this = Arc::clone(self);
        std::thread::spawn(move || {
            let outcome = download_and_verify(&info, &this);
            match outcome {
                Ok(file) => this.set(UpdateStatus::Ready { info, file }),
                Err(message) => this.set(UpdateStatus::Failed { info, message }),
            }
        });
    }
}

/// 检查最新 Release；有新版本返回 `Some(info)`，已是最新返回 `None`。
fn check_latest() -> Result<Option<UpdateInfo>, String> {
    let body = http::get(
        LATEST_RELEASE_API,
        Some("Accept: application/vnd.github+json\r\n"),
        1024 * 1024,
    )?;
    parse_release(&body, APP_VERSION)
}

/// 从 GitHub `releases/latest` 的 JSON 中解析更新信息（纯函数，便于单测）。
fn parse_release(body: &[u8], current_version: &str) -> Result<Option<UpdateInfo>, String> {
    let value: serde_json::Value =
        serde_json::from_slice(body).map_err(|e| format!("更新信息解析失败：{e}"))?;
    let tag = value
        .get("tag_name")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| "更新信息缺少版本号".to_string())?;
    let version = tag.trim().trim_start_matches(['v', 'V']).to_string();
    if !is_newer(&version, current_version) {
        return Ok(None);
    }
    let asset = value
        .get("assets")
        .and_then(serde_json::Value::as_array)
        .and_then(|assets| {
            assets.iter().find(|a| {
                a.get("name").and_then(serde_json::Value::as_str) == Some(ASSET_NAME)
            })
        })
        .ok_or_else(|| "更新资产中缺少 rscping-gui.exe".to_string())?;
    let url = asset
        .get("browser_download_url")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| "更新资产缺少下载地址".to_string())?
        .to_string();
    let size = asset.get("size").and_then(serde_json::Value::as_u64).unwrap_or(0);
    let digest = asset
        .get("digest")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);
    let notes = clean_notes(
        value
            .get("body")
            .and_then(serde_json::Value::as_str)
            .unwrap_or(""),
    );
    Ok(Some(UpdateInfo {
        version,
        notes,
        url,
        size,
        digest,
    }))
}

/// 比较 `major.minor.patch`；`latest` 比 `current` 新则返回 `true`。
fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_semver(latest), parse_semver(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

fn parse_semver(v: &str) -> Option<(u64, u64, u64)> {
    let core = v.trim().trim_start_matches(['v', 'V']);
    let core = core.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

/// 把 Release 正文整理成适合小窗口展示的纯文本：去掉 markdown 记号、折叠空行、截断。
fn clean_notes(body: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    for raw in body.lines() {
        let mut line = raw.trim().to_string();
        if line.is_empty() {
            continue;
        }
        // 跳过一级/二级标题里的版本号行（关于窗口已单独显示版本）。
        let hadhes = line.chars().take_while(|c| *c == '#').count();
        if hadhes > 0 {
            line = line[hadhes..].trim().to_string();
            if line.starts_with('v') && line[1..].chars().next().is_some_and(|c| c.is_ascii_digit())
            {
                continue;
            }
        }
        if let Some(rest) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            line = format!("· {}", rest.trim());
        }
        line = line.replace("**", "").replace('`', "");
        if line.is_empty() {
            continue;
        }
        lines.push(line);
    }
    let mut out = String::new();
    for line in lines.iter().take(NOTES_MAX_LINES) {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(line);
    }
    let truncated = lines.len() > NOTES_MAX_LINES || out.chars().count() > NOTES_MAX_CHARS;
    if out.chars().count() > NOTES_MAX_CHARS {
        out = out.chars().take(NOTES_MAX_CHARS).collect();
    }
    if truncated {
        out.push('…');
    }
    out
}

/// 更新包下载目录：`%LOCALAPPDATA%\rscping\update`，退化到 `%TEMP%`。
fn update_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("TEMP").map(PathBuf::from))
        .unwrap_or_else(std::env::temp_dir);
    base.join("rscping").join("update")
}

/// 下载更新包并校验大小 / SHA-256，成功后返回本地文件路径。
fn download_and_verify(info: &UpdateInfo, updater: &Arc<Updater>) -> Result<PathBuf, String> {
    let dir = update_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("无法创建更新目录：{e}"))?;
    let dest = dir.join(format!("rscping-gui-{}.exe", info.version));

    let mut last_report = std::time::Instant::now();
    let result = http::download(
        &info.url,
        Some("Accept: application/octet-stream\r\n"),
        &dest,
        &mut |downloaded| {
            // 进度回传限频，避免刷爆界面重绘。
            if last_report.elapsed() >= std::time::Duration::from_millis(120) {
                last_report = std::time::Instant::now();
                updater.set(UpdateStatus::Downloading {
                    info: info.clone(),
                    downloaded,
                });
            }
        },
    );
    let downloaded = result?;
    if info.size > 0 && downloaded != info.size {
        let _ = std::fs::remove_file(&dest);
        return Err(format!(
            "更新包大小不符（期望 {} 字节，实际 {} 字节）",
            info.size, downloaded
        ));
    }
    if let Some(expected) = info.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")) {
        let actual = sha256_file(&dest)?;
        if !actual.eq_ignore_ascii_case(expected.trim()) {
            let _ = std::fs::remove_file(&dest);
            return Err("更新包校验失败（SHA-256 不匹配），已丢弃".to_string());
        }
    }
    Ok(dest)
}

fn sha256_file(path: &Path) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut file = std::fs::File::open(path).map_err(|e| format!("无法读取更新包：{e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("读取更新包失败：{e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// 定位当前 exe，并去掉 Windows `\\?\` 扩展前缀，方便重命名与展示。
fn current_exe() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("无法定位当前程序：{e}"))?;
    let text = exe.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\")
        && !rest.starts_with("UNC\\")
    {
        return Ok(PathBuf::from(rest.to_string()));
    }
    Ok(exe)
}

/// 启动时清理上次更新留下的 `*.old`（旧版本程序本体）。
///
/// 新进程刚被拉起时旧进程可能还在退出，文件仍被占用，因此后台短暂重试几次。
pub(crate) fn cleanup_leftovers() {
    let Ok(exe) = current_exe() else {
        return;
    };
    let mut old = exe.into_os_string();
    old.push(".old");
    let old = PathBuf::from(old);
    if !old.exists() {
        return;
    }
    std::thread::spawn(move || {
        for _ in 0..20 {
            if std::fs::remove_file(&old).is_ok() || !old.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(400));
        }
    });
}

/// 用已下载的新版本替换当前程序并启动新进程；调用方随后应立即退出。
///
/// 步骤：正在运行的 exe 可以在 Windows 上重命名 → 新文件拷到原路径 → 拉起新进程并带 `--updated`。
/// 任何一步失败都会尽量回滚并返回可读错误，由关于页提示用户。
pub(crate) fn apply_and_restart(new_file: &Path) -> Result<(), String> {
    if !new_file.is_file() {
        return Err("更新包不存在，请重新下载".to_string());
    }
    let exe = current_exe()?;
    let mut old = exe.clone().into_os_string();
    old.push(".old");
    let old = PathBuf::from(old);
    let _ = std::fs::remove_file(&old);

    std::fs::rename(&exe, &old)
        .map_err(|e| format!("无法重命名当前程序（请检查写入权限或杀毒软件拦截）：{e}"))?;
    if let Err(e) = std::fs::copy(new_file, &exe) {
        let _ = std::fs::rename(&old, &exe);
        return Err(format!("无法写入新版本：{e}"));
    }
    match std::process::Command::new(&exe).arg("--updated").spawn() {
        Ok(_) => {
            let _ = std::fs::remove_file(new_file);
            Ok(())
        }
        Err(e) => {
            let _ = std::fs::remove_file(&exe);
            let _ = std::fs::rename(&old, &exe);
            Err(format!("启动新版本失败：{e}"))
        }
    }
}

// ---------------------------------------------------------------------------
// HTTP：用系统自带的 WinHTTP（schannel TLS，走系统代理），不引入额外 TLS 依赖
// ---------------------------------------------------------------------------
mod http {
    use std::ffi::c_void;
    use std::path::Path;
    use std::ptr;

    #[cfg(windows)]
    use windows_sys::Win32::Networking::WinHttp::{
        WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
        WINHTTP_FLAG_SECURE, WINHTTP_OPTION_REDIRECT_POLICY,
        WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP, WINHTTP_QUERY_FLAG_NUMBER,
        WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen,
        WinHttpOpenRequest, WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData,
        WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts,
    };

    /// 检查 / 下载整体的超时（毫秒）：解析、连接、发送、接收。
    const TIMEOUTS: (i32, i32, i32, i32) = (3000, 3000, 5000, 8000);

    /// 发起 GET 请求并把响应体按块交给 `on_chunk`；仅接受 HTTP 200。
    pub(super) fn fetch(
        url: &str,
        headers: Option<&str>,
        on_chunk: &mut dyn FnMut(&[u8]) -> Result<(), String>,
    ) -> Result<(), String> {
        #[cfg(not(windows))]
        {
            let _ = (url, headers, on_chunk);
            Err("仅支持 Windows".to_string())
        }

        #[cfg(windows)]
        {
            let (host, port, path, secure) = parse_url(url)?;
            let session = open_session()?;
            let host_w = wide(&host);
            let conn = unsafe { WinHttpConnect(session.0, host_w.as_ptr(), port, 0) };
            if conn.is_null() {
                return Err(os_err("连接更新服务器失败"));
            }
            let conn = Handle(conn);

            let verb = wide("GET");
            let path_w = wide(&path);
            let accept: [*const u16; 1] = [ptr::null()];
            let flags = if secure { WINHTTP_FLAG_SECURE } else { 0 };
            let req = unsafe {
                WinHttpOpenRequest(
                    conn.0,
                    verb.as_ptr(),
                    path_w.as_ptr(),
                    ptr::null(),
                    ptr::null(),
                    accept.as_ptr(),
                    flags,
                )
            };
            if req.is_null() {
                return Err(os_err("创建更新请求失败"));
            }
            let req = Handle(req);

            if secure {
                // 允许跨主机重定向（GitHub 资产会 302 到 objects.githubusercontent.com），
                // 但禁止从 https 降级到 http。
                let policy: u32 = WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP;
                unsafe {
                    WinHttpSetOption(
                        req.0,
                        WINHTTP_OPTION_REDIRECT_POLICY,
                        (&policy as *const u32).cast(),
                        std::mem::size_of::<u32>() as u32,
                    );
                }
            }

            let hdr_w = wide(headers.unwrap_or(""));
            let (hdr_ptr, hdr_len) = match headers {
                Some(h) if !h.is_empty() => (hdr_w.as_ptr(), u32::MAX),
                _ => (ptr::null(), 0),
            };
            if unsafe {
                WinHttpSendRequest(req.0, hdr_ptr, hdr_len, ptr::null(), 0, 0, 0)
            } == 0
            {
                return Err(os_err("发送更新请求失败"));
            }
            if unsafe { WinHttpReceiveResponse(req.0, ptr::null_mut()) } == 0 {
                return Err(os_err("接收更新响应失败"));
            }

            let mut status: u32 = 0;
            let mut len: u32 = std::mem::size_of::<u32>() as u32;
            let ok = unsafe {
                WinHttpQueryHeaders(
                    req.0,
                    WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                    ptr::null(),
                    (&mut status as *mut u32).cast(),
                    &mut len,
                    ptr::null_mut(),
                )
            };
            if ok == 0 {
                return Err(os_err("读取更新响应状态失败"));
            }
            if status != 200 {
                return Err(format!("更新服务器返回 HTTP {status}"));
            }

            let mut buf = vec![0u8; 32 * 1024];
            loop {
                let mut avail: u32 = 0;
                if unsafe { WinHttpQueryDataAvailable(req.0, &mut avail) } == 0 {
                    return Err(os_err("读取更新数据失败"));
                }
                if avail == 0 {
                    break;
                }
                while avail > 0 {
                    let want = avail.min(buf.len() as u32);
                    let mut got: u32 = 0;
                    if unsafe {
                        WinHttpReadData(req.0, buf.as_mut_ptr().cast(), want, &mut got)
                    } == 0
                    {
                        return Err(os_err("读取更新数据失败"));
                    }
                    if got == 0 {
                        return Ok(());
                    }
                    on_chunk(&buf[..got as usize])?;
                    avail -= got;
                }
            }
            Ok(())
        }
    }

    /// 下载完整响应到内存（带大小上限）。
    pub(super) fn get(url: &str, headers: Option<&str>, cap: usize) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        fetch(url, headers, &mut |chunk| {
            if out.len() + chunk.len() > cap {
                return Err("更新信息过大".to_string());
            }
            out.extend_from_slice(chunk);
            Ok(())
        })?;
        Ok(out)
    }

    /// 流式下载到文件；失败时清理半成品。返回实际字节数。
    pub(super) fn download(
        url: &str,
        headers: Option<&str>,
        dest: &Path,
        on_progress: &mut dyn FnMut(u64),
    ) -> Result<u64, String> {
        use std::io::Write;
        let mut file = std::fs::File::create(dest).map_err(|e| format!("无法创建更新文件：{e}"))?;
        let mut total: u64 = 0;
        let result = fetch(url, headers, &mut |chunk| {
            file.write_all(chunk)
                .map_err(|e| format!("写入更新文件失败：{e}"))?;
            total += chunk.len() as u64;
            on_progress(total);
            Ok(())
        });
        match result {
            Ok(()) => {
                let _ = file.flush();
                Ok(total)
            }
            Err(e) => {
                drop(file);
                let _ = std::fs::remove_file(dest);
                Err(e)
            }
        }
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// 解析 URL（仅 https；单测编译时额外允许本机 http，用于本地回环集成测试）。
    fn parse_url(url: &str) -> Result<(String, u16, String, bool), String> {
        if let Some(rest) = url.strip_prefix("https://") {
            let (host, port, path) = split_host(rest)?;
            return Ok((host, port.unwrap_or(443), path, true));
        }
        #[cfg(test)]
        if let Some(rest) = url.strip_prefix("http://") {
            let (host, port, path) = split_host(rest)?;
            return Ok((host, port.unwrap_or(80), path, false));
        }
        Err("不支持的更新地址".to_string())
    }

    fn split_host(rest: &str) -> Result<(String, Option<u16>, String), String> {
        let (hostport, path) = match rest.find('/') {
            Some(i) => (&rest[..i], rest[i..].to_string()),
            None => (rest, "/".to_string()),
        };
        let (host, port) = match hostport.rsplit_once(':') {
            Some((h, p)) => (
                h,
                Some(p.parse::<u16>().map_err(|_| "无效的更新地址端口".to_string())?),
            ),
            None => (hostport, None),
        };
        if host.is_empty() || host.contains(['@', ' ', '\r', '\n']) {
            return Err("无效的更新地址".to_string());
        }
        Ok((host.to_string(), port, path))
    }

    fn os_err(context: &str) -> String {
        let err = std::io::Error::last_os_error();
        format!("{context}（{err}）")
    }

    #[cfg(windows)]
    struct Handle(*mut c_void);

    #[cfg(windows)]
    impl Drop for Handle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    WinHttpCloseHandle(self.0);
                }
            }
        }
    }

    #[cfg(windows)]
    fn open_session() -> Result<Handle, String> {
        let agent = wide(concat!("rscping-updater/", env!("CARGO_PKG_VERSION")));
        // 优先自动代理（Win8.1+ 系统代理 / PAC），老系统退回默认代理设置。
        for access in [
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
        ] {
            let h = unsafe { WinHttpOpen(agent.as_ptr(), access, ptr::null(), ptr::null(), 0) };
            if !h.is_null() {
                let (resolve, connect, send, receive) = TIMEOUTS;
                unsafe { WinHttpSetTimeouts(h, resolve, connect, send, receive) };
                return Ok(Handle(h));
            }
        }
        Err(os_err("初始化更新会话失败"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    const SAMPLE: &str = r###"{
      "tag_name": "v0.4.0",
      "name": "v0.4.0",
      "body": "## v0.4.0\n\n### 新增\n- 自动更新：关于页可一键更新\n- 修复 **主页** 卡顿 `hover`\n\n### 其他\n- 细节打磨\n- 文档更新\n- 遥测移除\n- 依赖升级\n",
      "assets": [
        {"name": "rscping-cli.exe", "browser_download_url": "https://example.invalid/rscping-cli.exe", "size": 100},
        {"name": "rscping-gui.exe", "browser_download_url": "https://example.invalid/rscping-gui.exe", "size": 1234567, "digest": "sha256:abcd"},
        {"name": "rscping-windows-x86_64.zip", "browser_download_url": "https://example.invalid/x.zip", "size": 200}
      ]
    }"###;

    #[test]
    fn version_compare_handles_v_prefix_and_suffix() {
        assert!(is_newer("0.4.0", "0.3.1"));
        assert!(is_newer("v0.10.0", "0.9.9"));
        assert!(is_newer("1.0.0", "0.99.99"));
        assert!(!is_newer("0.3.1", "0.3.1"));
        assert!(!is_newer("0.3.0", "0.3.1"));
        assert!(is_newer("0.4.0-rc1", "0.3.1"));
        assert!(!is_newer("abc", "0.3.1"));
        assert!(!is_newer("0.4", "0.3.1"));
    }

    #[test]
    fn parse_release_picks_gui_asset_when_newer() {
        let info = parse_release(SAMPLE.as_bytes(), "0.3.1").unwrap().unwrap();
        assert_eq!(info.version, "0.4.0");
        assert_eq!(info.url, "https://example.invalid/rscping-gui.exe");
        assert_eq!(info.size, 1_234_567);
        assert_eq!(info.digest.as_deref(), Some("sha256:abcd"));
        assert!(info.notes.starts_with("新增\n· 自动更新：关于页可一键更新"));
        assert!(info.notes.contains("· 修复 主页 卡顿 hover"));
        assert!(info.notes.ends_with('…'), "notes 超过 6 行应截断：{}", info.notes);
        assert!(!info.notes.contains('`'));
        assert!(!info.notes.contains("**"));
    }

    #[test]
    fn parse_release_returns_none_when_not_newer() {
        assert!(parse_release(SAMPLE.as_bytes(), "0.4.0").unwrap().is_none());
        assert!(parse_release(SAMPLE.as_bytes(), "0.5.0").unwrap().is_none());
    }

    #[test]
    fn parse_release_rejects_missing_gui_asset() {
        let body = r#"{"tag_name":"v9.9.9","assets":[{"name":"other.exe"}]}"#;
        assert!(parse_release(body.as_bytes(), "0.3.1").is_err());
        assert!(parse_release(b"not json", "0.3.1").is_err());
    }

    #[test]
    fn pending_flag_matches_states() {
        assert!(!UpdateStatus::Checking.pending());
        assert!(!UpdateStatus::UpToDate.pending());
        assert!(!UpdateStatus::Unavailable.pending());
        let info = parse_release(SAMPLE.as_bytes(), "0.3.1").unwrap().unwrap();
        assert!(UpdateStatus::Available(info.clone()).pending());
        assert!(UpdateStatus::Downloading { info: info.clone(), downloaded: 1 }.pending());
        assert!(UpdateStatus::Ready { info: info.clone(), file: PathBuf::from("x") }.pending());
        assert!(UpdateStatus::Failed { info, message: "x".into() }.pending());
    }

    #[test]
    fn sha256_matches_known_vector() {
        let path = std::env::temp_dir().join("rscping-sha256-test.bin");
        std::fs::write(&path, b"abc").unwrap();
        assert_eq!(
            sha256_file(&path).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let _ = std::fs::remove_file(&path);
    }

    /// 极简回环 HTTP 服务：顺序响应若干条固定路由，用于验证 WinHTTP 拉取链路（不访问外网）。
    fn spawn_loopback(routes: Vec<(&'static str, Vec<u8>)>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for (path, body) in routes {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let mut req = Vec::new();
                let mut buf = [0u8; 1024];
                while !req.windows(4).any(|w| w == b"\r\n\r\n") {
                    match stream.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => req.extend_from_slice(&buf[..n]),
                    }
                }
                let first_line = String::from_utf8_lossy(&req);
                let got = first_line.split_whitespace().nth(1).unwrap_or("");
                if got != path {
                    let resp = "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                    let _ = stream.write_all(resp.as_bytes());
                    continue;
                }
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(&body);
                let _ = stream.flush();
            }
        });
        format!("http://{addr}")
    }

    #[test]
    fn winhttp_get_and_download_against_loopback() {
        let payload: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        let base = spawn_loopback(vec![("/api", SAMPLE.as_bytes().to_vec()), ("/exe", payload.clone())]);

        let body = http::get(&format!("{base}/api"), Some("Accept: test\r\n"), 64 * 1024).unwrap();
        let info = parse_release(&body, "0.3.1").unwrap().unwrap();
        assert_eq!(info.version, "0.4.0");

        let dest = std::env::temp_dir().join("rscping-update-loopback-test.exe");
        let mut seen: Vec<u64> = Vec::new();
        let got = http::download(&format!("{base}/exe"), None, &dest, &mut |n| seen.push(n)).unwrap();
        assert_eq!(got, payload.len() as u64);
        assert_eq!(std::fs::read(&dest).unwrap(), payload);
        assert!(!seen.is_empty());
        let _ = std::fs::remove_file(&dest);

        // 非 200 必须报错而不是当成空响应
        assert!(http::get(&format!("{base}/missing"), None, 1024).is_err());
    }
}
