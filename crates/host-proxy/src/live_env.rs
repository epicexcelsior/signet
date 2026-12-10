//! Host-only configuration and HTTPS transport for the external gateways.
use base64::{engine::general_purpose::STANDARD, Engine};
use std::{
    fmt, fs,
    io::{Read, Write},
    os::{
        fd::AsRawFd,
        unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    },
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

pub const DEFAULT_SOLANA_RPC: &str = "https://api.devnet.solana.com";

#[derive(Clone)]
pub struct LiveConfig {
    pub gh_repo: Option<String>,
    pub gh_pat: Option<String>,
    pub webhook_url: Option<String>,
    pub solana_keypair: Option<PathBuf>,
    pub solana_rpc: String,
    pub solana_recipient: Option<String>,
}

impl fmt::Debug for LiveConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LiveConfig")
            .field("gh_repo", &self.gh_repo)
            .field("gh_pat", &self.gh_pat.as_ref().map(|_| "[REDACTED]"))
            .field(
                "webhook_url",
                &self.webhook_url.as_ref().map(|_| "[REDACTED]"),
            )
            .field("solana_keypair", &self.solana_keypair)
            .field("solana_rpc", &https_host(&self.solana_rpc).ok())
            .field("solana_recipient", &self.solana_recipient)
            .finish()
    }
}

pub fn config_path(path: Option<&Path>) -> Result<PathBuf, String> {
    match path {
        Some(path) if path.is_absolute() => Ok(path.into()),
        Some(path) => std::env::current_dir()
            .map(|dir| dir.join(path))
            .map_err(|e| e.to_string()),
        None => Ok(home_dir()?.join(".config/signet-live.env")),
    }
}

fn home_dir() -> Result<PathBuf, String> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or_else(|| "HOME must be an absolute path for live configuration".into())
}

impl LiveConfig {
    pub fn load(path: &Path) -> Result<Self, String> {
        if std::env::var_os("SIGNET_SANDBOX").is_some() {
            return Err("load live configuration on the host".into());
        }
        let path = config_path(Some(path))?;
        let file = open_host_file(&path)
            .map_err(|e| format!("open live configuration at {}: {e}", path.display()))?;
        let mode = file
            .metadata()
            .map_err(|e| e.to_string())?
            .permissions()
            .mode();
        if mode & 0o077 != 0 {
            return Err(format!(
                "live configuration is too permissive; run chmod 600 '{}'",
                path.display()
            ));
        }
        const MAX_CONFIG_BYTES: usize = 64 * 1024;
        let mut contents = String::new();
        file.take(MAX_CONFIG_BYTES as u64 + 1)
            .read_to_string(&mut contents)
            .map_err(|e| format!("read live configuration: {e}"))?;
        if contents.len() > MAX_CONFIG_BYTES {
            return Err("live configuration exceeds 64 KiB".into());
        }
        let mut config = Self {
            gh_repo: None,
            gh_pat: None,
            webhook_url: None,
            solana_keypair: None,
            solana_rpc: DEFAULT_SOLANA_RPC.into(),
            solana_recipient: None,
        };
        let mut seen = std::collections::HashSet::new();
        for (index, line) in contents.lines().enumerate() {
            if line.trim().is_empty() || line.trim_start().starts_with('#') {
                continue;
            }
            let (key, value) = line.split_once('=').ok_or_else(|| {
                format!(
                    "expected KEY=VALUE on live configuration line {}",
                    index + 1
                )
            })?;
            let key = key.trim();
            let value = value.trim_matches(' ');
            let value = ['\'', '"']
                .into_iter()
                .find_map(|quote| value.strip_prefix(quote)?.strip_suffix(quote))
                .unwrap_or(value);
            match key {
                "SIGNET_GH_REPO" => {
                    validate_github_repo(value)?;
                    config.gh_repo = Some(value.into());
                }
                "SIGNET_GH_PAT" => {
                    validate_pat(value)?;
                    config.gh_pat = Some(value.into());
                }
                "SIGNET_WEBHOOK_URL" => {
                    https_host(value)
                        .map_err(|_| "SIGNET_WEBHOOK_URL must be a valid HTTPS URL")?;
                    config.webhook_url = Some(value.into());
                }
                "SIGNET_SOLANA_KEYPAIR" => {
                    let path = match value.strip_prefix("~/") {
                        Some(relative) => home_dir()?.join(relative),
                        None => PathBuf::from(value),
                    };
                    crate::solana_gate::validate_host_keypair_file(&path)?;
                    config.solana_keypair = Some(path);
                }
                "SIGNET_SOLANA_RPC" => {
                    https_host(value).map_err(|_| "SIGNET_SOLANA_RPC must be a valid HTTPS URL")?;
                    config.solana_rpc = value.into();
                }
                "SIGNET_SOLANA_RECIPIENT" => {
                    crate::solana_gate::public_key(value)
                        .map_err(|_| "invalid SIGNET_SOLANA_RECIPIENT public key")?;
                    config.solana_recipient = Some(value.into());
                }
                _ => continue,
            }
            if !seen.insert(key) {
                return Err(format!("duplicate live configuration key {key}"));
            }
        }
        Ok(config)
    }
}

