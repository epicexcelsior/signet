//! Bounded newline-delimited JSON-RPC firewall for stdio MCP servers.
use crate::{
    audit::AuditLog,
    claude_hook::classify_bash_command,
    gateway::{authorize_receipt, challenge, read_line, request_receipt},
    transport::SignetTransport,
};
use serde_json::{json, Value};
use signet_proto::{ChallengeRequest, RiskTier};
use std::io::{BufRead, Write};
use std::os::fd::AsRawFd;
use std::process::{Command, Stdio};
use std::sync::Mutex;

pub const MAX_MCP_LINE_BYTES: usize = 64 * 1024;

pub fn classify_tool(params: &Value) -> Result<Option<RiskTier>, String> {
    let obj = params
        .as_object()
        .ok_or("tools/call params must be an object")?;
    let name = obj
        .get("name")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or("missing tool name")?
        .to_ascii_lowercase();
    let empty = json!({});
    let arguments = obj.get("arguments").unwrap_or(&empty);
    if !arguments.is_object() {
        return Err("tool arguments must be an object".into());
    }
    if name.starts_with("delete_")
        || name.starts_with("rm_")
        || matches!(
            name.as_str(),
            "send_payment" | "solana_transfer" | "rm" | "delete"
        )
    {
        return Ok(Some(RiskTier::T3));
    }
    if matches!(name.as_str(), "git_push" | "git-push") {
        let force = arguments
            .get("force")
            .map(|v| v.as_bool().ok_or("git force must be boolean"))
            .transpose()?
            .unwrap_or(false);
        // Flags/refspec aliases cannot downgrade a force push. Reject unexpected types.
        for key in ["args", "refspec", "branch", "command"] {
            if arguments
                .get(key)
                .is_some_and(|v| !v.is_string() && !v.is_array())
            {
                return Err("malformed git push arguments".into());
            }
            if arguments
                .get(key)
                .and_then(Value::as_array)
                .is_some_and(|items| items.iter().any(|v| !v.is_string()))
            {
                return Err("git push argument arrays must contain only strings".into());
            }
        }
        let text = arguments.to_string();
        let combined_force = text
            .split(|ch: char| ch.is_whitespace() || "\"[],".contains(ch))
            .any(|word| word.starts_with('-') && !word.starts_with("--") && word.contains('f'));
        return Ok(Some(
            if force
                || combined_force
                || text.contains("--force")
                || text.contains("-f")
                || text.contains('+')
            {
                RiskTier::T3
            } else {
                RiskTier::T2
            },
        ));
    }
    if matches!(
        name.as_str(),
        "run_shell" | "bash" | "exec" | "shell" | "execute" | "execute_command" | "run_command"
    ) {
        let command = arguments
            .get("command")
            .or_else(|| arguments.get("cmd"))
            .and_then(Value::as_str)
            .filter(|v| !v.trim().is_empty())
            .ok_or("missing shell command")?;
        let destructive = command
            .split(|c: char| c.is_whitespace() || ";|&".contains(c))
            .any(|word| {
                matches!(
                    word.trim_matches(['\'', '"'])
                        .rsplit('/')
                        .next()
                        .unwrap_or(word),
                    "rm" | "unlink" | "rmdir" | "truncate" | "shred" | "mkfs"
                )
            });
        return Ok(Some(if destructive {
            RiskTier::T3
        } else {
            classify_bash_command(command).max(RiskTier::T2)
        }));
    }
    // Only an explicit read-only allowlist bypasses review. Unknown tools need T2.
    Ok(
        if matches!(
            name.as_str(),
            "read_file" | "list_files" | "search" | "grep" | "get_file" | "stat"
        ) {
            None
        } else {
            Some(RiskTier::T2)
        },
    )
}

fn rpc_error(
    writer: &mut impl Write,
    id: Option<Value>,
    code: i32,
    reason: &str,
) -> Result<(), String> {
    let Some(id) = id else {
        return Ok(());
    }; // Notifications never receive a response.
    let id = if valid_id(&id) { id } else { Value::Null };
    let message = match code {
        -32700 => "Parse error".to_string(),
        -32600 => "Invalid Request".to_string(),
        -32602 => "Invalid params".to_string(),
        _ => format!("SIGNET BLOCKED: {reason}"),
    };
    let line = format!(
        "{}\n",
        json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message,"data":{"forwarded":false,"reason":reason}}})
    );
    writer
        .write_all(line.as_bytes())
        .map_err(|e| e.to_string())?;
    writer.flush().map_err(|e| e.to_string())
}

