//! Host-owned connector declarations and receipt-gated HTTPS execution.
//! `auth_header` is a header *name*, never a credential. Values come exclusively
//! from SIGNET_* references in a private host file, and never enter argv or MCP.
use crate::{
    audit::AuditLog,
    gateway::{authorize_receipt, challenge, request_receipt},
    transport::SignetTransport,
};
use serde_json::{json, Value};
use signet_proto::{ChallengeRequest, RiskTier};
use std::{
    collections::{BTreeMap, HashSet},
    io::Read,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug)]
pub struct ConnectorSpec {
    pub name: String,
    pub method: String,
    pub url: Option<String>,
    pub url_env: Option<String>,
    pub auth_header: Option<String>,
    pub auth_header_env: Option<String>,
    pub min_tier: RiskTier,
    pub description: String,
}

/// Intentionally small TOML subset: connector array tables, quoted strings,
/// escapes in double quotes, and comments outside strings. Reject unknown keys,
/// duplicates and syntax rather than interpreting a partially parsed policy.
pub fn parse_connectors(text: &str) -> Result<Vec<ConnectorSpec>, String> {
    if text.len() > 64 * 1024 {
        return Err("connector configuration exceeds 64 KiB".into());
    }
    let mut tables = Vec::new();
    let mut current: Option<BTreeMap<String, String>> = None;
    for (index, line) in text.lines().enumerate() {
        let line = strip_comment(line)?.trim();
        if line.is_empty() {
            continue;
        }
        if line == "[[connector]]" {
            if let Some(fields) = current.take() {
                tables.push(fields);
            }
            current = Some(BTreeMap::new());
            continue;
        }
        let fields = current.as_mut().ok_or("fields must follow [[connector]]")?;
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| format!("invalid connector line {}", index + 1))?;
        let key = key.trim();
        if !matches!(
            key,
            "name"
                | "method"
                | "url"
                | "url_env"
                | "auth_header"
                | "auth_header_env"
                | "min_tier"
                | "description"
        ) {
            return Err(format!("unknown connector field on line {}", index + 1));
        }
        let value = parse_string(value.trim())
            .map_err(|_| format!("invalid quoted string on connector line {}", index + 1))?;
        if fields.insert(key.into(), value).is_some() {
            return Err(format!("duplicate connector field on line {}", index + 1));
        }
    }
    if let Some(fields) = current {
        tables.push(fields);
    }
    let mut specs = Vec::new();
    let mut names = HashSet::new();
    for mut fields in tables {
        let method = fields.remove("method").ok_or("connector method missing")?;
        let floor = method_floor(&method)?;
        let min_tier = match fields.remove("min_tier").as_deref() {
            None => floor,
            Some("T0") => RiskTier::T0,
            Some("T1") => RiskTier::T1,
            Some("T2") => RiskTier::T2,
            Some("T3") => RiskTier::T3,
            _ => return Err("invalid connector min_tier".into()),
        };
        let spec = ConnectorSpec {
            name: fields.remove("name").ok_or("connector name missing")?,
            method,
            url: fields.remove("url"),
            url_env: fields.remove("url_env"),
            auth_header: fields.remove("auth_header"),
            auth_header_env: fields.remove("auth_header_env"),
            min_tier,
            description: fields.remove("description").unwrap_or_default(),
        };
        validate_spec(&spec)?;
        if !names.insert(spec.name.clone()) {
            return Err("duplicate connector name".into());
        }
        specs.push(spec);
    }
    Ok(specs)
}
fn strip_comment(line: &str) -> Result<&str, String> {
    let mut quote = None;
    let mut escaped = false;
    for (i, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match (quote, ch) {
            (Some('"'), '\\') => escaped = true,
            (Some(q), c) if q == c => quote = None,
            (None, '\'' | '"') => quote = Some(ch),
            (None, '#') => return Ok(&line[..i]),
            _ => {}
        }
    }
    if quote.is_some() {
        return Err("unterminated connector string".into());
    }
    Ok(line)
}
fn parse_string(value: &str) -> Result<String, String> {
    if let Some(value) = value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')) {
        if value.contains('\'') {
            return Err("invalid literal string".into());
        }
        return Ok(value.into());
    }
    if value.len() < 2 || !value.starts_with('"') || !value.ends_with('"') {
        return Err("expected quoted string".into());
    }
    let mut chars = value[1..value.len() - 1].chars();
    let mut result = String::new();
    while let Some(ch) = chars.next() {
        if ch == '"' || ch.is_control() {
            return Err("unescaped quote or control in string".into());
        }
        if ch != '\\' {
            result.push(ch);
            continue;
        }
        let escaped = match chars.next().ok_or("incomplete string escape")? {
            '"' => '"',
            '\\' => '\\',
            'b' => '\u{8}',
            't' => '\t',
            'n' => '\n',
            'f' => '\u{c}',
            'r' => '\r',
            kind @ ('u' | 'U') => {
                let count = if kind == 'u' { 4 } else { 8 };
                let mut code = 0u32;
                for _ in 0..count {
                    code = code
                        .checked_mul(16)
                        .and_then(|code| chars.next()?.to_digit(16)?.checked_add(code))
                        .ok_or("invalid Unicode escape")?;
                }
                char::from_u32(code).ok_or("invalid Unicode scalar")?
            }
            _ => return Err("unsupported string escape".into()),
        };
        result.push(escaped);
    }
    Ok(result)
}
fn method_floor(method: &str) -> Result<RiskTier, String> {
    match method {
        "GET" => Ok(RiskTier::T1),
        "POST" | "PUT" | "PATCH" | "DELETE" => Ok(RiskTier::T2),
        _ => Err("connector method must be GET, POST, PUT, PATCH or DELETE".into()),
    }
}
fn validate_env_name(name: &str) -> Result<(), String> {
    if !name.starts_with("SIGNET_")
        || name.len() <= 7
        || name.len() > 128
        || !name
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
    {
        return Err("connector environment references must be SIGNET_* names".into());
    }
    Ok(())
}
pub fn validate_https_url(url: &str) -> Result<&str, String> {
    crate::live_env::https_host(url)?;
    if url.len() > 4096 || url.contains('#') {
        return Err("invalid connector HTTPS URL".into());
    }
    let authority = url
        .strip_prefix("https://")
        .ok_or("HTTPS required")?
        .split(['/', '?'])
        .next()
        .ok_or("HTTPS authority missing")?;
    let (host, port) = if authority.starts_with('[') {
        let end = authority.find(']').ok_or("invalid HTTPS IPv6 authority")?;
        let host = &authority[..=end];
        host[1..host.len() - 1]
            .parse::<std::net::Ipv6Addr>()
            .map_err(|_| "invalid IPv6 host")?;
        (host, &authority[end + 1..])
    } else {
        let split = authority.find(':').unwrap_or(authority.len());
        let host = &authority[..split];
        if host.is_empty()
            || host.ends_with('.')
            || host.split('.').any(|p| {
                p.is_empty()
                    || p.starts_with('-')
                    || p.ends_with('-')
                    || !p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
        {
            return Err("invalid HTTPS hostname".into());
        }
        (host, &authority[split..])
    };
    if !port.is_empty()
        && (!port.starts_with(':')
            || port[1..].parse::<u16>().ok().filter(|p| *p != 0).is_none()
            || !port[1..].bytes().all(|b| b.is_ascii_digit()))
    {
        return Err("invalid HTTPS port".into());
    }
    Ok(host)
}
pub fn validate_spec(spec: &ConnectorSpec) -> Result<(), String> {
    if !(1..=48).contains(&spec.name.len())
        || !spec
            .name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
    {
        return Err("connector name must match [a-z0-9_-]{1,48}".into());
    }
    if spec.min_tier < method_floor(&spec.method)? {
        return Err("connector min_tier is below its method floor".into());
    }
    match (&spec.url, &spec.url_env) {
        (Some(url), None) => {
            validate_https_url(url)?;
        }
        (None, Some(name)) => validate_env_name(name)?,
        _ => return Err("connector requires exactly one of url or url_env".into()),
    }
    if let Some(name) = &spec.auth_header_env {
        validate_env_name(name)?;
    }
    if let Some(name) = &spec.auth_header {
        if spec.auth_header_env.is_none()
            || name.is_empty()
            || name.len() > 64
            || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            || matches!(
                name.to_ascii_lowercase().as_str(),
                "host" | "content-length" | "transfer-encoding" | "connection"
            )
        {
            return Err("auth_header must be a header name paired with auth_header_env; literal credentials are forbidden".into());
        }
    }
    if spec.description.len() > 512 || spec.description.chars().any(char::is_control) {
        return Err("connector description must be at most 512 bytes without controls".into());
    }
    Ok(())
}

pub fn default_config_path() -> Result<PathBuf, String> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .map(|p| p.join(".config/signet-connectors.toml"))
        .ok_or_else(|| "absolute HOME required".into())
}
pub fn load_connectors(path: &Path) -> Result<Vec<ConnectorSpec>, String> {
    if std::env::var_os("SIGNET_SANDBOX").is_some() {
        return Err("load connectors on the host".into());
    }
    let path = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| e.to_string())?
            .join(path)
    };
    let mut contents = String::new();
    crate::live_env::open_host_file(&path)?
        .take(64 * 1024 + 1)
        .read_to_string(&mut contents)
        .map_err(|_| "read connector configuration failed")?;
    parse_connectors(&contents)
}
pub fn redacted_summary(specs: &[ConnectorSpec]) -> Value {
    Value::Array(
        specs
            .iter()
            .map(|s| {
                json!({
                    "name":s.name, "method":s.method,
                    "host":s.url.as_deref().and_then(|url| validate_https_url(url).ok()),
                    "url_env":s.url_env, "min_tier":s.min_tier, "description":s.description,
                })
            })
            .collect(),
    )
}

