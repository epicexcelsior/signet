use std::process::Command;

use rand::RngCore;
use serde::{Deserialize, Serialize};
use signet_proto::{
    keccak256, ActionKind, ChallengeRequest, Decision, RiskTier, SignedReceipt, HEX_ALPHABET,
    PROTOCOL_VERSION,
};

use crate::audit::AuditLog;
use crate::crypto::verify_receipt;
use crate::transport::{now_ms, SignetTransport};

#[derive(Debug, Clone, Deserialize)]
pub struct ClaudeHookInput {
    pub tool_name: String,
    #[serde(default)]
    pub tool_input: serde_json::Value,
    #[serde(default)]
    pub cwd: Option<String>,
    #[serde(default)]
    pub session_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClaudeHookOutput {
    #[serde(rename = "hookSpecificOutput")]
    pub hook_specific_output: ClaudeHookSpecificOutput,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClaudeHookSpecificOutput {
    #[serde(rename = "hookEventName")]
    pub hook_event_name: String,
    #[serde(rename = "permissionDecision")]
    pub permission_decision: String,
    #[serde(rename = "permissionDecisionReason")]
    pub permission_decision_reason: String,
}

impl ClaudeHookOutput {
    pub fn fail_closed(reason: &str) -> Self {
        Self {
            hook_specific_output: ClaudeHookSpecificOutput {
                hook_event_name: "PreToolUse".into(),
                permission_decision: "deny".into(),
                permission_decision_reason: format!("SIGNET FAIL-CLOSED: {reason}"),
            },
        }
    }
}

/// Classifies a Claude Code `PreToolUse` payload into Signet's T0–T3 risk tiers.
pub fn classify_claude_tool(
    input: &ClaudeHookInput,
) -> Result<(RiskTier, Vec<String>, String), String> {
    let cwd = std::fs::canonicalize(input.cwd.as_deref().unwrap_or("."))
        .map_err(|e| format!("cannot resolve tool working directory: {e}"))?;
    let cwd = cwd.to_str().ok_or("tool working directory is not UTF-8")?;
    let (repo_name, branch) = detect_git_context(cwd);
    let context = format!("repo: {repo_name} ({branch})");
    let canonical = serde_json::json!([input.tool_name, cwd, input.tool_input]).to_string();

    let (tier, lines) = match input.tool_name.as_str() {
        "Read" | "Glob" | "Grep" | "LS" => {
            let target = input
                .tool_input
                .get("file_path")
                .or_else(|| input.tool_input.get("path"))
                .and_then(|v| v.as_str())
                .unwrap_or(".");
            (RiskTier::T0, vec![format!("READ {target}"), context])
        }
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => {
            let target = input
                .tool_input
                .get("file_path")
                .or_else(|| input.tool_input.get("notebook_path"))
                .and_then(|v| v.as_str())
                .filter(|path| !path.is_empty())
                .ok_or("missing edit target path")?;
            (
                RiskTier::T1,
                vec![format!("{} {target}", input.tool_name), context],
            )
        }
        "Bash" => {
            let cmd = input
                .tool_input
                .get("command")
                .and_then(|v| v.as_str())
                .filter(|cmd| !cmd.trim().is_empty())
                .ok_or("missing Bash command")?;
            let tier = classify_bash_command(cmd);
            (
                tier,
                vec![
                    format!("CMD: {cmd}"),
                    context,
                    format!("tier: {}", tier.as_str()),
                ],
            )
        }
        other => (RiskTier::T1, vec![format!("TOOL: {other}"), context]),
    };
    Ok((tier, lines, canonical))
}

pub fn classify_bash_command(cmd: &str) -> RiskTier {
    let lower = cmd.to_ascii_lowercase();

    // Preserve the highest risk of recognizable destructive operations.
    let destructive = [
        "rm -rf",
        "rm -fr",
        "git reset --hard",
        "sudo ",
        "mkfs",
        "dd if=",
        "chmod 777",
        ":(){",
    ];
    if destructive.iter().any(|pattern| lower.contains(pattern)) {
        return RiskTier::T3;
    }

    let words: Vec<_> = cmd.split_ascii_whitespace().collect();
    let pushes: Vec<_> = words
        .iter()
        .enumerate()
        .filter_map(|(index, word)| {
            (word.trim_matches(['\'', '"']).rsplit('/').next() == Some("git"))
                .then(|| git_push_args(&words[index + 1..]))
                .flatten()
        })
        .collect();
    let force_push = pushes.iter().any(|args| {
        args.iter().any(|word| {
            let flag = word.trim_matches(['\'', '"']);
            flag == "--force"
                || flag == "--force-with-lease"
                || flag.starts_with("--force-with-lease=")
                || flag.starts_with('+')
                || short_option_contains(flag, 'f')
        })
    });
    if force_push {
        return RiskTier::T3;
    }
    if !pushes.is_empty() {
        return RiskTier::T2;
    }

    // Shell syntax can change what runs. Only simple commands qualify for T0.
    const SHELL_SYNTAX: &str = r#"&;|<>$`\'"(){}*?[]~!"#;
    if cmd
        .chars()
        .any(|ch| (ch.is_control() && ch != '\t') || SHELL_SYNTAX.contains(ch))
    {
        return RiskTier::T2;
    }

    match words.as_slice() {
        ["git", "branch", args @ ..] => {
            if args
                .iter()
                .all(|arg| matches!(*arg, "--show-current" | "--list" | "-a" | "-r"))
            {
                RiskTier::T0
            } else if args.iter().any(|arg| {
                matches!(*arg, "--delete" | "--move" | "--force")
                    || ['d', 'D', 'm', 'M', 'f']
                        .iter()
                        .any(|&flag| short_option_contains(arg, flag))
            }) {
                RiskTier::T3
            } else {
                RiskTier::T1
            }
        }
        ["git", "push", ..]
        | ["cargo" | "npm", "publish", ..]
        | ["pip" | "apt", "install", ..]
        | ["docker", "push", ..] => RiskTier::T2,
        [program, args @ ..] if is_command_wrapper(program, args) => RiskTier::T2,
        ["git", "status", ..] => RiskTier::T0,
        ["git", "diff" | "log", args @ ..] if args.iter().all(|arg| is_read_only_git_arg(arg)) => {
            RiskTier::T0
        }
        ["ls" | "pwd" | "cat" | "head" | "tail", ..] => RiskTier::T0,
        ["rg", args @ ..]
            if !args
                .iter()
                .any(|arg| *arg == "--pre" || arg.starts_with("--pre=")) =>
        {
            RiskTier::T0
        }
        _ => RiskTier::T1,
    }
}

/// Skip Git's global options before identifying the subcommand. Values belong
/// to their option, so a directory/config value named "push" cannot become it.
fn git_push_args<'a>(mut words: &'a [&str]) -> Option<&'a [&'a str]> {
    while let Some((word, remaining)) = words.split_first() {
        let word = word.trim_matches(['\'', '"']);
        if word == "push" {
            return Some(remaining);
        }
        if matches!(
            word,
            "-C" | "-c"
                | "--git-dir"
                | "--work-tree"
                | "--namespace"
                | "--config-env"
                | "--super-prefix"
        ) {
            words = remaining.get(1..)?;
        } else if matches!(
            word,
            "-p" | "--paginate"
                | "-P"
                | "--no-pager"
                | "--bare"
                | "--no-replace-objects"
                | "--literal-pathspecs"
                | "--glob-pathspecs"
                | "--noglob-pathspecs"
                | "--icase-pathspecs"
                | "--no-optional-locks"
                | "--no-lazy-fetch"
                | "--no-advice"
        ) || word.starts_with("-C")
            || word.starts_with("-c")
            || matches!(
                word.split_once('=').map(|(option, _)| option),
                Some(
                    "--git-dir"
                        | "--work-tree"
                        | "--namespace"
                        | "--config-env"
                        | "--exec-path"
                        | "--super-prefix"
                )
            )
        {
            words = remaining;
        } else {
            return None;
        }
    }
    None
}

