use std::cmp::Ordering;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

use serde::Deserialize;

/// Current plugin version compiled into the binary.
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// GitHub Releases API endpoint for the latest stable release.
pub const RELEASES_API_URL: &str =
    "https://api.github.com/repos/thesmiletapes/summertime/releases/latest";

/// Fallback GitHub Releases web page URL.
pub const RELEASES_PAGE_URL: &str = "https://github.com/thesmiletapes/summertime/releases/latest";

const API_TIMEOUT: Duration = Duration::from_secs(5);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(120);
const API_MAX_BYTES: usize = 2 * 1024 * 1024;
const SHA256SUMS_MAX_BYTES: usize = 1024 * 1024;
pub const MAX_DOWNLOAD_BYTES: usize = 64 * 1024 * 1024;
const USER_AGENT: &str = concat!("summertime-plugin/", env!("CARGO_PKG_VERSION"));

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum TargetPlatform {
    Windows,
    MacOs,
    Linux,
}

impl TargetPlatform {
    pub const fn current() -> Self {
        #[cfg(target_os = "windows")]
        {
            Self::Windows
        }
        #[cfg(target_os = "macos")]
        {
            Self::MacOs
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            Self::Linux
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseAsset {
    pub name: String,
    pub download_url: String,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseInfo {
    pub version: String,
    pub html_url: String,
    pub installer: Option<ReleaseAsset>,
    pub sha256sums_url: Option<String>,
}

impl ReleaseInfo {
    /// Returns `true` when both a platform installer and `SHA256SUMS.txt` are available.
    pub fn can_download_installer(&self) -> bool {
        self.installer.is_some() && self.sha256sums_url.is_some()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckOutcome {
    UpToDate,
    UpdateAvailable(ReleaseInfo),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateError {
    Network,
    Timeout,
    InvalidResponse,
    UntrustedUrl,
    TooLarge,
    MissingChecksum,
    ChecksumMismatch,
    LaunchFailed,
    Cancelled,
}

impl UpdateError {
    /// Returns a concise English lowercase message for the plugin UI.
    pub const fn user_message(self) -> &'static str {
        match self {
            Self::Network => "network error",
            Self::Timeout => "request timed out",
            Self::InvalidResponse => "invalid release data",
            Self::UntrustedUrl => "untrusted download url",
            Self::TooLarge => "download exceeds 64 mib",
            Self::MissingChecksum => "missing sha256 checksum",
            Self::ChecksumMismatch => "checksum mismatch",
            Self::LaunchFailed => "failed to launch",
            Self::Cancelled => "cancelled",
        }
    }
}

pub enum WorkerResult {
    Check(Result<CheckOutcome, UpdateError>),
    DownloadAndLaunch(Result<String, UpdateError>),
}

/// Spawns a background thread to check GitHub Releases for a newer version.
pub fn spawn_check_updates(
    cancel: Arc<AtomicBool>,
    egui_ctx: egui::Context,
) -> mpsc::Receiver<WorkerResult> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let res = check_for_updates_sync(&cancel);
        let _ = tx.send(WorkerResult::Check(res));
        egui_ctx.request_repaint();
    });
    rx
}

/// Spawns a background thread to download, verify SHA256, and launch the installer.
pub fn spawn_download_and_install(
    release: ReleaseInfo,
    cancel: Arc<AtomicBool>,
    egui_ctx: egui::Context,
) -> mpsc::Receiver<WorkerResult> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let res = download_and_install_sync(&release, &cancel);
        let _ = tx.send(WorkerResult::DownloadAndLaunch(res));
        egui_ctx.request_repaint();
    });
    rx
}

/// Opens a validated release URL in the user's default browser.
pub fn open_release_page(url: &str) -> Result<(), UpdateError> {
    if !is_allowed_url(url) {
        return Err(UpdateError::UntrustedUrl);
    }
    platform::open_target(url)
}

fn check_for_updates_sync(cancel: &AtomicBool) -> Result<CheckOutcome, UpdateError> {
    if cancel.load(AtomicOrdering::Acquire) {
        return Err(UpdateError::Cancelled);
    }
    let body =
        platform::http_get_bytes(RELEASES_API_URL, API_TIMEOUT, API_MAX_BYTES, true, cancel)?;
    if cancel.load(AtomicOrdering::Acquire) {
        return Err(UpdateError::Cancelled);
    }
    let json = std::str::from_utf8(&body).map_err(|_| UpdateError::InvalidResponse)?;
    let release = parse_release_json(json, TargetPlatform::current())?;
    let latest_ver = SemVer::parse(&release.version)?;
    let current_ver = SemVer::parse(CURRENT_VERSION)?;
    if latest_ver > current_ver {
        Ok(CheckOutcome::UpdateAvailable(release))
    } else {
        Ok(CheckOutcome::UpToDate)
    }
}

fn download_and_install_sync(
    release: &ReleaseInfo,
    cancel: &AtomicBool,
) -> Result<String, UpdateError> {
    if cancel.load(AtomicOrdering::Acquire) {
        return Err(UpdateError::Cancelled);
    }

    let installer = release
        .installer
        .as_ref()
        .ok_or(UpdateError::InvalidResponse)?;
    let sums_url = release
        .sha256sums_url
        .as_deref()
        .ok_or(UpdateError::MissingChecksum)?;

    if !is_allowed_url(&installer.download_url) || !is_allowed_url(sums_url) {
        return Err(UpdateError::UntrustedUrl);
    }
    if installer.size > MAX_DOWNLOAD_BYTES as u64 {
        return Err(UpdateError::TooLarge);
    }

    let sums_bytes =
        platform::http_get_bytes(sums_url, API_TIMEOUT, SHA256SUMS_MAX_BYTES, false, cancel)?;
    let sums_text = std::str::from_utf8(&sums_bytes).map_err(|_| UpdateError::InvalidResponse)?;
    let expected_sha =
        parse_sha256sums(sums_text, &installer.name).ok_or(UpdateError::MissingChecksum)?;

    if cancel.load(AtomicOrdering::Acquire) {
        return Err(UpdateError::Cancelled);
    }

    let temp_path = build_temp_installer_path(&installer.name)?;
    let mut temp_guard = TempFileGuard::new(temp_path.clone());

    platform::http_download_file(
        &installer.download_url,
        &temp_path,
        DOWNLOAD_TIMEOUT,
        MAX_DOWNLOAD_BYTES,
        cancel,
    )?;

    if cancel.load(AtomicOrdering::Acquire) {
        return Err(UpdateError::Cancelled);
    }

    let actual_sha = platform::sha256_file(&temp_path)?;
    verify_and_cleanup_on_mismatch(&temp_path, &actual_sha, &expected_sha)?;

    if cancel.load(AtomicOrdering::Acquire) {
        return Err(UpdateError::Cancelled);
    }

    // Keep the verified installer on disk so the OS installer process can execute it.
    temp_guard.disarm();
    let launch_target = temp_path.to_str().ok_or(UpdateError::LaunchFailed)?;
    platform::open_target(launch_target)?;
    Ok(release.version.clone())
}

