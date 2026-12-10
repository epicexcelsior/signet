//! Read GitHub issues and gate comment/close actions on a verified receipt.
use crate::{
    audit::AuditLog,
    gateway::{authorize_receipt, challenge, request_receipt},
    live_env::{https_request, redact_pat, validate_github_repo, validate_pat},
    transport::SignetTransport,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use signet_proto::{ChallengeRequest, RiskTier, SignedReceipt};

#[derive(Debug, Serialize)]
pub struct GhIssueView {
    pub repo: String,
    pub issue_number: u64,
    pub title: String,
    pub state: String,
    pub body: Option<String>,
    pub issue_url: String,
}

#[derive(Deserialize)]
struct ApiIssue {
    number: u64,
    title: String,
    state: String,
    body: Option<String>,
    pull_request: Option<Value>,
}

fn validate_issue(repo: &str, number: u64) -> Result<(), String> {
    validate_github_repo(repo)?;
    if number == 0 {
        return Err("GitHub issue number must be positive".into());
    }
    Ok(())
}

fn api_issue_url(repo: &str, number: u64) -> String {
    format!("https://api.github.com/repos/{repo}/issues/{number}")
}

fn issue_url(repo: &str, number: u64) -> String {
    format!("https://github.com/{repo}/issues/{number}")
}

fn github_json<T: serde::de::DeserializeOwned>(
    method: &str,
    url: &str,
    pat: Option<&str>,
    body: Option<&Value>,
    expected_status: u16,
) -> Result<T, String> {
    let mut headers = vec![
        ("Accept", "application/vnd.github+json"),
        ("X-GitHub-Api-Version", "2022-11-28"),
        ("User-Agent", "signet-proxy"),
    ];
    let authorization;
    if let Some(pat) = pat {
        validate_pat(pat)?;
        authorization = format!("Bearer {pat}");
        headers.push(("Authorization", &authorization));
    }
    let body = body.map(Value::to_string);
    if body.is_some() {
        headers.push(("Content-Type", "application/json"));
    }
    let response = https_request(method, url, &headers, body.as_deref().map(str::as_bytes))?;
    if response.status != expected_status {
        return Err(format!("GitHub {method} failed (HTTP {})", response.status));
    }
    serde_json::from_slice(&response.body).map_err(|_| format!("invalid GitHub {method} response"))
}

pub fn read_github_issue(
    repo: &str,
    issue_number: u64,
    pat: Option<&str>,
) -> Result<GhIssueView, String> {
    validate_issue(repo, issue_number)?;
    let issue: ApiIssue = github_json("GET", &api_issue_url(repo, issue_number), pat, None, 200)?;
    if issue.number != issue_number || issue.pull_request.is_some() {
        return Err("GitHub response did not identify the requested issue".into());
    }
    Ok(GhIssueView {
        repo: repo.into(),
        issue_number,
        title: redact_pat(&issue.title, pat),
        state: redact_pat(&issue.state, pat),
        body: issue.body.map(|body| redact_pat(&body, pat)),
        issue_url: issue_url(repo, issue_number),
    })
}

pub struct GhIssueAction {
    repo: String,
    issue_number: u64,
    comment: Option<String>,
    close: bool,
    challenge: ChallengeRequest,
}

impl GhIssueAction {
    pub fn new(
        repo: &str,
        issue_number: u64,
        comment: Option<&str>,
        close: bool,
    ) -> Result<Self, String> {
        validate_issue(repo, issue_number)?;
        if comment.is_some_and(|text| text.trim().is_empty() || text.len() > 4000) {
            return Err("GitHub issue comment must contain text and be 1..=4000 bytes".into());
        }
        if comment.is_none() && !close {
            return Err("specify an issue comment or close the issue".into());
        }
        let label = if close { "CLOSE" } else { "COMMENT" };
        let mut lines = vec![
            format!("GH ISSUE #{issue_number} {label}"),
            format!("repo: {repo}"),
        ];
        if let Some(comment) = comment {
            let mut chars = comment.chars();
            let preview: String = chars.by_ref().take(80).collect();
            let suffix = if chars.next().is_some() { "..." } else { "" };
            lines.push(format!("msg: {preview}{suffix}"));
        }
        let canonical =
            json!(["SIGNET_GH_ISSUE_V1", repo, issue_number, comment, close]).to_string();
        let tier = if close { RiskTier::T3 } else { RiskTier::T2 };
        Ok(Self {
            repo: repo.into(),
            issue_number,
            comment: comment.map(str::to_owned),
            close,
            challenge: challenge("gh-issue", canonical.as_bytes(), tier, lines),
        })
    }

    pub fn challenge(&self) -> &ChallengeRequest {
        &self.challenge
    }

    pub fn comment(&self) -> Option<&str> {
        self.comment.as_deref()
    }
}

pub struct GhIssueEffect {
    pub comment_url: Option<String>,
    pub closed: bool,
}

#[derive(Debug, Serialize)]
pub struct GhIssueResult {
    pub repo: String,
    pub issue_number: u64,
    pub action: &'static str,
    pub comment_url: Option<String>,
    pub issue_url: String,
    pub closed: bool,
    pub receipt: SignedReceipt,
}

pub fn execute_verified_gh_issue(
    action: &GhIssueAction,
    receipt: &SignedReceipt,
    pin: Option<&[u8]>,
    audit: &AuditLog,
    execute: impl FnOnce(&GhIssueAction) -> Result<GhIssueEffect, String>,
) -> Result<GhIssueResult, String> {
    authorize_receipt(action.challenge(), receipt, pin, audit)?;
    let effect = execute(action)?;
    Ok(GhIssueResult {
        repo: action.repo.clone(),
        issue_number: action.issue_number,
        action: match (action.comment.is_some(), action.close) {
            (true, true) => "comment-and-close",
            (_, true) => "close",
            (_, false) => "comment",
        },
        comment_url: effect.comment_url,
        issue_url: issue_url(&action.repo, action.issue_number),
        closed: effect.closed,
        receipt: receipt.clone(),
    })
}

pub fn request_and_execute_gh_issue_with(
    action: &GhIssueAction,
    transport: &mut dyn SignetTransport,
    audit: &AuditLog,
    execute: impl FnOnce(&GhIssueAction) -> Result<GhIssueEffect, String>,
) -> Result<GhIssueResult, String> {
    let receipt = request_receipt(action.challenge(), transport, audit)?;
    execute_verified_gh_issue(
        action,
        &receipt,
        transport.expected_pubkey(),
        audit,
        execute,
    )
}

pub fn execute_github_issue_api(
    action: &GhIssueAction,
    pat: &str,
) -> Result<GhIssueEffect, String> {
    // GitHub's Issues API also matches PR numbers. Confirm the resource type
    // before applying a write approved as an issue action.
    read_github_issue(&action.repo, action.issue_number, Some(pat))?;
    let api_url = api_issue_url(&action.repo, action.issue_number);
    let mut comment_url = None;
    if let Some(comment) = action.comment() {
        #[derive(Deserialize)]
        struct ApiComment {
            html_url: String,
        }
        let response: ApiComment = github_json(
            "POST",
            &format!("{api_url}/comments"),
            Some(pat),
            Some(&json!({"body":comment})),
            201,
        )?;
        let expected = issue_url(&action.repo, action.issue_number);
        let valid = response
            .html_url
            .split_once("#issuecomment-")
            .is_some_and(|(url, id)| {
                url.eq_ignore_ascii_case(&expected) && id.parse::<u64>().is_ok_and(|id| id > 0)
            });
        if !valid {
            return Err(
                "GitHub accepted the comment but returned an unexpected comment URL".into(),
            );
        }
        comment_url = Some(response.html_url);
    }
    if action.close {
        let close = github_json::<ApiIssue>(
            "PATCH",
            &api_url,
            Some(pat),
            Some(&json!({"state":"closed"})),
            200,
        )
        .and_then(|issue| {
            if issue.number == action.issue_number && issue.state == "closed" {
                Ok(())
            } else {
                Err("GitHub did not report the issue as closed".into())
            }
        });
        if let Err(error) = close {
            return Err(match &comment_url {
                Some(url) => {
                    format!("GitHub comment posted at {url}; issue closure failed: {error}")
                }
                None => error,
            });
        }
    }
    Ok(GhIssueEffect {
        comment_url,
        closed: action.close,
    })
}