fn is_read_only_git_arg(arg: &str) -> bool {
    !arg.starts_with('-')
        || matches!(
            arg.split('=').next(),
            Some(
                "--" | "--cached"
                    | "--staged"
                    | "--stat"
                    | "--shortstat"
                    | "--oneline"
                    | "--name-only"
                    | "--name-status"
                    | "--no-ext-diff"
                    | "--no-textconv"
                    | "--no-color"
                    | "--format"
                    | "--max-count"
                    | "-n"
                    | "-p"
            )
        )
}

fn short_option_contains(word: &str, flag: char) -> bool {
    word.strip_prefix('-')
        .is_some_and(|options| !options.starts_with('-') && options.contains(flag))
}

fn is_command_wrapper(program: &str, args: &[&str]) -> bool {
    let program = program.rsplit('/').next().unwrap_or(program);
    match program {
        "eval" | "curl" | "wget" => true,
        "sh" | "bash" | "zsh" => args.iter().any(|arg| short_option_contains(arg, 'c')),
        "python" | "python2" | "python3" => args.iter().any(|arg| short_option_contains(arg, 'c')),
        "node" => args.iter().any(|arg| {
            short_option_contains(arg, 'e') || *arg == "--eval" || arg.starts_with("--eval=")
        }),
        _ => false,
    }
}

