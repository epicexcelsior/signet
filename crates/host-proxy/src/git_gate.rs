//! Push immutable, reviewed commits through a trusted temporary bare repository.
//! Agent-controlled .git/config and hooks are never executed by host-side Git.
use crate::{
    audit::AuditLog,
    gateway::{authorize_receipt, challenge, request_receipt},
    live_env::{github_basic, redact_pat, validate_github_repo, validate_pat},
    playground::{git, safe_git},
    transport::SignetTransport,
};
use signet_proto::{ChallengeRequest, RiskTier, SignedReceipt};
use std::fs;
use std::io::Read;
use std::os::{
    fd::AsRawFd,
    unix::fs::{DirBuilderExt, OpenOptionsExt},
};
use std::path::{Path, PathBuf};
use std::process::Command;

const GITHUB_HTTPS: &str = "https://github.com/";

pub fn github_commit_url(remote: &str, commit: &str) -> Option<String> {
    let repo = remote.strip_prefix(GITHUB_HTTPS)?.trim_end_matches('/');
    let repo = repo.strip_suffix(".git").unwrap_or(repo);
    validate_github_repo(repo).ok()?;
    if commit.len() != 40 || !commit.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some(format!("{GITHUB_HTTPS}{repo}/commit/{commit}"))
}

pub(crate) fn github_git(pat: &str) -> Result<Command, String> {
    validate_pat(pat)?;
    let mut command = safe_git();
    command
        .args([
            "-c",
            "http.followRedirects=false",
            "-c",
            "http.lowSpeedLimit=1",
            "-c",
            "http.lowSpeedTime=25",
        ])
        .env("GIT_CONFIG_COUNT", "1")
        .env("GIT_CONFIG_KEY_0", "http.https://github.com/.extraheader")
        .env(
            "GIT_CONFIG_VALUE_0",
            format!("AUTHORIZATION: basic {}", github_basic(pat)),
        );
    Ok(command)
}

pub fn validate_branch(branch: &str) -> Result<(&str, bool), String> {
    let (branch, force) = branch
        .strip_prefix('+')
        .map_or((branch, false), |v| (v, true));
    if branch.is_empty()
        || branch.starts_with('-')
        || branch.contains("..")
        || branch.contains("//")
        || branch.ends_with('/')
        || branch.ends_with('.')
        || branch
            .split('/')
            .any(|p| p.is_empty() || p.starts_with('.') || p.ends_with(".lock"))
        || !branch
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_./".contains(&b))
    {
        return Err("invalid Git branch".into());
    }
    Ok((branch, force))
}

pub fn validate_remote(remote: &str) -> Result<(), String> {
    if remote.is_empty()
        || remote.starts_with('-')
        || remote.contains("..")
        || !remote
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/_-.:@".contains(&b))
        || remote.starts_with("ext:")
        || remote.starts_with("file:")
    {
        return Err("invalid Git remote: use an isolated /tmp path or https URL".into());
    }
    if remote.starts_with('/') {
        let resolved = fs::canonicalize(remote).map_err(|e| format!("resolve Git remote: {e}"))?;
        if !resolved.starts_with("/tmp") {
            return Err("local Git remote must be isolated below /tmp".into());
        }
    } else if !remote.starts_with("https://") {
        return Err("Git remote must be an isolated /tmp path or https URL; SSH personal configuration is not used".into());
    }
    Ok(())
}