pub fn validate_github_repo(repo: &str) -> Result<(), String> {
    fn valid(part: &str) -> bool {
        !part.is_empty()
            && part != "."
            && !part.starts_with('-')
            && !part.contains("..")
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    }
    if !repo
        .split_once('/')
        .is_some_and(|(owner, name)| valid(owner) && valid(name))
    {
        return Err("invalid GitHub repository; expected owner/repo".into());
    }
    Ok(())
}

pub(crate) fn validate_pat(pat: &str) -> Result<(), String> {
    if pat.trim().is_empty() || pat.bytes().any(|byte| byte.is_ascii_control()) {
        return Err("GitHub PAT must be nonempty and contain no control characters".into());
    }
    Ok(())
}

pub(crate) fn github_basic(pat: &str) -> String {
    STANDARD.encode(format!("x-access-token:{pat}"))
}

pub(crate) fn redact_pat(text: &str, pat: Option<&str>) -> String {
    match pat.filter(|pat| !pat.is_empty()) {
        Some(pat) => redact_matches(text, &[&github_basic(pat), pat]),
        None => text.into(),
    }
}

pub fn redact_secrets(text: &str, config: &LiveConfig) -> String {
    let mut secrets = Vec::new();
    let basic = config.gh_pat.as_deref().map(github_basic);
    secrets.extend(config.gh_pat.as_deref());
    secrets.extend(basic.as_deref());
    for url in std::iter::once(config.solana_rpc.as_str()).chain(config.webhook_url.as_deref()) {
        secrets.push(url);
        if let Some((_, path)) = url
            .strip_prefix("https://")
            .and_then(|url| url.split(['?', '#']).next())
            .and_then(|url| url.split_once('/'))
        {
            secrets.push(path);
            secrets.extend(path.split('/').filter(|part| part.len() >= 8));
            secrets.extend(path.trim_end_matches('/').rsplit('/').next());
        }
        if let Some((_, query)) = url.split_once('?') {
            secrets.push(query);
            secrets.extend(
                query
                    .split(['&', '#'])
                    .filter_map(|pair| pair.split_once('=').map(|(_, value)| value)),
            );
        }
    }
    redact_matches(text, &secrets)
}

fn redact_matches(mut text: &str, secrets: &[&str]) -> String {
    let mut output = String::new();
    while let Some((start, len)) = secrets
        .iter()
        .filter(|secret| !secret.is_empty())
        .filter_map(|secret| text.find(secret).map(|start| (start, secret.len())))
        .min_by_key(|&(start, len)| (start, std::cmp::Reverse(len)))
    {
        output.push_str(&text[..start]);
        output.push_str("[REDACTED]");
        text = &text[start + len..];
    }
    output.push_str(text);
    output
}

/// Open each parent by descriptor so a symlink swap cannot redirect a later
/// open. The leaf is returned as a path relative to the retained descriptor.
fn host_file_parent(path: &Path) -> Result<(fs::File, PathBuf), String> {
    if !path.is_absolute()
        || path
            .components()
            .any(|part| matches!(part, Component::ParentDir))
    {
        return Err("host file must be an absolute path without '..'".into());
    }
    let name = path.file_name().ok_or("host file name missing")?;
    let open_dir = |path: &Path| {
        fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_PATH | libc::O_DIRECTORY | libc::O_NOFOLLOW)
            .open(path)
            .map_err(|e| format!("open host file parent without symlinks: {e}"))
    };
    let mut parent = open_dir(Path::new("/"))?;
    let fd_path =
        |parent: &fs::File| PathBuf::from(format!("/proc/self/fd/{}", parent.as_raw_fd()));
    for component in path
        .parent()
        .ok_or("host file parent missing")?
        .components()
    {
        if let Component::Normal(part) = component {
            parent = open_dir(&fd_path(&parent).join(part))?;
        }
    }
    let leaf = fd_path(&parent).join(name);
    Ok((parent, leaf))
}

pub(crate) fn host_file_metadata(path: &Path) -> Result<fs::Metadata, String> {
    let (_parent, leaf) = host_file_parent(path)?;
    let metadata = fs::symlink_metadata(leaf).map_err(|e| e.to_string())?;
    if !metadata.is_file() {
        return Err("host file must be a regular file without symlinks".into());
    }
    Ok(metadata)
}