struct TempFileGuard {
    path: Option<PathBuf>,
}

impl TempFileGuard {
    fn new(path: PathBuf) -> Self {
        Self { path: Some(path) }
    }

    fn disarm(&mut self) {
        self.path = None;
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if let Some(path) = self.path.take() {
            let _ = fs::remove_file(path);
        }
    }
}

fn build_temp_installer_path(asset_name: &str) -> Result<PathBuf, UpdateError> {
    let safe_name = sanitize_asset_filename(asset_name).ok_or(UpdateError::InvalidResponse)?;
    let pid = std::process::id();
    Ok(std::env::temp_dir().join(format!("summertime-update-{pid}-{safe_name}")))
}

fn sanitize_asset_filename(name: &str) -> Option<String> {
    if name.is_empty() || name.contains('/') || name.contains('\\') || name.contains("..") {
        return None;
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
    {
        return None;
    }
    Some(name.to_owned())
}

/// Verifies `actual_sha` against `expected_sha` and deletes `path` on mismatch.
pub fn verify_and_cleanup_on_mismatch(
    path: &Path,
    actual_sha: &str,
    expected_sha: &str,
) -> Result<(), UpdateError> {
    if actual_sha.len() == 64 && actual_sha.eq_ignore_ascii_case(expected_sha) {
        Ok(())
    } else {
        let _ = fs::remove_file(path);
        Err(UpdateError::ChecksumMismatch)
    }
}

/// Validates that `url` uses HTTPS and points exclusively to allowlisted GitHub endpoints.
pub fn is_allowed_url(url: &str) -> bool {
    if url.is_empty() || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let (authority, path_and_query) = match rest.find(['/', '?', '#']) {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, ""),
    };
    if authority.is_empty() || authority.contains('@') || authority.contains(':') {
        return false;
    }
    let host = authority.to_ascii_lowercase();
    match host.as_str() {
        "api.github.com" => path_and_query == "/repos/thesmiletapes/summertime/releases/latest",
        "github.com" => path_and_query.starts_with("/thesmiletapes/summertime/"),
        "objects.githubusercontent.com" | "release-assets.githubusercontent.com" => {
            path_and_query.starts_with('/') && path_and_query.len() > 1
        }
        _ => false,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreId {
    Numeric(u64),
    AlphaNum(String),
}

impl Ord for PreId {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Numeric(a), Self::Numeric(b)) => a.cmp(b),
            (Self::Numeric(_), Self::AlphaNum(_)) => Ordering::Less,
            (Self::AlphaNum(_), Self::Numeric(_)) => Ordering::Greater,
            (Self::AlphaNum(a), Self::AlphaNum(b)) => a.cmp(b),
        }
    }
}

impl PartialOrd for PreId {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// SemVer 2.0.0 representation supporting pre-release identifiers (`v0.5.0-rc.1`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Vec<PreId>,
}

impl SemVer {
    pub fn parse(raw: &str) -> Result<Self, UpdateError> {
        let trimmed = raw.trim();
        let without_v = trimmed
            .strip_prefix('v')
            .or_else(|| trimmed.strip_prefix('V'))
            .unwrap_or(trimmed);

        // Ignore build metadata (`+...`) per SemVer 2.0.0.
        let without_build = without_v
            .split_once('+')
            .map_or(without_v, |(core, _)| core);
        let (core_str, pre_str) = match without_build.split_once('-') {
            Some((core, pre)) => (core, Some(pre)),
            None => (without_build, None),
        };

        let mut parts = core_str.split('.');
        let major = parse_numeric_part(parts.next())?;
        let minor = parse_numeric_part(parts.next())?;
        let patch = parse_numeric_part(parts.next())?;
        if parts.next().is_some() {
            return Err(UpdateError::InvalidResponse);
        }

        let mut pre = Vec::new();
        if let Some(pre_raw) = pre_str {
            if pre_raw.is_empty() {
                return Err(UpdateError::InvalidResponse);
            }
            for ident in pre_raw.split('.') {
                if ident.is_empty() || !ident.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                {
                    return Err(UpdateError::InvalidResponse);
                }
                if ident.chars().all(|c| c.is_ascii_digit()) {
                    if ident.len() > 1 && ident.starts_with('0') {
                        return Err(UpdateError::InvalidResponse);
                    }
                    let num = ident
                        .parse::<u64>()
                        .map_err(|_| UpdateError::InvalidResponse)?;
                    pre.push(PreId::Numeric(num));
                } else {
                    pre.push(PreId::AlphaNum(ident.to_owned()));
                }
            }
        }

        Ok(Self {
            major,
            minor,
            patch,
            pre,
        })
    }
}