pub struct GitPush {
    staging: PathBuf,
    remote: String,
    branch: String,
    force: bool,
    commit: String,
    challenge: ChallengeRequest,
}
impl Drop for GitPush {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.staging);
    }
}
impl GitPush {
    pub fn challenge(&self) -> &ChallengeRequest {
        &self.challenge
    }
    pub fn commit(&self) -> &str {
        &self.commit
    }
    pub fn prepare(repo: &Path, remote: &str, branch: &str, force: bool) -> Result<Self, String> {
        validate_remote(remote)?;
        let (branch, ref_force) = validate_branch(branch)?;
        let force = force || ref_force;
        let repo = fs::canonicalize(repo).map_err(|e| e.to_string())?;
        if !repo.starts_with("/tmp") {
            return Err("Git work directory must be isolated below /tmp".into());
        }
        let git_dir = repo.join(".git");
        let metadata = fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
            .open(&git_dir)
            .map_err(|e| format!("open Git metadata without symlinks: {e}"))?;
        let reference = format!("refs/heads/{branch}");
        let commit = match open_beneath(&metadata, Path::new(&reference), false) {
            Ok(file) => read_ref(file)?.trim().to_string(),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => read_ref(
                open_beneath(&metadata, Path::new("packed-refs"), false)
                    .map_err(|e| e.to_string())?,
            )?
            .lines()
            .find_map(|line| {
                line.split_once(' ')
                    .filter(|(_, name)| *name == reference)
                    .map(|(sha, _)| sha.to_string())
            })
            .ok_or("branch ref not found")?,
            Err(error) => return Err(format!("cannot open branch safely: {error}")),
        };
        if commit.len() != 40 || !commit.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("invalid commit SHA".into());
        }
        let staging = Path::new("/tmp").join(format!("signet-git-{:032x}", rand::random::<u128>()));
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&staging)
            .map_err(|e| e.to_string())?;
        let req = challenge(
            "git",
            serde_json::json!(["SIGNET_GIT_PUSH_V1", remote, branch, force, commit])
                .to_string()
                .as_bytes(),
            if force { RiskTier::T3 } else { RiskTier::T2 },
            vec![
                format!("{}{branch}", if force { "FORCE PUSH " } else { "PUSH " }),
                format!("remote: {remote}"),
                format!("commit: {commit}"),
            ],
        );
        let action = Self {
            staging,
            remote: remote.into(),
            branch: branch.into(),
            force,
            commit,
            challenge: req,
        };
        git(&action.staging, &["init", "--bare"])?;
        copy_objects(
            &open_beneath(&metadata, Path::new("objects"), true).map_err(|e| e.to_string())?,
            &action.staging.join("objects"),
        )?;
        git(
            &action.staging,
            &["cat-file", "-e", &format!("{}^{{commit}}", action.commit)],
        )?;
        Ok(action)
    }
}

