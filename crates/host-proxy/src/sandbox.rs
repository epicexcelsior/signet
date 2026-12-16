//! Linux namespace boundary. Only work and the socket directory cross writable.
use std::{
    ffi::{OsStr, OsString},
    fs,
    path::{Path, PathBuf},
    process::{Command, ExitStatus},
};

pub const INSTALL_BWRAP: &str = "bubblewrap (bwrap) is required. Install with: sudo apt install bubblewrap / sudo dnf install bubblewrap / sudo pacman -S bubblewrap";
pub fn find_bwrap(path: Option<&OsStr>) -> Result<PathBuf, String> {
    use std::os::unix::fs::PermissionsExt;
    path.into_iter()
        .flat_map(std::env::split_paths)
        .map(|p| p.join("bwrap"))
        .find(|p| {
            p.metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
        .ok_or_else(|| INSTALL_BWRAP.into())
}

pub fn sandbox_command(
    playground: &Path,
    socket: &Path,
    exe: &Path,
    home: &Path,
    command: &[OsString],
) -> Result<Command, String> {
    sandbox_command_with_secrets(playground, socket, exe, home, command, &[])
}

fn sandbox_command_with_secrets(
    playground: &Path,
    socket: &Path,
    exe: &Path,
    home: &Path,
    command: &[OsString],
    secrets: &[&Path],
) -> Result<Command, String> {
    sandbox_command_options(
        playground,
        socket,
        exe,
        home,
        command,
        SandboxOptions {
            secrets,
            llm_sock: None,
            opencode_bin: None,
        },
    )
}

#[derive(Default)]
pub(crate) struct SandboxOptions<'a> {
    pub(crate) secrets: &'a [&'a Path],
    pub(crate) llm_sock: Option<&'a Path>,
    pub(crate) opencode_bin: Option<&'a Path>,
}

pub fn sandbox_command_with_egress(
    playground: &Path,
    socket: &Path,
    exe: &Path,
    home: &Path,
    command: &[OsString],
    llm_sock: Option<&Path>,
    opencode_bin: Option<&Path>,
) -> Result<Command, String> {
    sandbox_command_options(
        playground,
        socket,
        exe,
        home,
        command,
        SandboxOptions {
            secrets: &[],
            llm_sock,
            opencode_bin,
        },
    )
}