fn parse_numeric_part(part: Option<&str>) -> Result<u64, UpdateError> {
    let s = part.ok_or(UpdateError::InvalidResponse)?;
    if s.is_empty() || !s.chars().all(|c| c.is_ascii_digit()) {
        return Err(UpdateError::InvalidResponse);
    }
    if s.len() > 1 && s.starts_with('0') {
        return Err(UpdateError::InvalidResponse);
    }
    s.parse::<u64>().map_err(|_| UpdateError::InvalidResponse)
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> Ordering {
        let core_ord =
            (self.major, self.minor, self.patch).cmp(&(other.major, other.minor, other.patch));
        if core_ord != Ordering::Equal {
            return core_ord;
        }
        match (self.pre.is_empty(), other.pre.is_empty()) {
            (true, true) => Ordering::Equal,
            (true, false) => Ordering::Greater,
            (false, true) => Ordering::Less,
            (false, false) => {
                for (a, b) in self.pre.iter().zip(other.pre.iter()) {
                    let ord = a.cmp(b);
                    if ord != Ordering::Equal {
                        return ord;
                    }
                }
                self.pre.len().cmp(&other.pre.len())
            }
        }
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

#[derive(Debug, Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

/// Parses a GitHub Releases API JSON payload and selects the platform installer asset.
pub fn parse_release_json(
    json: &str,
    platform: TargetPlatform,
) -> Result<ReleaseInfo, UpdateError> {
    let gh: GitHubRelease = serde_json::from_str(json).map_err(|_| UpdateError::InvalidResponse)?;
    if gh.draft || gh.prerelease {
        return Err(UpdateError::InvalidResponse);
    }

    let parsed_ver = SemVer::parse(&gh.tag_name)?;
    let normalized_version = if parsed_ver.pre.is_empty() {
        format!(
            "{}.{}.{}",
            parsed_ver.major, parsed_ver.minor, parsed_ver.patch
        )
    } else {
        gh.tag_name.trim().trim_start_matches(['v', 'V']).to_owned()
    };

    if !is_allowed_url(&gh.html_url) {
        return Err(UpdateError::UntrustedUrl);
    }

    let sha256sums_url = gh
        .assets
        .iter()
        .find(|a| a.name == "SHA256SUMS.txt")
        .filter(|a| {
            is_allowed_url(&a.browser_download_url) && a.size <= SHA256SUMS_MAX_BYTES as u64
        })
        .map(|a| a.browser_download_url.clone());

    let installer = gh
        .assets
        .iter()
        .find(|a| is_installer_for_platform(&a.name, platform))
        .filter(|a| {
            sanitize_asset_filename(&a.name).is_some()
                && is_allowed_url(&a.browser_download_url)
                && a.size <= MAX_DOWNLOAD_BYTES as u64
        })
        .map(|a| ReleaseAsset {
            name: a.name.clone(),
            download_url: a.browser_download_url.clone(),
            size: a.size,
        });

    Ok(ReleaseInfo {
        version: normalized_version,
        html_url: gh.html_url,
        installer,
        sha256sums_url,
    })
}

fn is_installer_for_platform(name: &str, platform: TargetPlatform) -> bool {
    match platform {
        TargetPlatform::Windows => {
            name.starts_with("summertime-") && name.ends_with("-windows-x64-setup.exe")
        }
        TargetPlatform::MacOs => {
            name.starts_with("summertime-") && name.ends_with("-macos-universal.pkg")
        }
        TargetPlatform::Linux => false,
    }
}

/// Extracts the 64-character lowercase SHA256 hex digest for `target_filename` from `SHA256SUMS.txt`.
pub fn parse_sha256sums(content: &str, target_filename: &str) -> Option<String> {
    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut split_idx = None;
        for (idx, ch) in line.char_indices() {
            if ch.is_ascii_whitespace() {
                split_idx = Some(idx);
                break;
            }
        }
        let idx = split_idx?;
        let hash = &line[..idx];
        if hash.len() != 64 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        let rest = line[idx..].trim_start();
        let fname = rest
            .strip_prefix('*')
            .unwrap_or(rest)
            .strip_prefix("./")
            .unwrap_or_else(|| rest.strip_prefix('*').unwrap_or(rest));
        if fname == target_filename {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

#[cfg(target_os = "windows")]
mod platform {
    use super::*;
    use std::ffi::c_void;
    use std::fs::File;
    use std::io::Write;
    use std::ptr;
    use std::time::Instant;

    fn split_https_url(url: &str) -> Option<(String, String)> {
        if !is_allowed_url(url) {
            return None;
        }
        let rest = url.strip_prefix("https://")?;
        let (host, path) = match rest.find('/') {
            Some(idx) => (&rest[..idx], &rest[idx..]),
            None => (rest, "/"),
        };
        Some((host.to_ascii_lowercase(), path.to_owned()))
    }

    type Hinternet = *mut c_void;
    type BcryptAlgHandle = *mut c_void;
    type BcryptHashHandle = *mut c_void;
    type NtStatus = i32;

    const WINHTTP_ACCESS_TYPE_DEFAULT_PROXY: u32 = 0;
    const WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY: u32 = 4;
    const WINHTTP_FLAG_SECURE: u32 = 0x0080_0000;
    const WINHTTP_OPTION_REDIRECT_POLICY: u32 = 88;
    const WINHTTP_OPTION_REDIRECT_POLICY_NEVER: u32 = 0;
    const WINHTTP_QUERY_CONTENT_LENGTH: u32 = 5;
    const WINHTTP_QUERY_STATUS_CODE: u32 = 19;
    const WINHTTP_QUERY_LOCATION: u32 = 33;
    const WINHTTP_QUERY_FLAG_NUMBER: u32 = 0x2000_0000;
    const WINHTTP_ADDREQ_FLAG_ADD: u32 = 0x2000_0000;
    const WINHTTP_ADDREQ_FLAG_REPLACE: u32 = 0x8000_0000;
    const INTERNET_DEFAULT_HTTPS_PORT: u16 = 443;
    const SW_SHOWNORMAL: i32 = 1;
    const ERROR_WINHTTP_TIMEOUT: u32 = 12_002;
    const MAX_REDIRECTS: usize = 5;

    #[link(name = "winhttp")]
    extern "system" {
        fn WinHttpOpen(
            agent: *const u16,
            access_type: u32,
            proxy_name: *const u16,
            proxy_bypass: *const u16,
            flags: u32,
        ) -> Hinternet;
        fn WinHttpSetTimeouts(
            handle: Hinternet,
            resolve_timeout: i32,
            connect_timeout: i32,
            send_timeout: i32,
            receive_timeout: i32,
        ) -> i32;
        fn WinHttpConnect(
            session: Hinternet,
            server_name: *const u16,
            server_port: u16,
            reserved: u32,
        ) -> Hinternet;
        fn WinHttpOpenRequest(
            connect: Hinternet,
            verb: *const u16,
            object_name: *const u16,
            version: *const u16,
            referrer: *const u16,
            accept_types: *const *const u16,
            flags: u32,
        ) -> Hinternet;
        fn WinHttpSetOption(
            handle: Hinternet,
            option: u32,
            buffer: *const c_void,
            buffer_length: u32,
        ) -> i32;
        fn WinHttpAddRequestHeaders(
            request: Hinternet,
            headers: *const u16,
            headers_length: u32,
            modifiers: u32,
        ) -> i32;
        fn WinHttpSendRequest(
            request: Hinternet,
            headers: *const u16,
            headers_length: u32,
            optional: *const c_void,
            optional_length: u32,
            total_length: u32,
            context: usize,
        ) -> i32;
        fn WinHttpReceiveResponse(request: Hinternet, reserved: *mut c_void) -> i32;
        fn WinHttpQueryHeaders(
            request: Hinternet,
            info_level: u32,
            name: *const u16,
            buffer: *mut c_void,
            buffer_length: *mut u32,
            index: *mut u32,
        ) -> i32;
        fn WinHttpReadData(
            request: Hinternet,
            buffer: *mut c_void,
            number_of_bytes_to_read: u32,
            number_of_bytes_read: *mut u32,
        ) -> i32;
        fn WinHttpCloseHandle(handle: Hinternet) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetLastError() -> u32;
    }

    #[link(name = "bcrypt")]
    extern "system" {
        fn BCryptOpenAlgorithmProvider(
            algorithm: *mut BcryptAlgHandle,
            alg_id: *const u16,
            implementation: *const u16,
            flags: u32,
        ) -> NtStatus;
        fn BCryptCloseAlgorithmProvider(algorithm: BcryptAlgHandle, flags: u32) -> NtStatus;
        fn BCryptGetProperty(
            object: *mut c_void,
            property: *const u16,
            output: *mut u8,
            output_len: u32,
            result_len: *mut u32,
            flags: u32,
        ) -> NtStatus;
        fn BCryptCreateHash(
            algorithm: BcryptAlgHandle,
            hash: *mut BcryptHashHandle,
            hash_object: *mut u8,
            hash_object_len: u32,
            secret: *mut u8,
            secret_len: u32,
            flags: u32,
        ) -> NtStatus;
        fn BCryptHashData(
            hash: BcryptHashHandle,
            input: *const u8,
            input_len: u32,
            flags: u32,
        ) -> NtStatus;
        fn BCryptFinishHash(
            hash: BcryptHashHandle,
            output: *mut u8,
            output_len: u32,
            flags: u32,
        ) -> NtStatus;
        fn BCryptDestroyHash(hash: BcryptHashHandle) -> NtStatus;
    }

    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: *mut c_void,
            operation: *const u16,
            file: *const u16,
            parameters: *const u16,
            directory: *const u16,
            show_cmd: i32,
        ) -> isize;
    }

    struct WinHttpHandle(Hinternet);

    impl Drop for WinHttpHandle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: `self.0` was returned by a `WinHttp*` constructor and has not been closed yet.
                unsafe {
                    let _ = WinHttpCloseHandle(self.0);
                }
            }
        }
    }

    struct BCryptAlgGuard(BcryptAlgHandle);

    impl Drop for BCryptAlgGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: `self.0` was opened by `BCryptOpenAlgorithmProvider`.
                unsafe {
                    let _ = BCryptCloseAlgorithmProvider(self.0, 0);
                }
            }
        }
    }

    struct BCryptHashGuard {
        handle: BcryptHashHandle,
        _object_buf: Vec<u8>,
    }

    impl Drop for BCryptHashGuard {
        fn drop(&mut self) {
            if !self.handle.is_null() {
                // SAFETY: `self.handle` is destroyed before `_object_buf` is dropped.
                unsafe {
                    let _ = BCryptDestroyHash(self.handle);
                }
            }
        }
    }

    fn to_wide_null(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn last_winhttp_err() -> UpdateError {
        // SAFETY: `GetLastError` reads thread-local Win32 error code.
        let code = unsafe { GetLastError() };
        if code == ERROR_WINHTTP_TIMEOUT {
            UpdateError::Timeout
        } else {
            UpdateError::Network
        }
    }

    fn open_session(timeout: Duration) -> Result<WinHttpHandle, UpdateError> {
        let agent = to_wide_null(USER_AGENT);
        // SAFETY: Valid null-terminated UTF-16 user-agent string.
        let mut session = unsafe {
            WinHttpOpen(
                agent.as_ptr(),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                ptr::null(),
                ptr::null(),
                0,
            )
        };
        if session.is_null() {
            // SAFETY: Fallback to default proxy access type on older WinHTTP configs.
            session = unsafe {
                WinHttpOpen(
                    agent.as_ptr(),
                    WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
                    ptr::null(),
                    ptr::null(),
                    0,
                )
            };
        }
        if session.is_null() {
            return Err(UpdateError::Network);
        }
        let guard = WinHttpHandle(session);
        let ms = timeout.as_millis().min(i32::MAX as u128) as i32;
        // SAFETY: `guard.0` is a valid WinHTTP session handle.
        if unsafe { WinHttpSetTimeouts(guard.0, ms, ms, ms, ms) } == 0 {
            return Err(UpdateError::Network);
        }
        Ok(guard)
    }

    fn query_status_code(req: Hinternet) -> Result<u32, UpdateError> {
        let mut status: u32 = 0;
        let mut size: u32 = std::mem::size_of::<u32>() as u32;
        // SAFETY: `status` is a `u32` matching `WINHTTP_QUERY_FLAG_NUMBER`.
        let ok = unsafe {
            WinHttpQueryHeaders(
                req,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                ptr::null(),
                &mut status as *mut u32 as *mut c_void,
                &mut size,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            Err(UpdateError::Network)
        } else {
            Ok(status)
        }
    }

    fn query_header_string(req: Hinternet, info_level: u32) -> Option<String> {
        let mut bytes_len: u32 = 0;
        // SAFETY: First call queries required UTF-16 byte buffer length.
        unsafe {
            let _ = WinHttpQueryHeaders(
                req,
                info_level,
                ptr::null(),
                ptr::null_mut(),
                &mut bytes_len,
                ptr::null_mut(),
            );
        }
        if bytes_len == 0 {
            return None;
        }
        let word_len = (bytes_len as usize).div_ceil(2) + 1;
        let mut buf = vec![0u16; word_len];
        // SAFETY: `buf` has enough capacity for `bytes_len` bytes.
        let ok = unsafe {
            WinHttpQueryHeaders(
                req,
                info_level,
                ptr::null(),
                buf.as_mut_ptr() as *mut c_void,
                &mut bytes_len,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            return None;
        }
        let words = (bytes_len as usize) / 2;
        let trimmed = buf[..words.min(buf.len())]
            .iter()
            .position(|&w| w == 0)
            .unwrap_or(words.min(buf.len()));
        String::from_utf16(&buf[..trimmed]).ok()
    }

    fn send_with_redirects(
        session: Hinternet,
        initial_url: &str,
        github_api_headers: bool,
        cancel: &AtomicBool,
    ) -> Result<(WinHttpHandle, WinHttpHandle), UpdateError> {
        let mut current_url = initial_url.to_owned();
        let verb = to_wide_null("GET");

        for _ in 0..=MAX_REDIRECTS {
            if cancel.load(AtomicOrdering::Acquire) {
                return Err(UpdateError::Cancelled);
            }
            let (host, path) = split_https_url(&current_url).ok_or(UpdateError::UntrustedUrl)?;
            let host_w = to_wide_null(&host);
            let path_w = to_wide_null(&path);

            // SAFETY: Valid WinHTTP session and null-terminated UTF-16 host.
            let conn_raw =
                unsafe { WinHttpConnect(session, host_w.as_ptr(), INTERNET_DEFAULT_HTTPS_PORT, 0) };
            if conn_raw.is_null() {
                return Err(last_winhttp_err());
            }
            let conn = WinHttpHandle(conn_raw);

            // SAFETY: Valid connection handle, UTF-16 verb/path, and HTTPS flag.
            let req_raw = unsafe {
                WinHttpOpenRequest(
                    conn.0,
                    verb.as_ptr(),
                    path_w.as_ptr(),
                    ptr::null(),
                    ptr::null(),
                    ptr::null(),
                    WINHTTP_FLAG_SECURE,
                )
            };
            if req_raw.is_null() {
                return Err(last_winhttp_err());
            }
            let req = WinHttpHandle(req_raw);

            let policy = WINHTTP_OPTION_REDIRECT_POLICY_NEVER;
            // SAFETY: `policy` is a `u32` matching `WINHTTP_OPTION_REDIRECT_POLICY`.
            if unsafe {
                WinHttpSetOption(
                    req.0,
                    WINHTTP_OPTION_REDIRECT_POLICY,
                    &policy as *const u32 as *const c_void,
                    std::mem::size_of::<u32>() as u32,
                )
            } == 0
            {
                return Err(UpdateError::Network);
            }

            if github_api_headers && host == "api.github.com" {
                let hdrs = to_wide_null(
                    "Accept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28\r\n",
                );
                // SAFETY: Valid UTF-16 header block on open request handle.
                let _ = unsafe {
                    WinHttpAddRequestHeaders(
                        req.0,
                        hdrs.as_ptr(),
                        u32::MAX,
                        WINHTTP_ADDREQ_FLAG_ADD | WINHTTP_ADDREQ_FLAG_REPLACE,
                    )
                };
            }

            // SAFETY: Sending GET request with no optional payload.
            if unsafe { WinHttpSendRequest(req.0, ptr::null(), 0, ptr::null(), 0, 0, 0) } == 0 {
                return Err(last_winhttp_err());
            }
            // SAFETY: Wait for response headers.
            if unsafe { WinHttpReceiveResponse(req.0, ptr::null_mut()) } == 0 {
                return Err(last_winhttp_err());
            }

            let status = query_status_code(req.0)?;
            if matches!(status, 301 | 302 | 303 | 307 | 308) {
                let location = query_header_string(req.0, WINHTTP_QUERY_LOCATION)
                    .ok_or(UpdateError::InvalidResponse)?;
                let next_url = if location.starts_with('/') {
                    format!("https://{host}{location}")
                } else {
                    location
                };
                if !is_allowed_url(&next_url) {
                    return Err(UpdateError::UntrustedUrl);
                }
                current_url = next_url;
                continue;
            }

            if !(200..300).contains(&status) {
                return Err(UpdateError::Network);
            }
            return Ok((conn, req));
        }

        Err(UpdateError::Network)
    }

    fn read_response_body(
        req: Hinternet,
        max_bytes: usize,
        deadline: Instant,
        cancel: &AtomicBool,
        mut on_chunk: impl FnMut(&[u8]) -> Result<(), UpdateError>,
    ) -> Result<(), UpdateError> {
        if let Some(len_str) = query_header_string(req, WINHTTP_QUERY_CONTENT_LENGTH) {
            if let Ok(content_len) = len_str.trim().parse::<u64>() {
                if content_len > max_bytes as u64 {
                    return Err(UpdateError::TooLarge);
                }
            }
        }

        let mut buf = vec![0u8; 64 * 1024];
        let mut total_read = 0usize;

        loop {
            if cancel.load(AtomicOrdering::Acquire) {
                return Err(UpdateError::Cancelled);
            }
            if Instant::now() > deadline {
                return Err(UpdateError::Timeout);
            }
            let mut bytes_read: u32 = 0;
            // SAFETY: `buf` is valid for `buf.len()` writable bytes.
            let ok = unsafe {
                WinHttpReadData(
                    req,
                    buf.as_mut_ptr() as *mut c_void,
                    buf.len() as u32,
                    &mut bytes_read,
                )
            };
            if ok == 0 {
                return Err(last_winhttp_err());
            }
            if bytes_read == 0 {
                break;
            }
            let chunk_len = bytes_read as usize;
            total_read = total_read
                .checked_add(chunk_len)
                .ok_or(UpdateError::TooLarge)?;
            if total_read > max_bytes {
                return Err(UpdateError::TooLarge);
            }
            on_chunk(&buf[..chunk_len])?;
        }
        Ok(())
    }

    pub fn http_get_bytes(
        url: &str,
        timeout: Duration,
        max_bytes: usize,
        github_api_headers: bool,
        cancel: &AtomicBool,
    ) -> Result<Vec<u8>, UpdateError> {
        let session = open_session(timeout)?;
        let (_conn, req) = send_with_redirects(session.0, url, github_api_headers, cancel)?;
        let deadline = Instant::now() + timeout;
        let mut out = Vec::new();
        read_response_body(req.0, max_bytes, deadline, cancel, |chunk| {
            out.extend_from_slice(chunk);
            Ok(())
        })?;
        Ok(out)
    }

    pub fn http_download_file(
        url: &str,
        dest: &Path,
        timeout: Duration,
        max_bytes: usize,
        cancel: &AtomicBool,
    ) -> Result<(), UpdateError> {
        let session = open_session(Duration::from_secs(15))?;
        let (_conn, req) = send_with_redirects(session.0, url, false, cancel)?;
        let deadline = Instant::now() + timeout;
        let mut file = File::create(dest).map_err(|_| UpdateError::Network)?;
        read_response_body(req.0, max_bytes, deadline, cancel, |chunk| {
            file.write_all(chunk).map_err(|_| UpdateError::Network)
        })?;
        file.flush().map_err(|_| UpdateError::Network)
    }

    pub fn sha256_file(path: &Path) -> Result<String, UpdateError> {
        use std::io::Read;

        let alg_w = to_wide_null("SHA256");
        let mut alg: BcryptAlgHandle = ptr::null_mut();
        // SAFETY: `alg_w` is null-terminated UTF-16 `"SHA256"`.
        let status =
            unsafe { BCryptOpenAlgorithmProvider(&mut alg, alg_w.as_ptr(), ptr::null(), 0) };
        if status < 0 || alg.is_null() {
            return Err(UpdateError::InvalidResponse);
        }
        let alg_guard = BCryptAlgGuard(alg);

        let prop_w = to_wide_null("ObjectLength");
        let mut obj_len: u32 = 0;
        let mut res_len: u32 = 0;
        // SAFETY: Queries `ObjectLength` (`u32`) for the SHA256 provider.
        let prop_status = unsafe {
            BCryptGetProperty(
                alg_guard.0,
                prop_w.as_ptr(),
                &mut obj_len as *mut u32 as *mut u8,
                std::mem::size_of::<u32>() as u32,
                &mut res_len,
                0,
            )
        };
        if prop_status < 0 || obj_len == 0 {
            return Err(UpdateError::InvalidResponse);
        }

        let mut obj_buf = vec![0u8; obj_len as usize];
        let mut hash_handle: BcryptHashHandle = ptr::null_mut();
        // SAFETY: `obj_buf` has `obj_len` bytes and outlives `hash_handle`.
        let create_status = unsafe {
            BCryptCreateHash(
                alg_guard.0,
                &mut hash_handle,
                obj_buf.as_mut_ptr(),
                obj_len,
                ptr::null_mut(),
                0,
                0,
            )
        };
        if create_status < 0 || hash_handle.is_null() {
            return Err(UpdateError::InvalidResponse);
        }
        let hash_guard = BCryptHashGuard {
            handle: hash_handle,
            _object_buf: obj_buf,
        };

        let mut file = File::open(path).map_err(|_| UpdateError::InvalidResponse)?;
        let mut buf = [0u8; 64 * 1024];
        loop {
            let n = file
                .read(&mut buf)
                .map_err(|_| UpdateError::InvalidResponse)?;
            if n == 0 {
                break;
            }
            // SAFETY: `hash_guard.handle` is active and `&buf[..n]` is valid.
            let hash_status =
                unsafe { BCryptHashData(hash_guard.handle, buf.as_ptr(), n as u32, 0) };
            if hash_status < 0 {
                return Err(UpdateError::InvalidResponse);
            }
        }

        let mut digest = [0u8; 32];
        // SAFETY: `digest` is exactly 32 bytes for SHA-256.
        let finish_status =
            unsafe { BCryptFinishHash(hash_guard.handle, digest.as_mut_ptr(), 32, 0) };
        if finish_status < 0 {
            return Err(UpdateError::InvalidResponse);
        }

        let mut hex = String::with_capacity(64);
        for byte in digest {
            use std::fmt::Write as _;
            let _ = write!(&mut hex, "{byte:02x}");
        }
        Ok(hex)
    }

    pub fn open_target(target: &str) -> Result<(), UpdateError> {
        let op_w = to_wide_null("open");
        let target_w = to_wide_null(target);
        // SAFETY: Null-terminated UTF-16 verb and file/URL target.
        let res = unsafe {
            ShellExecuteW(
                ptr::null_mut(),
                op_w.as_ptr(),
                target_w.as_ptr(),
                ptr::null(),
                ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        if res > 32 {
            Ok(())
        } else {
            Err(UpdateError::LaunchFailed)
        }
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use super::*;
    use std::process::Command;

    const CURL_BIN: &str = "/usr/bin/curl";
    const SHASUM_BIN: &str = "/usr/bin/shasum";
    const OPEN_BIN: &str = "/usr/bin/open";

    pub fn http_get_bytes(
        url: &str,
        timeout: Duration,
        max_bytes: usize,
        github_api_headers: bool,
        cancel: &AtomicBool,
    ) -> Result<Vec<u8>, UpdateError> {
        if !is_allowed_url(url) {
            return Err(UpdateError::UntrustedUrl);
        }
        if cancel.load(AtomicOrdering::Acquire) {
            return Err(UpdateError::Cancelled);
        }

        let mut cmd = Command::new(CURL_BIN);
        cmd.args([
            "--silent",
            "--show-error",
            "--fail",
            "--location",
            "--max-redirs",
            "5",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--max-time",
            &timeout.as_secs().max(1).to_string(),
            "--max-filesize",
            &max_bytes.to_string(),
            "--user-agent",
            USER_AGENT,
        ]);
        if github_api_headers {
            cmd.args([
                "-H",
                "Accept: application/vnd.github+json",
                "-H",
                "X-GitHub-Api-Version: 2022-11-28",
            ]);
        }
        cmd.arg(url);

        let output = cmd.output().map_err(|_| UpdateError::Network)?;
        if cancel.load(AtomicOrdering::Acquire) {
            return Err(UpdateError::Cancelled);
        }
        if !output.status.success() {
            return match output.status.code() {
                Some(28) => Err(UpdateError::Timeout),
                Some(63) => Err(UpdateError::TooLarge),
                _ => Err(UpdateError::Network),
            };
        }
        if output.stdout.len() > max_bytes {
            return Err(UpdateError::TooLarge);
        }
        Ok(output.stdout)
    }

    pub fn http_download_file(
        url: &str,
        dest: &Path,
        timeout: Duration,
        max_bytes: usize,
        cancel: &AtomicBool,
    ) -> Result<(), UpdateError> {
        if !is_allowed_url(url) {
            return Err(UpdateError::UntrustedUrl);
        }
        if cancel.load(AtomicOrdering::Acquire) {
            return Err(UpdateError::Cancelled);
        }
        let dest_str = dest.to_str().ok_or(UpdateError::Network)?;

        let output = Command::new(CURL_BIN)
            .args([
                "--silent",
                "--show-error",
                "--fail",
                "--location",
                "--max-redirs",
                "5",
                "--proto",
                "=https",
                "--proto-redir",
                "=https",
                "--max-time",
                &timeout.as_secs().max(1).to_string(),
                "--max-filesize",
                &max_bytes.to_string(),
                "--user-agent",
                USER_AGENT,
                "--output",
                dest_str,
                "--write-out",
                "%{url_effective}",
                url,
            ])
            .output()
            .map_err(|_| UpdateError::Network)?;

        if cancel.load(AtomicOrdering::Acquire) {
            return Err(UpdateError::Cancelled);
        }
        if !output.status.success() {
            return match output.status.code() {
                Some(28) => Err(UpdateError::Timeout),
                Some(63) => Err(UpdateError::TooLarge),
                _ => Err(UpdateError::Network),
            };
        }
        let effective_url = String::from_utf8_lossy(&output.stdout);
        if !is_allowed_url(effective_url.trim()) {
            return Err(UpdateError::UntrustedUrl);
        }
        let meta = fs::metadata(dest).map_err(|_| UpdateError::Network)?;
        if meta.len() > max_bytes as u64 {
            return Err(UpdateError::TooLarge);
        }
        Ok(())
    }

    pub fn sha256_file(path: &Path) -> Result<String, UpdateError> {
        let path_str = path.to_str().ok_or(UpdateError::InvalidResponse)?;
        let output = Command::new(SHASUM_BIN)
            .args(["-a", "256", path_str])
            .output()
            .map_err(|_| UpdateError::InvalidResponse)?;
        if !output.status.success() {
            return Err(UpdateError::InvalidResponse);
        }
        let text = String::from_utf8_lossy(&output.stdout);
        let hash = text
            .split_whitespace()
            .next()
            .filter(|h| h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit()))
            .ok_or(UpdateError::InvalidResponse)?;
        Ok(hash.to_ascii_lowercase())
    }

    pub fn open_target(target: &str) -> Result<(), UpdateError> {
        let status = Command::new(OPEN_BIN)
            .arg(target)
            .status()
            .map_err(|_| UpdateError::LaunchFailed)?;
        if status.success() {
            Ok(())
        } else {
            Err(UpdateError::LaunchFailed)
        }
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
mod platform {
    use super::*;
    use std::process::Command;

    pub fn http_get_bytes(
        url: &str,
        timeout: Duration,
        max_bytes: usize,
        github_api_headers: bool,
        cancel: &AtomicBool,
    ) -> Result<Vec<u8>, UpdateError> {
        if !is_allowed_url(url) {
            return Err(UpdateError::UntrustedUrl);
        }
        if cancel.load(AtomicOrdering::Acquire) {
            return Err(UpdateError::Cancelled);
        }

        let mut cmd = Command::new("curl");
        cmd.args([
            "--silent",
            "--show-error",
            "--fail",
            "--location",
            "--max-redirs",
            "5",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--max-time",
            &timeout.as_secs().max(1).to_string(),
            "--max-filesize",
            &max_bytes.to_string(),
            "--user-agent",
            USER_AGENT,
        ]);
        if github_api_headers {
            cmd.args([
                "-H",
                "Accept: application/vnd.github+json",
                "-H",
                "X-GitHub-Api-Version: 2022-11-28",
            ]);
        }
        cmd.arg(url);

        let output = cmd.output().map_err(|_| UpdateError::Network)?;
        if cancel.load(AtomicOrdering::Acquire) {
            return Err(UpdateError::Cancelled);
        }
        if !output.status.success() {
            return match output.status.code() {
                Some(28) => Err(UpdateError::Timeout),
                Some(63) => Err(UpdateError::TooLarge),
                _ => Err(UpdateError::Network),
            };
        }
        if output.stdout.len() > max_bytes {
            return Err(UpdateError::TooLarge);
        }
        Ok(output.stdout)
    }

    pub fn http_download_file(
        _url: &str,
        _dest: &Path,
        _timeout: Duration,
        _max_bytes: usize,
        _cancel: &AtomicBool,
    ) -> Result<(), UpdateError> {
        Err(UpdateError::LaunchFailed)
    }

    pub fn sha256_file(_path: &Path) -> Result<String, UpdateError> {
        Err(UpdateError::InvalidResponse)
    }

    pub fn open_target(target: &str) -> Result<(), UpdateError> {
        if !is_allowed_url(target) {
            return Err(UpdateError::UntrustedUrl);
        }
        let status = Command::new("xdg-open")
            .arg(target)
            .status()
            .map_err(|_| UpdateError::LaunchFailed)?;
        if status.success() {
            Ok(())
        } else {
            Err(UpdateError::LaunchFailed)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_ordering_handles_stable_and_prerelease() {
        let v030 = SemVer::parse("0.3.0").expect("0.3.0");
        let v040 = SemVer::parse("v0.4.0").expect("v0.4.0");
        let v050_alpha = SemVer::parse("v0.5.0-alpha").expect("v0.5.0-alpha");
        let v050_alpha1 = SemVer::parse("v0.5.0-alpha.1").expect("v0.5.0-alpha.1");
        let v050_rc1 = SemVer::parse("v0.5.0-rc.1").expect("v0.5.0-rc.1");
        let v050_rc2 = SemVer::parse("v0.5.0-rc.2").expect("v0.5.0-rc.2");
        let v050 = SemVer::parse("v0.5.0").expect("v0.5.0");
        let v050_build = SemVer::parse("v0.5.0+build.42").expect("v0.5.0+build.42");

        assert!(v040 > v030);
        assert!(v050_rc1 > v040);
        assert!(v050_alpha < v050_alpha1);
        assert!(v050_alpha1 < v050_rc1);
        assert!(v050_rc1 < v050_rc2);
        assert!(v050_rc2 < v050);
        assert_eq!(v050, v050_build);

        assert!(
            SemVer::parse("v1.0.0-1").expect("num") < SemVer::parse("v1.0.0-rc").expect("alpha")
        );
        assert!(SemVer::parse("").is_err());
        assert!(SemVer::parse("1.2").is_err());
        assert!(SemVer::parse("01.2.3").is_err());
        assert!(SemVer::parse("1.2.3-").is_err());
    }

    #[test]
    fn url_allowlist_validates_strictly() {
        assert!(is_allowed_url(
            "https://api.github.com/repos/thesmiletapes/summertime/releases/latest"
        ));
        assert!(is_allowed_url(
            "https://github.com/thesmiletapes/summertime/releases/latest"
        ));
        assert!(is_allowed_url(
            "https://github.com/thesmiletapes/summertime/releases/download/v0.4.0/summertime-0.4.0-windows-x64-setup.exe"
        ));
        assert!(is_allowed_url(
            "https://objects.githubusercontent.com/github-production-release-asset-2e65be/123?X-Amz-Signature=abc"
        ));

        assert!(!is_allowed_url(
            "http://api.github.com/repos/thesmiletapes/summertime/releases/latest"
        ));
        assert!(!is_allowed_url(
            "https://api.github.com/repos/other/repo/releases/latest"
        ));
        assert!(!is_allowed_url(
            "https://github.com/other/repo/releases/latest"
        ));
        assert!(!is_allowed_url(
            "https://github.com.evil.com/thesmiletapes/summertime/releases"
        ));
        assert!(!is_allowed_url(
            "https://github.com@evil.com/thesmiletapes/summertime/releases"
        ));
        assert!(!is_allowed_url(
            "https://github.com:8443/thesmiletapes/summertime/releases"
        ));
        assert!(!is_allowed_url("https://evil.com/malware.exe"));
        assert!(!is_allowed_url("https://objects.githubusercontent.com/"));
        assert!(!is_allowed_url(
            "https://github.com/thesmiletapes/summertime/\n"
        ));
    }

    #[test]
    fn parse_github_release_json_selects_platform_assets() {
        let json = r#"{
            "tag_name": "v0.4.0",
            "html_url": "https://github.com/thesmiletapes/summertime/releases/tag/v0.4.0",
            "draft": false,
            "prerelease": false,
            "assets": [
                {
                    "name": "SHA256SUMS.txt",
                    "browser_download_url": "https://github.com/thesmiletapes/summertime/releases/download/v0.4.0/SHA256SUMS.txt",
                    "size": 512
                },
                {
                    "name": "summertime-0.4.0-windows-x64-setup.exe",
                    "browser_download_url": "https://github.com/thesmiletapes/summertime/releases/download/v0.4.0/summertime-0.4.0-windows-x64-setup.exe",
                    "size": 10485760
                },
                {
                    "name": "summertime-0.4.0-macos-universal.pkg",
                    "browser_download_url": "https://github.com/thesmiletapes/summertime/releases/download/v0.4.0/summertime-0.4.0-macos-universal.pkg",
                    "size": 12582912
                }
            ]
        }"#;

        let win = parse_release_json(json, TargetPlatform::Windows).expect("win release");
        assert_eq!(win.version, "0.4.0");
        assert!(win.can_download_installer());
        assert_eq!(
            win.installer.as_ref().expect("win asset").name,
            "summertime-0.4.0-windows-x64-setup.exe"
        );

        let mac = parse_release_json(json, TargetPlatform::MacOs).expect("mac release");
        assert!(mac.can_download_installer());
        assert_eq!(
            mac.installer.as_ref().expect("mac asset").name,
            "summertime-0.4.0-macos-universal.pkg"
        );

        let linux = parse_release_json(json, TargetPlatform::Linux).expect("linux release");
        assert!(!linux.can_download_installer());
        assert!(linux.installer.is_none());
    }

    #[test]
    fn parse_github_release_json_rejects_untrusted_or_oversized_assets() {
        let evil_html = r#"{
            "tag_name": "v0.4.0",
            "html_url": "https://evil.com/release",
            "assets": []
        }"#;
        assert_eq!(
            parse_release_json(evil_html, TargetPlatform::Windows),
            Err(UpdateError::UntrustedUrl)
        );

        let oversized = format!(
            r#"{{
                "tag_name": "v0.4.0",
                "html_url": "https://github.com/thesmiletapes/summertime/releases/tag/v0.4.0",
                "assets": [
                    {{
                        "name": "SHA256SUMS.txt",
                        "browser_download_url": "https://github.com/thesmiletapes/summertime/releases/download/v0.4.0/SHA256SUMS.txt",
                        "size": 256
                    }},
                    {{
                        "name": "summertime-0.4.0-windows-x64-setup.exe",
                        "browser_download_url": "https://github.com/thesmiletapes/summertime/releases/download/v0.4.0/summertime-0.4.0-windows-x64-setup.exe",
                        "size": {}
                    }}
                ]
            }}"#,
            MAX_DOWNLOAD_BYTES + 1
        );
        let parsed = parse_release_json(&oversized, TargetPlatform::Windows).expect("parsed");
        assert!(!parsed.can_download_installer());
        assert!(parsed.installer.is_none());
    }

    #[test]
    fn parse_sha256sums_handles_standard_binary_and_dot_slash_entries() {
        let sums = "\
# comment line\r\n\
e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  ./summertime-0.4.0-windows-x64-setup.exe\r\n\
ABCDEF0123456789ABCDEF0123456789ABCDEF0123456789ABCDEF0123456789 *summertime-0.4.0-macos-universal.pkg\n\
short_invalid_hash  summertime-0.4.0-linux.tar.zst\n";

        assert_eq!(
            parse_sha256sums(sums, "summertime-0.4.0-windows-x64-setup.exe").as_deref(),
            Some("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855")
        );
        assert_eq!(
            parse_sha256sums(sums, "summertime-0.4.0-macos-universal.pkg").as_deref(),
            Some("abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789")
        );
        assert_eq!(
            parse_sha256sums(sums, "summertime-0.4.0-linux.tar.zst"),
            None
        );
        assert_eq!(parse_sha256sums(sums, "missing.exe"), None);
    }

    #[test]
    fn checksum_mismatch_deletes_temp_file() {
        let temp_path = std::env::temp_dir().join(format!(
            "summertime-test-mismatch-{}.tmp",
            std::process::id()
        ));
        fs::write(&temp_path, b"abc").expect("write temp file");
        assert!(temp_path.exists());

        let expected = "0000000000000000000000000000000000000000000000000000000000000000";
        #[cfg(target_os = "windows")]
        let actual = platform::sha256_file(&temp_path).expect("bcrypt sha256");
        #[cfg(not(target_os = "windows"))]
        let actual = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".to_owned();

        assert_eq!(
            actual,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let res = verify_and_cleanup_on_mismatch(&temp_path, &actual, expected);
        assert_eq!(res, Err(UpdateError::ChecksumMismatch));
        assert!(!temp_path.exists());
    }
}
