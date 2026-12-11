//! Host-enforced HTTPS tunnels. The sandbox never shares the host network.
use std::{
    ffi::OsString,
    fs,
    io::{Read, Write},
    net::{IpAddr, Shutdown, SocketAddr, TcpListener, TcpStream, ToSocketAddrs},
    os::unix::{
        fs::{DirBuilderExt, FileTypeExt, MetadataExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    process::{Command, ExitStatus},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

pub const MAX_HEADER_BYTES: usize = 8192;
const MAX_CONNECTIONS: usize = 16;
const IO_TIMEOUT: Duration = Duration::from_secs(2);

/// Parse an exact CONNECT authority, before doing any DNS or network I/O.
pub fn validate_connect_request(header: &str, allow_openrouter: bool) -> Result<String, String> {
    if header.len() > MAX_HEADER_BYTES || !header.ends_with("\r\n\r\n") {
        return Err("invalid CONNECT headers".into());
    }
    let first = header.split("\r\n").next().ok_or("missing request line")?;
    let parts: Vec<_> = first.split(' ').collect();
    if parts.len() != 3 || parts[0] != "CONNECT" || parts[2] != "HTTP/1.1" {
        return Err("only HTTPS CONNECT is permitted".into());
    }
    let (host, port) = parts[1].split_once(':').ok_or("missing HTTPS port")?;
    if port != "443"
        || host.is_empty()
        || host.ends_with('.')
        || host.parse::<IpAddr>().is_ok()
        || !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
    {
        return Err("invalid HTTPS authority".into());
    }
    let host = host.to_ascii_lowercase();
    if !(matches!(
        host.as_str(),
        "opencode.ai" | "api.opencode.ai" | "models.dev"
    ) || allow_openrouter && host == "openrouter.ai")
    {
        return Err("LLM host is not allowlisted".into());
    }
    for line in header.split("\r\n").skip(1).filter(|line| !line.is_empty()) {
        if line.bytes().any(|b| b.is_ascii_control()) || !line.contains(':') {
            return Err("invalid CONNECT header".into());
        }
    }
    Ok(host)
}

pub fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            let [a, b, _, _] = ip.octets();
            !ip.is_private()
                && !ip.is_loopback()
                && !ip.is_link_local()
                && !ip.is_unspecified()
                && !ip.is_multicast()
                && !ip.is_broadcast()
                && a != 0
                && a < 240
                && !(a == 100 && (64..=127).contains(&b))
                && !(a == 192 && b == 0)
                && !ip.is_documentation()
                && !(a == 198 && (b == 18 || b == 19))
        }
        IpAddr::V6(ip) => {
            if let Some(v4) = ip.to_ipv4_mapped() {
                return is_public_ip(IpAddr::V4(v4));
            }
            let bytes = ip.octets();
            // Only global unicast. Excludes ULA, link-local, multicast, compatible
            // IPv4, NAT64 and transition addresses that could hide a private IPv4.
            bytes[0] & 0xe0 == 0x20
                && !(bytes[0] == 0x20 && bytes[1] == 0x02)
                && bytes[0..4] != [0x20, 0x01, 0, 0]
                && bytes[0..4] != [0x20, 0x01, 0x0d, 0xb8]
        }
    }
}

pub fn validate_resolved_addresses(addresses: &[SocketAddr]) -> Result<(), String> {
    if addresses.is_empty()
        || addresses
            .iter()
            .any(|a| a.port() != 443 || !is_public_ip(a.ip()))
    {
        return Err("DNS returned a forbidden address".into());
    }
    Ok(())
}

/// The separate directory is never mounted at the gateway's sock/ mount.
pub fn validate_socket(socket: &Path) -> Result<(), String> {
    let parent = socket.parent().ok_or("LLM socket parent missing")?;
    let meta = fs::symlink_metadata(parent).map_err(|e| e.to_string())?;
    if !parent.is_absolute()
        || fs::canonicalize(parent).map_err(|e| e.to_string())? != parent
        || !meta.is_dir()
        || meta.uid() != unsafe { libc::geteuid() }
        || meta.permissions().mode() & 0o777 != 0o700
        || socket.file_name().is_none_or(|name| name != "egress.sock")
    {
        return Err("LLM socket requires an owned mode-0700 directory and egress.sock".into());
    }
    for entry in fs::read_dir(parent).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let meta = entry.metadata().map_err(|e| e.to_string())?;
        if entry.file_name() != "egress.sock"
            || !entry.file_type().map_err(|e| e.to_string())?.is_socket()
            || meta.uid() != unsafe { libc::geteuid() }
            || meta.permissions().mode() & 0o777 != 0o600
        {
            return Err("LLM directory may contain only a private egress.sock".into());
        }
    }
    Ok(())
}