fn valid_id(id: &Value) -> bool {
    id.is_string() || id.is_number() || id.is_null()
}

// Bound display text independently of the exact canonical action digest. Even
// control-character escaping and multi-byte UTF-8 fit the 4096-byte USB frame.
const MAX_MCP_SUMMARY_BYTES: usize = 384;
fn tool_challenge(value: &Value, tier: RiskTier) -> ChallengeRequest {
    let text = format!(
        "MCP {} {}",
        value["params"]["name"].as_str().unwrap_or("?"),
        value["params"]["arguments"]
    );
    let marker = "... (truncated)";
    let summary = if text.len() > MAX_MCP_SUMMARY_BYTES {
        let mut end = MAX_MCP_SUMMARY_BYTES - marker.len();
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        format!("{}{marker}", &text[..end])
    } else {
        text
    };
    challenge(
        "mcp",
        json!(["SIGNET_MCP_CALL_V1", value]).to_string().as_bytes(),
        tier,
        vec![summary],
    )
}

fn handle_agent_line(
    line: &str,
    agent_out: &mut impl Write,
    upstream_out: &mut impl Write,
    transport: &mut dyn SignetTransport,
    audit: &AuditLog,
    kev: Option<&crate::kev_triage::KevClient>,
) -> Result<(), String> {
    let value: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(e) => {
            return rpc_error(
                agent_out,
                Some(Value::Null),
                -32700,
                &format!("invalid JSON: {e}"),
            )
        }
    };
    let id = value.get("id").cloned();
    let method = value.get("method");
    // Responses to server-initiated requests travel agent -> upstream too.
    let valid = value.is_object()
        && value["jsonrpc"] == "2.0"
        && (method.is_some_and(Value::is_string)
            || (method.is_none()
                && id.is_some()
                && (value.get("result").is_some() ^ value.get("error").is_some())))
        && id.as_ref().is_none_or(valid_id);
    if !valid {
        return rpc_error(
            agent_out,
            Some(id.unwrap_or(Value::Null)),
            -32600,
            "malformed JSON-RPC request",
        );
    }
    if value
        .get("params")
        .is_some_and(|v| !v.is_object() && !v.is_array())
    {
        return rpc_error(agent_out, id, -32602, "params must be an object or array");
    }
    if value["method"] == "tools/call" {
        let tier = match classify_tool(&value["params"]) {
            Ok(tier) => tier,
            Err(e) => {
                let req = challenge(
                    "mcp-malformed",
                    line.as_bytes(),
                    RiskTier::T3,
                    vec!["Malformed MCP tools/call".into()],
                );
                audit.append_gateway_event(&req, "MALFORMED", false, &e)?;
                return rpc_error(agent_out, id, -32602, &e);
            }
        };
        let decision = kev.map(|client| {
            let tool_name = value["params"]["name"].as_str().unwrap_or("?");
            let base_floor = tier.unwrap_or(RiskTier::T0);
            if client.is_live() {
                // Never exfiltrate raw MCP argument values to an external Kev
                // server before physical approval. Run local deterministic
                // checks on the host and send only bounded metadata + digest.
                let offline = crate::kev_triage::evaluate_offline(
                    tool_name,
                    &value["params"]["arguments"].to_string(),
                    "MCP tool request",
                );
                let mut arg_keys: Vec<&str> = value["params"]["arguments"]
                    .as_object()
                    .map(|m| m.keys().take(16).map(String::as_str).collect())
                    .unwrap_or_default();
                arg_keys.sort_unstable();
                let digest = hex::encode(signet_proto::keccak256(
                    json!(["SIGNET_MCP_CALL_V1", &value]).to_string().as_bytes(),
                ));
                let meta = json!({
                    "deterministic_tier": base_floor.as_str(),
                    "arg_keys": arg_keys,
                    "action_hash": digest,
                });
                let floor = base_floor.max(offline.suggested_tier);
                crate::kev_triage::escalate_tier(
                    floor,
                    client.assess("tools/call", tool_name, "MCP tool metadata", &meta),
                )
            } else {
                crate::kev_triage::escalate_tier(
                    base_floor,
                    client.assess(
                        "tools/call",
                        tool_name,
                        "MCP tool request",
                        &value["params"]["arguments"],
                    ),
                )
            }
        });
        if let Some(decision) = &decision {
            let mut observation = tool_challenge(&value, decision.effective_tier);
            observation.challenge_id.push_str("-kev");
            audit.append_gateway_event(
                &observation,
                "KEV_ASSESSMENT",
                false,
                &serde_json::to_string(decision).map_err(|e| e.to_string())?,
            )?;
        }
        let tier = decision
            .as_ref()
            .map(|d| d.effective_tier)
            .filter(|t| *t > RiskTier::T0)
            .or(tier);
        let result = if let Some(tier) = tier {
            let mut req = tool_challenge(&value, tier);
            if let Some(d) = &decision {
                let mut reason: String = d.reason.chars().take(128).collect();
                reason.retain(|c| !c.is_control());
                req.summary_lines
                    .extend(crate::gateway::wrap_review_line(&format!(
                        "Kev {:?}: {}% {reason}",
                        d.source, d.risk_percent
                    )));
            }
            request_receipt(&req, transport, audit).and_then(|receipt| {
                authorize_receipt(&req, &receipt, transport.expected_pubkey(), audit)
            })
        } else {
            let req = challenge(
                "mcp-read",
                line.as_bytes(),
                RiskTier::T0,
                vec!["Read-only MCP tool".into()],
            );
            audit.append_gateway_event(&req, "PASS_THROUGH", false, "read-only tool allowlist")
        };
        if let Err(e) = result {
            return rpc_error(agent_out, id, -32001, &e);
        }
    }
    upstream_out
        .write_all(line.as_bytes())
        .map_err(|e| e.to_string())?;
    upstream_out.flush().map_err(|e| e.to_string())
}