/// Values are read only from the private host file, not inherited process env.
/// Do not include lines or values in diagnostics: they may contain credentials.
fn resolve_env(path: &Path, wanted: &str) -> Result<String, String> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    validate_env_name(wanted)?;
    if std::env::var_os("SIGNET_SANDBOX").is_some() {
        return Err("resolve connector credentials on the host".into());
    }
    let file = crate::live_env::open_host_file(path)?;
    let meta = file
        .metadata()
        .map_err(|_| "connector env metadata failed")?;
    if meta.permissions().mode() & 0o777 != 0o600
        || meta.uid() != unsafe { libc::geteuid() }
        || meta.nlink() != 1
    {
        return Err("connector env file must be owned, mode 0600, with no hard links".into());
    }
    let mut text = String::new();
    file.take(64 * 1024 + 1)
        .read_to_string(&mut text)
        .map_err(|_| "read connector env failed")?;
    if text.len() > 64 * 1024 {
        return Err("connector env exceeds 64 KiB".into());
    }
    let mut result = None;
    for line in text.lines().filter(|l| !l.trim_start().starts_with('#')) {
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        if name.trim() != wanted {
            continue;
        }
        if result.is_some() {
            return Err("duplicate connector env reference".into());
        }
        let value = value.trim();
        let value = ['\'', '"']
            .into_iter()
            .find_map(|q| value.strip_prefix(q)?.strip_suffix(q))
            .unwrap_or(value);
        if value.is_empty() || value.chars().any(char::is_control) {
            return Err("invalid connector env value".into());
        }
        result = Some(value.to_string());
    }
    result.ok_or_else(|| format!("missing host connector reference {wanted}"))
}