pub struct LlmEgressProxy {
    socket: PathBuf,
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}
impl LlmEgressProxy {
    pub fn spawn(allow_openrouter: bool) -> Result<Self, String> {
        if std::env::var_os("SIGNET_SANDBOX").is_some() {
            return Err("LLM egress must run on the host".into());
        }
        let dir = PathBuf::from(format!("/tmp/signet-llm-{:032x}", rand::random::<u128>()));
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&dir)
            .map_err(|e| e.to_string())?;
        let socket = dir.join("egress.sock");
        let listener = match UnixListener::bind(&socket).and_then(|listener| {
            fs::set_permissions(&socket, fs::Permissions::from_mode(0o600))?;
            listener.set_nonblocking(true)?;
            Ok(listener)
        }) {
            Ok(listener) => listener,
            Err(error) => {
                let _ = fs::remove_dir_all(&dir);
                return Err(error.to_string());
            }
        };
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let join = thread::spawn(move || {
            let mut workers: Vec<JoinHandle<()>> = Vec::new();
            while !stopping.load(Ordering::SeqCst) {
                reap(&mut workers);
                match listener.accept() {
                    Ok((stream, _)) if workers.len() < MAX_CONNECTIONS => {
                        let stop = stopping.clone();
                        workers.push(thread::spawn(move || {
                            let _ = serve(stream, allow_openrouter, &stop);
                        }));
                    }
                    Ok(_) => {} // Closing an excess connection is the bounded overload policy.
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(10))
                    }
                    Err(_) => break,
                }
            }
            for worker in workers {
                let _ = worker.join();
            }
        });
        Ok(Self {
            socket,
            stop,
            join: Some(join),
        })
    }
    pub fn socket(&self) -> &Path {
        &self.socket
    }
}
impl Drop for LlmEgressProxy {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
        let _ = fs::remove_file(&self.socket);
        if let Some(dir) = self.socket.parent() {
            let _ = fs::remove_dir(dir);
        }
    }
}
fn reap(workers: &mut Vec<JoinHandle<()>>) {
    let mut i = 0;
    while i < workers.len() {
        if workers[i].is_finished() {
            let _ = workers.swap_remove(i).join();
        } else {
            i += 1;
        }
    }
}
fn serve(mut stream: UnixStream, allow: bool, stop: &AtomicBool) -> Result<(), String> {
    stream
        .set_read_timeout(Some(IO_TIMEOUT))
        .map_err(|e| e.to_string())?;
    stream
        .set_write_timeout(Some(IO_TIMEOUT))
        .map_err(|e| e.to_string())?;
    let result = (|| {
        let end = Instant::now() + IO_TIMEOUT;
        let mut bytes = Vec::new();
        while !bytes.ends_with(b"\r\n\r\n") {
            if bytes.len() == MAX_HEADER_BYTES
                || Instant::now() >= end
                || stop.load(Ordering::SeqCst)
            {
                return Err("CONNECT header limit".to_string());
            }
            stream
                .set_read_timeout(Some(end.saturating_duration_since(Instant::now())))
                .map_err(|e| e.to_string())?;
            let mut byte = [0];
            stream.read_exact(&mut byte).map_err(|e| e.to_string())?;
            bytes.push(byte[0]);
        }
        let host = validate_connect_request(
            std::str::from_utf8(&bytes).map_err(|e| e.to_string())?,
            allow,
        )?;
        let addresses: Vec<_> = (host.as_str(), 443)
            .to_socket_addrs()
            .map_err(|_| "LLM DNS failed")?
            .collect();
        validate_resolved_addresses(&addresses)?;
        // No second DNS lookup: connect to the exact address just validated.
        TcpStream::connect_timeout(&addresses[0], IO_TIMEOUT)
            .map_err(|_| "LLM connect failed".to_string())
    })();
    let remote = match result {
        Ok(remote) => remote,
        Err(error) => {
            let _ = stream.write_all(
                b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            );
            return Err(error);
        }
    };
    stream
        .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
        .map_err(|e| e.to_string())?;
    tunnel(stream, remote, stop).map_err(|e| e.to_string())
}

