//! The `smtp2go` mailer: it sends through the SMTP2GO HTTP API with an API key
//! (<https://developers.smtp2go.com/docs/send-an-email>). A failed send returns an error, so a
//! queued email is retried; a rejected key or payload fails at once.

use std::time::Duration;

use base64::prelude::*;
use laravel::Error;
use laravel::config::Section;
use laravel::http::client;
use laravel::mail::{Address, Email, SentMessage, Transport};
use serde_json::{Value, json};

/// SMTP2GO's send API.
const ENDPOINT: &str = "https://api.smtp2go.com/v3/email/send";

/// The API key from the SMTP2GO dashboard (Sending > API Keys), with the "Emails" permission.
#[derive(Debug, Clone, Section)]
pub struct Smtp2goSettings {
    #[env("SMTP2GO_API_KEY", default = "")]
    pub api_key: String,
}

pub struct Smtp2goTransport {
    pub api_key: String,
}

impl Transport for Smtp2goTransport {
    async fn send(&self, email: &Email) -> laravel::Result<SentMessage> {
        if self.api_key.is_empty() {
            return Err(Error::new(
                500,
                NotSent {
                    status: None,
                    reason: "the smtp2go mailer has no API key; set `SMTP2GO_API_KEY`".into(),
                    source: None,
                },
            ));
        }

        let response = client::post(ENDPOINT)
            .accept_json()
            .header("X-Smtp2go-Api-Key", &self.api_key)
            .timeout(Duration::from_secs(30))
            .json(payload(email).await?)
            .await
            .map_err(|error| Error::new(502, error))?;

        let answer = response.json::<Value>().unwrap_or(Value::Null);
        let data = &answer["data"];
        let succeeded = data["succeeded"].as_u64().unwrap_or(0);
        if response.successful() && succeeded > 0 {
            let id = data["email_id"].as_str().unwrap_or_default().to_owned();

            return Ok(SentMessage::new(id));
        }

        let reason = data["error"]
            .as_str()
            .map(str::to_owned)
            .or_else(|| data.get("failures").map(Value::to_string))
            .unwrap_or_else(|| "unknown error".into());
        let status = response.status().as_u16();

        Err(Error::new(
            500,
            NotSent {
                status: Some(status),
                reason,
                // A 4xx (other than 408, 409 and 429) carries the client error, which tells a queued
                // email not to retry: a rejected key or payload fails the same way again.
                source: response.ensure_successful().err(),
            },
        ))
    }
}

/// SMTP2GO did not send the email.
#[derive(Debug, thiserror::Error)]
#[error("SMTP2GO did not send the email{}: {reason}", status.map(|code| format!(" (HTTP {code})")).unwrap_or_default())]
pub struct NotSent {
    status: Option<u16>,
    reason: String,
    #[source]
    source: Option<client::Error>,
}

async fn payload(email: &Email) -> laravel::Result<Value> {
    let mut body = json!({
        "sender": email.from().to_string(),
        "to": addresses(email.to()),
        "subject": email.subject(),
    });
    let fields = body.as_object_mut().expect("the payload is an object");

    for (field, list) in [("cc", email.cc()), ("bcc", email.bcc())] {
        if !list.is_empty() {
            fields.insert(field.into(), addresses(list).into());
        }
    }
    if let Some(html) = email.html() {
        fields.insert("html_body".into(), html.into());
    }
    if let Some(text) = email.text() {
        fields.insert("text_body".into(), text.into());
    }

    let mut headers: Vec<Value> = email
        .headers()
        .iter()
        .map(|(name, value)| json!({ "header": name, "value": value }))
        .collect();
    headers.extend(
        email
            .reply_to()
            .iter()
            .map(|address| json!({ "header": "Reply-To", "value": address.to_string() })),
    );
    if !headers.is_empty() {
        fields.insert("custom_headers".into(), headers.into());
    }

    let (mut attachments, mut inlines) = (Vec::new(), Vec::new());
    for attachment in email.attachments() {
        let blob = BASE64_STANDARD.encode(attachment.bytes().await?);
        match attachment.content_id() {
            Some(id) => inlines.push(json!({ "filename": id, "fileblob": blob, "mimetype": attachment.mime_type() })),
            None => attachments.push(json!({
                "filename": attachment.file_name(),
                "fileblob": blob,
                "mimetype": attachment.mime_type(),
            })),
        }
    }
    if !attachments.is_empty() {
        fields.insert("attachments".into(), attachments.into());
    }
    if !inlines.is_empty() {
        fields.insert("inlines".into(), inlines.into());
    }

    Ok(body)
}

fn addresses(list: &[Address]) -> Vec<String> {
    list.iter().map(ToString::to_string).collect()
}