pub struct ConnectorAction {
    name: String,
    method: String,
    host: String,
    url: String,
    body: Option<String>,
    request: ChallengeRequest,
}
impl ConnectorAction {
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn method(&self) -> &str {
        &self.method
    }
    pub fn host(&self) -> &str {
        &self.host
    }
    pub fn challenge(&self) -> &ChallengeRequest {
        &self.request
    }
    pub fn prepare(
        spec: &ConnectorSpec,
        body: Option<&str>,
        env_path: &Path,
    ) -> Result<Self, String> {
        validate_spec(spec)?;
        if body.is_some_and(|b| b.len() > 32 * 1024) {
            return Err("connector body exceeds 32 KiB".into());
        }
        if spec.method == "GET" && body.is_some() {
            return Err("GET connectors cannot send a body".into());
        }
        let url = match (&spec.url, &spec.url_env) {
            (Some(url), None) => url.clone(),
            (None, Some(name)) => resolve_env(env_path, name)?,
            _ => return Err("invalid connector URL configuration".into()),
        };
        let host = validate_https_url(&url)
            .map_err(|_| "invalid host connector URL")?
            .to_string();
        // Include the complete URL as well as the visible host, so approval
        // cannot be reused for a different path, query, method or request body.
        let canonical = json!([
            "SIGNET_CONNECTOR_V1",
            spec.name,
            spec.method,
            host,
            url,
            body
        ])
        .to_string();
        let body_hash = hex::encode(signet_proto::keccak256(body.unwrap_or_default().as_bytes()));
        let request = challenge(
            "connector",
            canonical.as_bytes(),
            spec.min_tier,
            vec![
                format!("CONNECTOR {}", spec.name),
                format!("{} {host}", spec.method),
                format!("body bytes: {}", body.map_or(0, str::len)),
                format!("body hash: {}", &body_hash[..16]),
            ],
        );
        Ok(Self {
            name: spec.name.clone(),
            method: spec.method.clone(),
            host,
            url,
            body: body.map(str::to_string),
            request,
        })
    }
}