trait TunnelStream: Read + Write + Send + Sized {
    fn duplicate(&self) -> std::io::Result<Self>;
    fn deadlines(&self) -> std::io::Result<()>;
    fn close_write(&self);
}
macro_rules! tunnel_stream {
    ($kind:ty) => {
        impl TunnelStream for $kind {
            fn duplicate(&self) -> std::io::Result<Self> {
                self.try_clone()
            }
            fn deadlines(&self) -> std::io::Result<()> {
                self.set_read_timeout(Some(Duration::from_millis(200)))?;
                self.set_write_timeout(Some(IO_TIMEOUT))
            }
            fn close_write(&self) {
                let _ = self.shutdown(Shutdown::Write);
            }
        }
    };
}
tunnel_stream!(TcpStream);
tunnel_stream!(UnixStream);
fn tunnel<A: TunnelStream, B: TunnelStream>(a: A, b: B, stop: &AtomicBool) -> std::io::Result<()> {
    a.deadlines()?;
    b.deadlines()?;
    let a2 = a.duplicate()?;
    let b2 = b.duplicate()?;
    thread::scope(|scope| {
        let left = scope.spawn(|| pump(a, b, stop));
        let right = pump(b2, a2, stop);
        left.join()
            .map_err(|_| std::io::Error::other("tunnel panicked"))?
            .and(right)
    })
}
fn pump(
    mut from: impl TunnelStream,
    mut to: impl TunnelStream,
    stop: &AtomicBool,
) -> std::io::Result<()> {
    let mut buffer = [0; 16384];
    let mut last = Instant::now();
    let result = loop {
        if stop.load(Ordering::SeqCst) || last.elapsed() > Duration::from_secs(60) {
            break Ok(());
        }
        match from.read(&mut buffer) {
            Ok(0) => break Ok(()),
            Ok(n) => {
                if let Err(e) = to.write_all(&buffer[..n]) {
                    break Err(e);
                }
                last = Instant::now();
            }
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::TimedOut
                        | std::io::ErrorKind::WouldBlock
                        | std::io::ErrorKind::Interrupted
                ) => {}
            Err(e) => break Err(e),
        }
    };
    to.close_write();
    result
}

/// Runs inside the private network namespace, so this loopback port cannot be
/// reached by other host processes. Only this helper receives a Unix mount.
pub fn llm_bridge(socket: &Path, command: &[OsString]) -> Result<ExitStatus, String> {
    if std::env::var_os("SIGNET_SANDBOX").as_deref() != Some(std::ffi::OsStr::new("1")) {
        return Err("llm-bridge is an internal sandbox command".into());
    }
    let (program, args) = command
        .split_first()
        .ok_or("llm-bridge requires a command")?;
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let url = format!(
        "http://{}",
        listener.local_addr().map_err(|e| e.to_string())?
    );
    let stop = Arc::new(AtomicBool::new(false));
    let stopping = stop.clone();
    let socket = socket.to_path_buf();
    let join = thread::spawn(move || {
        let mut workers = Vec::new();
        while !stopping.load(Ordering::SeqCst) {
            reap(&mut workers);
            match listener.accept() {
                Ok((tcp, _)) if workers.len() < MAX_CONNECTIONS => {
                    let socket = socket.clone();
                    let stop = stopping.clone();
                    workers.push(thread::spawn(move || {
                        if let Ok(unix) = UnixStream::connect(socket) {
                            let _ = tunnel(tcp, unix, &stop);
                        }
                    }));
                }
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(10))
                }
                Err(_) => break,
            }
        }
        for worker in workers {
            let _ = worker.join();
        }
    });
    let mut child = Command::new(program);
    child.args(args).env_remove("OPENROUTER_API_KEY");
    for key in [
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "ALL_PROXY",
        "http_proxy",
        "https_proxy",
        "all_proxy",
    ] {
        child.env(key, &url);
    }
    for key in ["NO_PROXY", "no_proxy"] {
        child.env(key, "localhost,127.0.0.1,::1");
    }
    let result = child.status().map_err(|e| format!("llm-bridge child: {e}"));
    stop.store(true, Ordering::SeqCst);
    join.join().map_err(|_| "llm-bridge listener panicked")?;
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tunnel_preserves_bytes_and_half_close_without_host_network_egress() {
        // Loopback is used only by this byte-forwarding unit test, never by
        // the production CONNECT resolver/validator.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let tcp = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (mut peer, _) = listener.accept().unwrap();
        let (unix, mut client) = UnixStream::pair().unwrap();
        let stop = AtomicBool::new(false);
        let payload = vec![0x5a; 128 * 1024];
        thread::scope(|scope| {
            let relay = scope.spawn(|| tunnel(unix, tcp, &stop).unwrap());
            let server = scope.spawn(|| {
                let mut received = Vec::new();
                peer.read_to_end(&mut received).unwrap();
                assert_eq!(received, payload);
                peer.write_all(&received).unwrap();
                peer.shutdown(Shutdown::Write).unwrap();
            });
            client.write_all(&payload).unwrap();
            client.shutdown(Shutdown::Write).unwrap();
            let mut received = Vec::new();
            client.read_to_end(&mut received).unwrap();
            assert_eq!(received, payload);
            server.join().unwrap();
            relay.join().unwrap();
        });
    }

    #[test]
    fn idle_tunnel_stops_on_owner_shutdown() {
        let (left, _left_peer) = UnixStream::pair().unwrap();
        let (right, _right_peer) = UnixStream::pair().unwrap();
        let start = Instant::now();
        tunnel(left, right, &AtomicBool::new(true)).unwrap();
        assert!(start.elapsed() < Duration::from_secs(1));
    }
}
