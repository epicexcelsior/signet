//! Receipt-gated outbound messaging to a host-configured HTTPS webhook.
use crate::{
    audit::AuditLog,
    gateway::{authorize_receipt, challenge_with_review_lines, request_receipt, wrap_review_line},
    live_env::{https_host, https_request},
    transport::SignetTransport,
};
use serde::Serialize;
use serde_json::json;
use signet_proto::{ChallengeRequest, RiskTier, SignedReceipt};

pub struct WebhookMessage {
    channel: String,
    message: String,
    challenge: ChallengeRequest,
}

impl WebhookMessage {
    pub fn new(channel: &str, message: &str) -> Result<Self, String> {
        if !(1..=64).contains(&channel.len())
            || !channel
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._#-".contains(&b))
        {
            return Err(
                "webhook channel must be 1..=64 characters from A-Z, a-z, 0-9, ._#-".into(),
            );
        }
        let message = message.trim();
        if !(1..=512).contains(&message.chars().count()) {
            return Err("webhook message must be 1..=512 characters after trimming".into());
        }
        let canonical = json!(["SIGNET_WEBHOOK_V1", channel, message]).to_string();
        // Keep all user text in the frame. The OLED and terminal renderers
        // escape controls for review, while JSON handles them on the wire.
        let lines = [
            "SEND WEBHOOK".into(),
            format!("ch: {channel}"),
            format!("msg: {message}"),
        ]
        .into_iter()
        .flat_map(|line| wrap_review_line(&line))
        .collect();
        let challenge =
            challenge_with_review_lines("webhook", canonical.as_bytes(), RiskTier::T2, lines);
        Ok(Self {
            channel: channel.into(),
            message: message.into(),
            challenge,
        })
    }

    pub fn challenge(&self) -> &ChallengeRequest {
        &self.challenge
    }

    pub fn channel(&self) -> &str {
        &self.channel
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

#[derive(Debug)]
pub struct WebhookDelivery {
    pub target_host: String,
    pub http_status: u16,
}

#[derive(Debug, Serialize)]
pub struct WebhookResult {
    pub target_host: String,
    pub http_status: u16,
    pub delivered: bool,
    pub channel: String,
    pub message: String,
    pub receipt: SignedReceipt,
}

pub fn execute_verified_webhook(
    action: &WebhookMessage,
    receipt: &SignedReceipt,
    pin: Option<&[u8]>,
    audit: &AuditLog,
    execute: impl FnOnce(&WebhookMessage) -> Result<WebhookDelivery, String>,
) -> Result<WebhookResult, String> {
    authorize_receipt(action.challenge(), receipt, pin, audit)?;
    let delivery = execute(action)?;
    Ok(WebhookResult {
        target_host: delivery.target_host,
        http_status: delivery.http_status,
        delivered: true,
        channel: action.channel.clone(),
        message: action.message.clone(),
        receipt: receipt.clone(),
    })
}

pub fn request_and_execute_webhook_with(
    action: &WebhookMessage,
    transport: &mut dyn SignetTransport,
    audit: &AuditLog,
    execute: impl FnOnce(&WebhookMessage) -> Result<WebhookDelivery, String>,
) -> Result<WebhookResult, String> {
    let receipt = request_receipt(action.challenge(), transport, audit)?;
    execute_verified_webhook(
        action,
        &receipt,
        transport.expected_pubkey(),
        audit,
        execute,
    )
}

#[derive(Debug)]
pub struct WebhookPayload {
    pub content_type: &'static str,
    pub title: Option<String>,
    pub body: String,
}

pub fn format_webhook_payload(
    url: &str,
    action: &WebhookMessage,
) -> Result<WebhookPayload, String> {
    let host = https_host(url)?.to_ascii_lowercase();
    let path = url["https://".len()..]
        .split(['?', '#'])
        .next()
        .unwrap_or_default()
        .split_once('/')
        .map_or("", |(_, path)| path);
    let channel = action.channel();
    let message = action.message();
    let text = format!("[{channel}] {message}");
    let json = match host.as_str() {
        "discord.com" | "discordapp.com" if path.starts_with("api/webhooks/") => {
            json!({"content":text})
        }
        "hooks.slack.com" => json!({"text":text}),
        "ntfy.sh" => {
            return Ok(WebhookPayload {
                content_type: "text/plain; charset=utf-8",
                title: Some(format!("Signet [{channel}]")),
                body: message.into(),
            })
        }
        _ => json!({"channel":channel, "message":message, "source":"signet"}),
    };
    Ok(WebhookPayload {
        content_type: "application/json",
        title: None,
        body: json.to_string(),
    })
}

pub fn post_webhook(url: &str, action: &WebhookMessage) -> Result<WebhookDelivery, String> {
    let host = https_host(url)?;
    let payload = format_webhook_payload(url, action)?;
    let mut headers = vec![("Content-Type", payload.content_type)];
    if let Some(title) = &payload.title {
        headers.push(("Title", title));
    }
    let response = https_request("POST", url, &headers, Some(payload.body.as_bytes()))?;
    if !(200..300).contains(&response.status) {
        return Err(format!("webhook failed (HTTP {})", response.status));
    }
    Ok(WebhookDelivery {
        target_host: host.into(),
        http_status: response.status,
    })
}