/// Injection point exercises approval ordering without making an external call.
pub fn execute_connector_with(
    action: &ConnectorAction,
    transport: &mut dyn SignetTransport,
    audit: &AuditLog,
    execute: impl FnOnce(&ConnectorAction) -> Result<Value, String>,
) -> Result<Value, String> {
    let receipt = request_receipt(action.challenge(), transport, audit)?;
    authorize_receipt(
        action.challenge(),
        &receipt,
        transport.expected_pubkey(),
        audit,
    )?;
    let result = execute(action)?;
    Ok(json!({"name":action.name,"host":action.host,"result":result,"receipt":receipt}))
}
pub fn execute_connector(
    spec: &ConnectorSpec,
    body: Option<&str>,
    env_path: &Path,
    transport: &mut dyn SignetTransport,
    audit: &AuditLog,
) -> Result<Value, String> {
    let action = ConnectorAction::prepare(spec, body, env_path)?;
    execute_connector_with(&action, transport, audit, |a| {
        // Load auth only after the verified decision. https_request uses a 0600
        // curl config in a 0700 host directory; no URL/token appears in argv.
        let auth = spec
            .auth_header_env
            .as_deref()
            .map(|name| resolve_env(env_path, name))
            .transpose()?;
        let mut headers = vec![("Content-Type", "application/json")];
        if let Some(value) = auth.as_deref() {
            headers.push((
                spec.auth_header.as_deref().unwrap_or("Authorization"),
                value,
            ));
        }
        let response = crate::live_env::https_request(
            &a.method,
            &a.url,
            &headers,
            a.body.as_deref().map(str::as_bytes),
        )?;
        if !(200..300).contains(&response.status) {
            return Err(format!("connector returned HTTP {}", response.status));
        }
        // An arbitrary provider may echo credentials. Return status only.
        Ok(json!({"http_status":response.status,"delivered":true}))
    })
}

/// JSON configuration snippets; replace the upstream placeholder with the
/// actual MCP server command. The wrapper's stdin/stdout remain MCP-only.
pub fn render_mcp_configs(executable: &str, wrapper_args: &[String], upstream: &[String]) -> Value {
    let mut args = vec!["mcp-proxy".to_string()];
    args.extend_from_slice(wrapper_args);
    args.push("--".into());
    args.extend_from_slice(upstream);
    let mut command = vec![executable.to_string()];
    command.extend(args.clone());
    json!({
        "opencode":{"mcp":{"signet":{"type":"local","command":command,"enabled":true}}},
        "claude":{"mcpServers":{"signet":{"command":executable,"args":args}}},
        "cursor":{"mcpServers":{"signet":{"command":executable,"args":args}}},
        "codex":{"mcp_servers":{"signet":{"command":executable,"args":args}}}
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoted_toml_strings_preserve_comments_escapes_and_unicode() {
        assert_eq!(
            parse_string(r#""quote: \" # \\ \u03bb \U0001F680""#).unwrap(),
            "quote: \" # \\ λ 🚀"
        );
        assert_eq!(
            strip_comment("name = 'a#b' # outside").unwrap(),
            "name = 'a#b' "
        );
        for value in [
            "\"",
            "\"bad\\q\"",
            "\"bad\\uD800\"",
            "\"bad\"quote\"",
            "unquoted",
        ] {
            assert!(parse_string(value).is_err(), "{value}");
        }
    }
}