fn filter_agent(
    agent_in: &mut impl BufRead,
    agent_out: &Mutex<&mut (impl Write + Send)>,
    upstream_out: &mut impl Write,
    transport: &mut dyn SignetTransport,
    audit: &AuditLog,
    kev: Option<&crate::kev_triage::KevClient>,
) -> Result<(), String> {
    loop {
        let line = match read_line(agent_in, MAX_MCP_LINE_BYTES) {
            Ok(Some(line)) => line,
            Ok(None) => return Ok(()),
            Err(e) => {
                rpc_error(
                    &mut **agent_out.lock().map_err(|_| "agent output lock poisoned")?,
                    Some(Value::Null),
                    -32600,
                    &e,
                )?;
                return Err(e);
            }
        };
        // Do not hold the output lock while waiting for an approval; the
        // upstream direction must remain able to relay notifications.
        let mut writer = LockedOutput(agent_out);
        handle_agent_line(&line, &mut writer, upstream_out, transport, audit, kev)?;
    }
}

struct LockedOutput<'a, 'b, W: Write + Send>(&'a Mutex<&'b mut W>);
impl<W: Write + Send> Write for LockedOutput<'_, '_, W> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0
            .lock()
            .map_err(|_| std::io::Error::other("agent output lock poisoned"))?
            .write(bytes)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.0
            .lock()
            .map_err(|_| std::io::Error::other("agent output lock poisoned"))?
            .flush()
    }
    fn write_all(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        self.0
            .lock()
            .map_err(|_| std::io::Error::other("agent output lock poisoned"))?
            .write_all(bytes)
    }
}

fn relay_upstream(
    input: &mut impl BufRead,
    output: &Mutex<&mut (impl Write + Send)>,
) -> Result<(), String> {
    while let Some(line) = read_line(input, MAX_MCP_LINE_BYTES)? {
        let mut writer = output.lock().map_err(|_| "agent output lock poisoned")?;
        relay_line(&line, &mut **writer)?;
    }
    Ok(())
}

fn relay_line(line: &str, output: &mut impl Write) -> Result<(), String> {
    let value: Value = serde_json::from_str(line).map_err(|e| format!("upstream JSON: {e}"))?;
    if !value.is_object() || value["jsonrpc"] != "2.0" {
        return Err("malformed upstream JSON-RPC".into());
    }
    output
        .write_all(line.as_bytes())
        .map_err(|e| e.to_string())?;
    output.flush().map_err(|e| e.to_string())
}