// Anchor each open to a live directory descriptor. O_NOFOLLOW on every component
// prevents an agent swapping metadata paths into host symlinks during the snapshot.
fn open_beneath(root: &fs::File, path: &Path, directory: bool) -> std::io::Result<fs::File> {
    let parts: Vec<_> = path.components().collect();
    let mut file = root.try_clone()?;
    for (i, part) in parts.iter().enumerate() {
        if !matches!(part, std::path::Component::Normal(_)) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "invalid Git metadata path",
            ));
        }
        let target = PathBuf::from(format!("/proc/self/fd/{}", file.as_raw_fd())).join(part);
        file = fs::OpenOptions::new()
            .read(true)
            .custom_flags(
                libc::O_NOFOLLOW
                    | libc::O_NONBLOCK
                    | if i + 1 < parts.len() || directory {
                        libc::O_DIRECTORY
                    } else {
                        0
                    },
            )
            .open(target)?;
    }
    Ok(file)
}
fn read_ref(file: fs::File) -> Result<String, String> {
    if !file.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("Git ref must be a regular file".into());
    }
    let mut text = String::new();
    file.take(1024 * 1024 + 1)
        .read_to_string(&mut text)
        .map_err(|e| e.to_string())?;
    if text.len() > 1024 * 1024 {
        return Err("Git refs exceed size bound".into());
    }
    Ok(text)
}
fn copy_objects(src: &fs::File, dest: &Path) -> Result<(), String> {
    for entry in
        fs::read_dir(format!("/proc/self/fd/{}", src.as_raw_fd())).map_err(|e| e.to_string())?
    {
        let entry = entry.map_err(|e| e.to_string())?;
        let kind = entry.file_type().map_err(|e| e.to_string())?;
        if kind.is_symlink() {
            return Err("symlink Git objects forbidden".into());
        }
        // Never import object alternates (which can name arbitrary host paths).
        if entry.file_name() == "info" {
            continue;
        }
        let target = dest.join(entry.file_name());
        if kind.is_dir() {
            fs::create_dir_all(&target).map_err(|e| e.to_string())?;
            copy_objects(
                &open_beneath(src, Path::new(&entry.file_name()), true)
                    .map_err(|e| e.to_string())?,
                &target,
            )?;
        } else if kind.is_file() {
            let mut source = open_beneath(src, Path::new(&entry.file_name()), false)
                .map_err(|e| e.to_string())?;
            if !source.metadata().map_err(|e| e.to_string())?.is_file() {
                return Err("non-regular Git object forbidden".into());
            }
            std::io::copy(
                &mut source,
                &mut fs::File::create(target).map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
        } else {
            return Err("non-regular Git object forbidden".into());
        }
    }
    Ok(())
}

pub fn execute_verified_git_push(
    action: &GitPush,
    receipt: &SignedReceipt,
    pin: Option<&[u8]>,
    audit: &AuditLog,
) -> Result<String, String> {
    execute_verified_git_push_with_pat(action, None, receipt, pin, audit)
}

pub fn execute_verified_git_push_with_pat(
    action: &GitPush,
    pat: Option<&str>,
    receipt: &SignedReceipt,
    pin: Option<&[u8]>,
    audit: &AuditLog,
) -> Result<String, String> {
    authorize_receipt(&action.challenge, receipt, pin, audit)?;
    let remote_command = || match pat.filter(|_| action.remote.starts_with(GITHUB_HTTPS)) {
        Some(token) => github_git(token),
        None => Ok(safe_git()),
    };
    let reference = format!("refs/heads/{}", action.branch);
    let mut command = remote_command()?;
    command.current_dir(&action.staging).arg("push");
    if action.force {
        command.arg("--force");
    }
    let out = command
        .arg("--")
        .arg(&action.remote)
        .arg(format!("{}:{reference}", action.commit))
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!(
            "approved Git push failed: {}",
            redact_pat(&String::from_utf8_lossy(&out.stderr), pat)
        ));
    }
    let verified = remote_command()?
        .current_dir(&action.staging)
        .args([
            "ls-remote",
            "--exit-code",
            "--refs",
            "--",
            &action.remote,
            &reference,
        ])
        .output()
        .map_err(|error| format!("Git accepted the push but ref verification failed: {error}"))?;
    let expected = format!("{}\t{reference}", action.commit);
    if !verified.status.success()
        || String::from_utf8_lossy(&verified.stdout).trim_end() != expected
    {
        return Err(
            "Git accepted the push but the remote ref could not be verified at the approved commit"
                .into(),
        );
    }
    Ok(action.commit.clone())
}
pub fn request_and_execute_git_push(
    action: &GitPush,
    transport: &mut dyn SignetTransport,
    audit: &AuditLog,
) -> Result<String, String> {
    request_and_execute_git_push_with_pat(action, None, transport, audit)
}

pub fn request_and_execute_git_push_with_pat(
    action: &GitPush,
    pat: Option<&str>,
    transport: &mut dyn SignetTransport,
    audit: &AuditLog,
) -> Result<String, String> {
    let receipt = request_receipt(&action.challenge, transport, audit)?;
    execute_verified_git_push_with_pat(action, pat, &receipt, transport.expected_pubkey(), audit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    #[test]
    fn github_auth_is_ephemeral_and_git_errors_scrub_raw_and_basic_tokens() {
        let pat = "fake_test_pat";
        let basic = github_basic(pat);
        let header = format!("AUTHORIZATION: basic {basic}");
        let command = github_git(pat).unwrap();
        let env: std::collections::BTreeMap<_, _> = command.get_envs().collect();
        assert_eq!(env[OsStr::new("GIT_CONFIG_COUNT")], Some(OsStr::new("1")));
        assert_eq!(
            env[OsStr::new("GIT_CONFIG_KEY_0")],
            Some(OsStr::new("http.https://github.com/.extraheader"))
        );
        assert_eq!(
            env[OsStr::new("GIT_CONFIG_VALUE_0")],
            Some(OsStr::new(&header))
        );
        assert!(command.get_args().all(|arg| {
            let arg = arg.to_string_lossy();
            !arg.contains(pat) && !arg.contains(&basic)
        }));
        let stderr = format!("trace: {header}\nfatal: token {pat} rejected");
        assert_eq!(
            redact_pat(&stderr, Some(pat)),
            "trace: AUTHORIZATION: basic [REDACTED]\nfatal: token [REDACTED] rejected"
        );
    }
}
