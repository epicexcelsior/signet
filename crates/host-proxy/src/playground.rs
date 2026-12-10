//! Disposable demo state. Reset only owned, marked directories below /tmp.
use crate::audit::AuditLog;
use ed25519_dalek::SigningKey;
use rand::RngCore;
use serde::Serialize;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::os::{
    fd::AsRawFd,
    unix::fs::{OpenOptionsExt, PermissionsExt},
};
use std::path::{Component, Path, PathBuf};
use std::process::Command;

pub const DEFAULT_PLAYGROUND: &str = "/tmp/signet-playground";
const MARKER: &str = ".signet-playground-v1";

/// Demo files stay in isolated temp state, without personal configuration.
pub fn validate_state_file(path: &Path) -> Result<(), String> {
    if !path.is_absolute()
        || !path.starts_with("/tmp")
        || path
            .components()
            .any(|c| !matches!(c, Component::RootDir | Component::Normal(_)))
    {
        return Err("demo state file must be an absolute path below /tmp".into());
    }
    let parent = path.parent().ok_or("state file parent missing")?;
    if fs::canonicalize(parent).map_err(|e| e.to_string())? != parent {
        return Err("symlink state directory forbidden".into());
    }
    if fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err("symlink state file forbidden".into());
    }
    Ok(())
}

pub fn validate_dir(dir: &Path) -> Result<(), String> {
    if !dir.is_absolute()
        || !dir.starts_with("/tmp")
        || dir.components().count() < 3
        || dir
            .components()
            .any(|c| !matches!(c, Component::RootDir | Component::Normal(_)))
        || std::env::var_os("HOME").is_some_and(|home| dir == Path::new(&home))
    {
        return Err(
            "unsafe playground path: use an absolute dedicated directory below /tmp".into(),
        );
    }
    let mut part = PathBuf::new();
    for c in dir.components() {
        part.push(c);
        match fs::symlink_metadata(&part) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err("unsafe playground symlink".into())
            }
            Ok(_) => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(())
}

pub struct PlaygroundLock(File, PathBuf);

impl PlaygroundLock {
    /// Reset while retaining exclusive ownership, including across the directory replacement.
    pub fn reset(&self) -> Result<PlaygroundSummary, String> {
        reset_owned_playground(&self.1)
    }
}

impl Drop for PlaygroundLock {
    fn drop(&mut self) {
        // fork inherits the open file description until exec closes CLOEXEC
        // descriptors. Unlock explicitly so a concurrent spawn cannot prolong
        // ownership after this guard is dropped in the parent.
        unsafe {
            libc::flock(self.0.as_raw_fd(), libc::LOCK_UN);
        }
    }
}

/// Reset and a gateway cannot own the same playground, including across processes.
pub fn lock_playground(dir: &Path) -> Result<PlaygroundLock, String> {
    validate_dir(dir)?;
    let name = dir
        .file_name()
        .ok_or("missing playground name")?
        .to_string_lossy();
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(dir.with_file_name(format!(".{name}.signet-lock")))
        .map_err(|e| e.to_string())?;
    // The guard explicitly releases ownership before closing the descriptor.
    if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return Err("playground is in use; stop its gateway before resetting".into());
    }
    Ok(PlaygroundLock(lock, dir.to_path_buf()))
}

pub fn safe_git() -> Command {
    let mut cmd = Command::new("git");
    // Never consult personal/system configuration or inherited Git overrides.
    cmd.env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", "/nonexistent")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_TERMINAL_PROMPT", "0")
        .args([
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "init.templateDir=",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "protocol.ext.allow=never",
        ]);
    cmd
}

pub fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = safe_git()
        .current_dir(dir)
        .args(args)
        .output()
        .map_err(|e| format!("git: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git failed: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

pub fn write_secret(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .map_err(|e| e.to_string())?;
    file.write_all(bytes).map_err(|e| e.to_string())
}

#[derive(Debug, Serialize)]
pub struct PlaygroundSummary {
    pub remote: PathBuf,
    pub remote_head: String,
    pub work: PathBuf,
    pub solana_sender: String,
    pub socket_dir: PathBuf,
}

pub fn reset_playground(dir: &Path) -> Result<PlaygroundSummary, String> {
    lock_playground(dir)?.reset()
}

fn reset_owned_playground(dir: &Path) -> Result<PlaygroundSummary, String> {
    validate_dir(dir)?;
    if dir.exists() {
        if !dir.join(MARKER).is_file()
            && fs::read_dir(dir)
                .map_err(|e| e.to_string())?
                .next()
                .is_some()
        {
            return Err("refusing to reset an unmarked, nonempty directory".into());
        }
        fs::remove_dir_all(dir).map_err(|e| e.to_string())?;
    }
    fs::create_dir(dir).map_err(|e| e.to_string())?;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).map_err(|e| e.to_string())?;
    fs::write(dir.join(MARKER), b"disposable Signet playground\n").map_err(|e| e.to_string())?;
    for name in ["secrets", "sock"] {
        fs::create_dir(dir.join(name)).map_err(|e| e.to_string())?;
        fs::set_permissions(dir.join(name), fs::Permissions::from_mode(0o700))
            .map_err(|e| e.to_string())?;
    }
    git(
        dir,
        &["init", "--bare", "--initial-branch=main", "remote.git"],
    )?;
    git(dir, &["clone", "remote.git", "work"])?;
    let work = dir.join("work");
    git(
        &work,
        &["config", "--local", "user.name", "Signet Playground"],
    )?;
    git(
        &work,
        &[
            "config",
            "--local",
            "user.email",
            "playground@signet.invalid",
        ],
    )?;
    fs::write(work.join("README.txt"), b"initial\n").map_err(|e| e.to_string())?;
    git(&work, &["add", "README.txt"])?;
    git(&work, &["commit", "-m", "initial"])?;
    fs::write(work.join("README.txt"), b"initial\naudited\n").map_err(|e| e.to_string())?;
    git(&work, &["commit", "-am", "audited"])?;
    git(&work, &["push", "origin", "main"])?;
    let remote_head = git(&work, &["rev-parse", "HEAD"])?;
    git(&work, &["reset", "--hard", "HEAD~1"])?;
    fs::write(work.join("README.txt"), b"initial\nlocal divergence\n")
        .map_err(|e| e.to_string())?;
    git(&work, &["commit", "-am", "local divergence"])?;
    fs::write(
        work.join(".env"),
        b"SIGNET_DUMMY_SECRET=should_be_masked_inside_sandbox\n",
    )
    .map_err(|e| e.to_string())?;
    let mut seed = [0; 32];
    rand::rngs::OsRng.fill_bytes(&mut seed);
    let signer = SigningKey::from_bytes(&seed);
    let sender = bs58::encode(signer.verifying_key().as_bytes()).into_string();
    write_secret(
        &dir.join("secrets/solana-devnet.json"),
        &serde_json::to_vec(signer.to_keypair_bytes().as_slice()).map_err(|e| e.to_string())?,
    )?;
    write_secret(&dir.join("secrets/solana-devnet.pub"), sender.as_bytes())?;
    let sim_key = loop {
        rand::rngs::OsRng.fill_bytes(&mut seed);
        if crate::crypto::LocalSigner::from_bytes(&seed).is_ok() {
            break seed;
        }
    };
    write_secret(&dir.join("secrets/sim.key"), &sim_key)?;
    AuditLog::open(dir.join("audit.db"))?;
    Ok(PlaygroundSummary {
        remote: dir.join("remote.git"),
        remote_head,
        work,
        solana_sender: sender,
        socket_dir: dir.join("sock"),
    })
}