fn detect_git_context(cwd: &str) -> (String, String) {
    let repo = Command::new("git")
        .args(["-C", cwd, "rev-parse", "--show-toplevel"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| {
            let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
            std::path::Path::new(&s)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
        })
        .unwrap_or_else(|| cwd.to_string());

    let branch = Command::new("git")
        .args(["-C", cwd, "rev-parse", "--abbrev-ref", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|| "no-git".to_string());

    (repo, branch)
}

pub fn build_claude_challenge(input: &ClaudeHookInput) -> Result<ChallengeRequest, String> {
    let (tier, summary_lines, canonical) = classify_claude_tool(input)?;
    let action_hash = keccak256(canonical.as_bytes());
    let mut nonce = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut nonce);

    let confirm_code = if tier == RiskTier::T3 {
        let c0 = HEX_ALPHABET[(nonce[0] & 0x0f) as usize] as char;
        let c1 = HEX_ALPHABET[(nonce[1] & 0x0f) as usize] as char;
        Some(format!("{c0}{c1}"))
    } else {
        None
    };

    let ts = now_ms();
    Ok(ChallengeRequest {
        v: PROTOCOL_VERSION,
        challenge_id: format!("claude-{}", hex::encode(nonce)),
        nonce,
        ts_ms: ts,
        expires_ms: ts + 60_000,
        ttl_ms: 60_000,
        kind: ActionKind::ToolCall,
        host_claimed_tier: tier,
        summary_lines,
        action_hash,
        confirm_code,
        eip3009: None,
    })
}

/// Evaluates a Claude Code `PreToolUse` event through `SignetTransport`, verifies
/// the cryptographic receipt signature, logs to tamper-evident SQLite, and returns
/// the exact Claude Code hook decision JSON.
pub fn handle_claude_pre_tool_use(
    input: &ClaudeHookInput,
    transport: &mut dyn SignetTransport,
    audit: &AuditLog,
) -> Result<(ClaudeHookOutput, SignedReceipt), String> {
    let req = build_claude_challenge(input)?;
    let receipt = match transport.request_approval(&req) {
        Ok(r) => r,
        Err(err) => {
            // Fail closed on transport error / heartbeat timeout.
            return Ok((
                ClaudeHookOutput::fail_closed(&format!("hardware approval unavailable ({err})")),
                SignedReceipt {
                    v: PROTOCOL_VERSION,
                    challenge_id: req.challenge_id,
                    effective_tier: req.host_claimed_tier,
                    decision: Decision::Timeout,
                    request_voice_steer: false,
                    voice_steer_note: None,
                    signed_digest: req.action_hash,
                    signature: Vec::new(),
                    eip3009_signature: None,
                    signer_pubkey: Vec::new(),
                    policy_epoch: 0,
                    cumulative_spent_micro_usdc: 0,
                    device_ts_ms: now_ms(),
                },
            ));
        }
    };

    // Always verify cryptographic signature BEFORE honoring ALLOW.
    verify_receipt(&receipt, transport.expected_pubkey())?;
    if receipt.challenge_id != req.challenge_id {
        return Err("receipt challenge ID does not match the tool challenge".into());
    }
    if receipt.decision == Decision::Allow && now_ms() > req.expires_ms {
        return Err("tool approval arrived after the challenge expired".into());
    }
    if receipt.signed_digest != req.action_hash {
        return Err("receipt signed_digest does not match canonical tool action_hash".into());
    }

    audit.append(&req, &receipt)?;

    let (permission_decision, reason) = match receipt.decision {
        Decision::Allow => (
            "allow".to_string(),
            format!(
                "SIGNET APPROVED ({}) challenge={}",
                receipt.effective_tier.as_str(),
                receipt.challenge_id
            ),
        ),
        Decision::Deny => {
            if receipt.request_voice_steer {
                let note = receipt
                    .voice_steer_note
                    .as_deref()
                    .unwrap_or("Stop and ask the user for an alternative approach.");
                (
                    "deny".to_string(),
                    format!("[SIGNET SPEAK-TO-STEER REDIRECT]: {note}"),
                )
            } else {
                (
                    "deny".to_string(),
                    format!(
                        "SIGNET DENIED by operator ({}) challenge={}",
                        receipt.effective_tier.as_str(),
                        receipt.challenge_id
                    ),
                )
            }
        }
        Decision::KillSwitch => (
            "deny".to_string(),
            "SIGNET KILL_SWITCH ACTIVE: physical stop-switch is disarmed".to_string(),
        ),
        Decision::Timeout => (
            "deny".to_string(),
            "SIGNET TIMEOUT: approval window expired (fail-closed)".to_string(),
        ),
    };

    Ok((
        ClaudeHookOutput {
            hook_specific_output: ClaudeHookSpecificOutput {
                hook_event_name: "PreToolUse".into(),
                permission_decision,
                permission_decision_reason: reason,
            },
        },
        receipt,
    ))
}