/// Full-duplex stream API. Both inputs must eventually reach EOF; socket callers
/// should shut down their upstream input when the agent disconnects. No per-call
/// response assumptions: notifications, pipelining and server requests pass through.
pub fn proxy_streams(
    agent_in: &mut impl BufRead,
    agent_out: &mut (impl Write + Send),
    upstream_in: &mut (impl BufRead + Send),
    upstream_out: &mut impl Write,
    transport: &mut dyn SignetTransport,
    audit: &AuditLog,
) -> Result<(), String> {
    proxy_streams_with_kev(
        agent_in,
        agent_out,
        upstream_in,
        upstream_out,
        transport,
        audit,
        None,
    )
}

pub fn proxy_streams_with_kev(
    agent_in: &mut impl BufRead,
    agent_out: &mut (impl Write + Send),
    upstream_in: &mut (impl BufRead + Send),
    upstream_out: &mut impl Write,
    transport: &mut dyn SignetTransport,
    audit: &AuditLog,
    kev: Option<&crate::kev_triage::KevClient>,
) -> Result<(), String> {
    let output = Mutex::new(agent_out);
    std::thread::scope(|scope| {
        let relay = scope.spawn(|| relay_upstream(upstream_in, &output));
        let filtered = filter_agent(agent_in, &output, upstream_out, transport, audit, kev);
        let relayed = relay.join().map_err(|_| "upstream relay panicked")?;
        filtered.and(relayed)
    })
}

pub fn run_subprocess(
    command: &[String],
    transport: &mut dyn SignetTransport,
    audit: &AuditLog,
) -> Result<(), String> {
    run_subprocess_with_kev(command, transport, audit, None)
}