pub(crate) fn sandbox_command_options(
    playground: &Path,
    socket: &Path,
    exe: &Path,
    home: &Path,
    command: &[OsString],
    options: SandboxOptions<'_>,
) -> Result<Command, String> {
    let secrets = options.secrets;
    if command.is_empty() {
        return Err("sandbox requires a command after --".into());
    }
    crate::playground::validate_dir(playground)?;
    if !home.is_absolute() || !home.starts_with("/home") || home.components().count() < 3 {
        return Err("sandbox HOME must be an absolute user directory below /home".into());
    }
    let work = fs::canonicalize(playground.join("work")).map_err(|e| e.to_string())?;
    if work != playground.join("work") {
        return Err("symlink workspace forbidden".into());
    }
    let sock_dir = socket.parent().ok_or("socket parent missing")?;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let socket_meta = fs::metadata(sock_dir).map_err(|e| e.to_string())?;
    // geteuid has no arguments and returns this process's effective user ID.
    if socket_meta.uid() != unsafe { libc::geteuid() }
        || socket_meta.permissions().mode() & 0o077 != 0
    {
        return Err("socket directory must be private to this user (mode 0700)".into());
    }
    if socket.file_name() != Some(OsStr::new("gateway.sock")) {
        return Err("socket must be named gateway.sock".into());
    }
    if fs::canonicalize(sock_dir).map_err(|e| e.to_string())? != sock_dir {
        return Err("symlink socket directory forbidden".into());
    }
    for entry in fs::read_dir(sock_dir).map_err(|e| e.to_string())? {
        use std::os::unix::fs::FileTypeExt;
        let entry = entry.map_err(|e| e.to_string())?;
        if entry.file_name() != "gateway.sock"
            || !entry.file_type().map_err(|e| e.to_string())?.is_socket()
        {
            return Err("socket directory may contain ONLY gateway.sock".into());
        }
    }
    // A new root skeleton supplies /workspace without creating a host mountpoint.
    // Rebind each OS root entry read-only; remount the skeleton read-only last.
    // This works without overlayfs (some host filesystems reject overlay lowerdir=/).
    let mut cmd = Command::new(find_bwrap(std::env::var_os("PATH").as_deref())?);
    cmd.env_clear().args([
        "--unshare-net",
        "--unshare-pid",
        "--unshare-ipc",
        "--unshare-uts",
        "--die-with-parent",
        "--new-session",
        "--cap-drop",
        "ALL",
        "--ro-bind",
        "/",
        "/",
        "--tmpfs",
        "/",
        "--dir",
        "/workspace",
    ]);
    for entry in fs::read_dir("/").map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        if ["dev", "proc", "tmp", "run", "workspace"]
            .iter()
            .any(|name| entry.file_name() == *name)
        {
            continue;
        }
        if entry.file_type().map_err(|e| e.to_string())?.is_symlink() {
            cmd.arg("--symlink")
                .arg(fs::read_link(entry.path()).map_err(|e| e.to_string())?)
                .arg(entry.path());
        } else {
            cmd.arg("--ro-bind").arg(entry.path()).arg(entry.path());
        }
    }
    cmd.args([
        "--dev", "/dev", "--proc", "/proc", "--tmpfs", "/tmp", "--tmpfs", "/run", "--tmpfs",
    ])
    .arg(home);
    for suffix in [".ssh", ".aws", ".config/solana"] {
        cmd.arg("--tmpfs").arg(home.join(suffix));
    }
    validate_live_secret_locations(playground, socket, secrets, false)?;
    for path in secrets {
        let hidden = path.starts_with(home)
            || ["/dev", "/proc", "/tmp", "/run", "/workspace"]
                .iter()
                .any(|root| path.starts_with(root));
        if !hidden {
            cmd.args(["--ro-bind", "/dev/null"]).arg(path);
        }
    }
    cmd.arg("--bind")
        .arg(&work)
        .arg("/workspace")
        .args(["--chdir", "/workspace"]);
    for entry in fs::read_dir(playground.join("work")).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name();
        let text = name.to_string_lossy();
        if text == ".env" || text.starts_with(".env.") {
            if !entry.file_type().map_err(|e| e.to_string())?.is_file() {
                return Err("dotenv mask target must be a regular file".into());
            }
            cmd.args(["--ro-bind", "/dev/null"])
                .arg(Path::new("/workspace").join(name));
        }
    }
    if let Some(llm_sock) = options.llm_sock {
        crate::llm_egress::validate_socket(llm_sock)?;
        let parent = llm_sock.parent().ok_or("missing LLM socket parent")?;
        if parent == sock_dir || parent.starts_with(&work) {
            return Err(
                "LLM mount must be separate from workspace and gateway socket directory".into(),
            );
        }
        if secrets.iter().any(|secret| secret.starts_with(parent)) {
            return Err("LLM mount must not contain credentials".into());
        }
        cmd.arg("--ro-bind").arg(parent).arg("/run/signet/llm");
    }
    if let Some(bin) = options.opencode_bin {
        let bin = fs::canonicalize(bin).map_err(|e| e.to_string())?;
        let meta = fs::metadata(&bin).map_err(|e| e.to_string())?;
        if !meta.is_file() || meta.permissions().mode() & 0o111 == 0 {
            return Err("OpenCode must be an executable regular file".into());
        }
        cmd.arg("--ro-bind")
            .arg(bin)
            .arg("/run/signet/bin/opencode");
    }
    cmd.arg("--bind")
        .arg(sock_dir)
        .arg("/run/signet/sock")
        .arg("--ro-bind")
        .arg(exe)
        .arg("/run/signet/bin/signet-proxy")
        .args([
            "--remount-ro",
            "/",
            "--clearenv",
            "--setenv",
            "PATH",
            "/run/signet/bin:/usr/local/bin:/usr/bin:/bin",
            "--setenv",
            "HOME",
        ])
        .arg(home)
        .args([
            "--setenv",
            "TERM",
            "xterm",
            "--setenv",
            "SIGNET_GATEWAY_SOCK",
            "/run/signet/sock/gateway.sock",
            "--setenv",
            "SIGNET_SANDBOX",
            "1",
            "--setenv",
            "GIT_CONFIG_NOSYSTEM",
            "1",
            "--setenv",
            "GIT_CONFIG_GLOBAL",
            "/dev/null",
        ]);
    if options.opencode_bin.is_some() {
        // One-shot runs need no watcher. OpenCode can stall before creating
        // a session when the host user's inotify quota is exhausted.
        cmd.args(["--setenv", "OPENCODE_DISABLE_FILEWATCHER", "1"]);
    }
    cmd.arg("--");
    if options.llm_sock.is_some() {
        cmd.args([
            "/run/signet/bin/signet-proxy",
            "llm-bridge",
            "--sock",
            "/run/signet/llm/egress.sock",
            "--",
        ]);
    }
    cmd.args(command);
    Ok(cmd)
}

pub fn run_sandbox(
    playground: &Path,
    socket: &Path,
    command: &[OsString],
) -> Result<ExitStatus, String> {
    run_sandbox_with_secrets(playground, socket, command, &[])
}

pub(crate) fn validate_live_secret_locations(
    playground: &Path,
    socket: &Path,
    secrets: &[&Path],
    reset: bool,
) -> Result<(), String> {
    use std::os::unix::fs::MetadataExt;
    for path in secrets {
        if path.starts_with(playground.join("work"))
            || socket
                .parent()
                .is_some_and(|parent| path.starts_with(parent))
            || (reset && path.starts_with(playground))
        {
            return Err(
                "keep live credential files outside the mounted workspace and any reset directory"
                    .into(),
            );
        }
        if crate::live_env::host_file_metadata(path)?.nlink() != 1 {
            return Err(
                "live credential files must have no hard links before starting the sandbox".into(),
            );
        }
    }
    Ok(())
}

pub(crate) fn run_sandbox_with_secrets(
    playground: &Path,
    socket: &Path,
    command: &[OsString],
    secrets: &[&Path],
) -> Result<ExitStatus, String> {
    let home = std::env::var_os("HOME").ok_or("HOME is missing")?;
    sandbox_command_with_secrets(
        playground,
        socket,
        &std::env::current_exe().map_err(|e| e.to_string())?,
        Path::new(&home),
        command,
        secrets,
    )?
    .status()
    .map_err(|e| format!("sandbox launch failed: {e}"))
}

/// Opt-in egress path; the existing sandbox API retains its original behavior.
pub fn run_sandbox_with_egress(
    playground: &Path,
    socket: &Path,
    command: &[OsString],
    llm_sock: Option<&Path>,
    opencode_bin: Option<&Path>,
    secrets: &[&Path],
) -> Result<ExitStatus, String> {
    let home = std::env::var_os("HOME").ok_or("HOME is missing")?;
    sandbox_command_options(
        playground,
        socket,
        &std::env::current_exe().map_err(|e| e.to_string())?,
        Path::new(&home),
        command,
        SandboxOptions {
            secrets,
            llm_sock,
            opencode_bin,
        },
    )?
    .status()
    .map_err(|e| format!("sandbox launch failed: {e}"))
}