pub(crate) fn open_host_file(path: &Path) -> Result<fs::File, String> {
    let (_parent, leaf) = host_file_parent(path)?;
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(leaf)
        .map_err(|e| format!("open regular host file without symlinks: {e}"))?;
    if !file.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("host file must be a regular file without symlinks".into());
    }
    Ok(file)
}

pub(crate) fn https_host(url: &str) -> Result<&str, String> {
    let invalid = || "expected an HTTPS URL without user info or control characters".to_string();
    let authority = url
        .strip_prefix("https://")
        .ok_or_else(invalid)?
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default();
    if authority.is_empty()
        || authority
            .bytes()
            .any(|b| !b.is_ascii_alphanumeric() && !b".-:[]".contains(&b))
        || url
            .chars()
            .any(|ch| ch.is_control() || ch.is_whitespace() || ch == '\\')
    {
        return Err(invalid());
    }
    let host = if authority.starts_with('[') {
        authority
            .split_once(']')
            .map(|(host, _)| &authority[..=host.len()])
            .ok_or_else(invalid)?
    } else {
        authority.split(':').next().unwrap_or_default()
    };
    if host.is_empty() {
        return Err(invalid());
    }
    Ok(host)
}

#[derive(Debug)]
pub struct HttpsResponse {
    pub status: u16,
    pub body: Vec<u8>,
}

struct CurlConfig(PathBuf);

impl Drop for CurlConfig {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn https_request(
    method: &str,
    url: &str,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
) -> Result<HttpsResponse, String> {
    https_request_with_timeout(method, url, headers, body, Duration::from_secs(25))
}

pub(crate) fn https_request_with_timeout(
    method: &str,
    url: &str,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
    timeout: Duration,
) -> Result<HttpsResponse, String> {
    https_host(url)?;
    if method.is_empty() || !method.bytes().all(|b| b.is_ascii_uppercase()) {
        return Err("invalid HTTPS request method".into());
    }
    if std::env::var_os("SIGNET_SANDBOX").is_some() {
        return Err("make live HTTPS requests on the host".into());
    }
    let quote = |value: &str| value.replace('\\', "\\\\").replace('"', "\\\"");
    let mut contents = format!("url = \"{}\"\n", quote(url));
    for (name, value) in headers {
        if name.is_empty()
            || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            || value.bytes().any(|b| b.is_ascii_control())
        {
            return Err("invalid HTTPS request header".into());
        }
        contents.push_str(&format!("header = \"{name}: {}\"\n", quote(value)));
    }
    let dir = Path::new("/tmp").join(format!("signet-curl-{:032x}", rand::random::<u128>()));
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&dir)
        .map_err(|e| format!("create curl config directory: {e}"))?;
    let config = CurlConfig(dir);
    let path = config.0.join("request.conf");
    crate::playground::write_secret(&path, contents.as_bytes())?;

    // Neither curl diagnostics nor an upstream error body is trusted with secrets.
    let mut command = Command::new("curl");
    command
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .args(["--disable", "--silent", "--show-error", "--max-time"])
        .arg(format!("{:.3}", timeout.as_secs_f64().clamp(0.001, 25.0)))
        .args([
            "--proto",
            "=https",
            "--globoff",
            "--max-filesize",
            "1048576",
            "--request",
            method,
            "--write-out",
            "\n%{http_code}",
            "--config",
        ])
        .arg(path)
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if body.is_some() {
        command.args(["--data-binary", "@-"]).stdin(Stdio::piped());
    } else {
        command.stdin(Stdio::null());
    }
    let mut child = command.spawn().map_err(|e| format!("start curl: {e}"))?;
    let stdin = child.stdin.take();
    let (output, written) = std::thread::scope(|scope| {
        let writer = body
            .zip(stdin)
            .map(|(body, mut stdin)| scope.spawn(move || stdin.write_all(body)));
        let output = child.wait_with_output();
        let written = writer.map(|writer| writer.join().expect("curl stdin writer panicked"));
        (output, written)
    });
    let output = output.map_err(|e| format!("wait for curl: {e}"))?;
    if !output.status.success() {
        return Err(format!("HTTPS request failed (curl {})", output.status));
    }
    if let Some(Err(e)) = written {
        return Err(format!("write HTTPS request body: {e}"));
    }
    let mut body = output.stdout;
    let split = body
        .iter()
        .rposition(|b| *b == b'\n')
        .ok_or("missing HTTPS response status")?;
    let status = std::str::from_utf8(&body[split + 1..])
        .ok()
        .and_then(|code| code.parse().ok())
        .filter(|status| (100..=599).contains(status))
        .ok_or("invalid HTTPS response status")?;
    body.truncate(split);
    Ok(HttpsResponse { status, body })
}