pub fn run_subprocess_with_kev(
    command: &[String],
    transport: &mut dyn SignetTransport,
    audit: &AuditLog,
    kev: Option<&crate::kev_triage::KevClient>,
) -> Result<(), String> {
    let (program, args) = command
        .split_first()
        .ok_or("MCP upstream command missing")?;
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|e| e.to_string())?;
    let upstream_in = child.stdout.take().ok_or("missing upstream stdout")?;
    let mut upstream_out = child.stdin.take();
    let write_fd = upstream_out
        .as_ref()
        .ok_or("missing upstream stdin")?
        .as_raw_fd();
    // A stalled server must not block a write and hide a failure on stdout.
    let flags = unsafe { libc::fcntl(write_fd, libc::F_GETFL) };
    if flags < 0 || unsafe { libc::fcntl(write_fd, libc::F_SETFL, flags | libc::O_NONBLOCK) } < 0 {
        let error = format!("configure MCP pipe: {}", std::io::Error::last_os_error());
        return match finish_child(&mut child, true) {
            Ok(()) => Err(error),
            Err(exit) => Err(format!("{error}; {exit}")),
        };
    }
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    let mut agent_buffer = Vec::new();
    let mut server_buffer = Vec::new();
    let mut pending_output = Vec::new();
    let mut agent_closed = None;
    // Poll both directions in one thread. No blocking stdin reader survives an
    // upstream EOF, malformed frame, or process exit, even if stdin stays open.
    let result = (|| {
        loop {
            let exited = child.try_wait().map_err(|e| e.to_string())?.is_some();
            if agent_closed.is_some_and(|deadline| std::time::Instant::now() >= deadline) {
                return Err("MCP upstream did not exit within two seconds of agent EOF".into());
            }
            let mut descriptors = [
                libc::pollfd {
                    fd: if agent_closed.is_none()
                        && !exited
                        && pending_output.len() < MAX_MCP_LINE_BYTES
                    {
                        stdin.as_raw_fd()
                    } else {
                        -1
                    },
                    events: libc::POLLIN,
                    revents: 0,
                },
                libc::pollfd {
                    fd: upstream_in.as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                },
                libc::pollfd {
                    fd: if pending_output.is_empty() {
                        -1
                    } else {
                        write_fd
                    },
                    events: libc::POLLOUT,
                    revents: 0,
                },
            ];
            // All descriptors are live for the duration of poll/read_ready.
            let ready = unsafe {
                libc::poll(
                    descriptors.as_mut_ptr(),
                    descriptors.len() as libc::nfds_t,
                    if exited { 0 } else { 50 },
                )
            };
            if ready < 0 {
                let error = std::io::Error::last_os_error();
                if error.kind() == std::io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(format!("MCP poll: {error}"));
            }
            if ready == 0 {
                if exited {
                    return Ok(());
                } else {
                    continue;
                }
            }
            // Observe server failure before forwarding any concurrently ready request.
            if descriptors[1].revents != 0 {
                let (lines, eof) = read_ready(upstream_in.as_raw_fd(), &mut server_buffer)
                    .map_err(|e| format!("upstream {e}"))?;
                for line in lines {
                    relay_line(&line, &mut stdout)?;
                }
                if eof {
                    return if pending_output.is_empty() {
                        Ok(())
                    } else {
                        Err("MCP upstream closed before approved requests were forwarded".into())
                    };
                }
            }
            if exited {
                continue;
            }
            if descriptors[2].revents != 0 {
                match upstream_out
                    .as_mut()
                    .ok_or("upstream stdin closed")?
                    .write(&pending_output)
                {
                    Ok(0) => return Err("MCP upstream write returned zero".into()),
                    Ok(count) => {
                        pending_output.drain(..count);
                    }
                    Err(error)
                        if matches!(
                            error.kind(),
                            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted
                        ) => {}
                    Err(error) => return Err(format!("MCP upstream write: {error}")),
                }
            }
            if descriptors[0].revents != 0 {
                let (lines, eof) = match read_ready(stdin.as_raw_fd(), &mut agent_buffer) {
                    Ok(input) => input,
                    Err(error) => {
                        rpc_error(&mut stdout, Some(Value::Null), -32600, &error)?;
                        return Err(error);
                    }
                };
                for line in lines {
                    handle_agent_line(
                        &line,
                        &mut stdout,
                        &mut pending_output,
                        transport,
                        audit,
                        kev,
                    )?;
                }
                if eof {
                    agent_closed =
                        Some(std::time::Instant::now() + std::time::Duration::from_secs(2));
                }
            }
            if agent_closed.is_some() && pending_output.is_empty() {
                drop(upstream_out.take());
            }
        }
    })();
    drop(upstream_out);
    let finish = finish_child(&mut child, result.is_err());
    match (result, finish) {
        (Err(error), Err(exit)) => Err(format!("{error}; {exit}")),
        (Err(error), Ok(())) => Err(error),
        (Ok(()), finish) => finish,
    }
}

fn read_ready(fd: i32, pending: &mut Vec<u8>) -> Result<(Vec<String>, bool), String> {
    let mut buffer = [0u8; 4096];
    // fd was polled readable and its owner remains live in run_subprocess.
    let count = unsafe { libc::read(fd, buffer.as_mut_ptr().cast(), buffer.len()) };
    if count < 0 {
        return Err(format!("read: {}", std::io::Error::last_os_error()));
    }
    if count == 0 {
        return if pending.is_empty() {
            Ok((vec![], true))
        } else {
            Err("unterminated JSON line".into())
        };
    }
    let mut lines = Vec::new();
    for byte in &buffer[..count as usize] {
        pending.push(*byte);
        if pending.len() > MAX_MCP_LINE_BYTES {
            return Err("JSON line exceeds size limit".into());
        }
        if *byte == b'\n' {
            lines.push(String::from_utf8(std::mem::take(pending)).map_err(|e| e.to_string())?);
        }
    }
    Ok((lines, false))
}

fn finish_child(child: &mut std::process::Child, force: bool) -> Result<(), String> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while !force
        && child.try_wait().map_err(|e| e.to_string())?.is_none()
        && std::time::Instant::now() < deadline
    {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    if child.try_wait().map_err(|e| e.to_string())?.is_none() {
        if let Err(error) = child.kill() {
            if child.try_wait().map_err(|e| e.to_string())?.is_none() {
                return Err(format!("cannot terminate MCP upstream: {error}"));
            }
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!("MCP upstream exited with {status}"));
    }
    Ok(())
}
