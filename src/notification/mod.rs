mod smtp_client;
mod smtp_server;
mod web_push;

use crate::config::{AppConfig, MailSendType};
use actix_web::{Scope, web};
use lettre::message::{MultiPart, SinglePart};
use lettre::{Message, message::Mailbox};

pub use smtp_client::send_emails_via_client;
pub use smtp_server::send_emails_direct;
pub use web_push::{associate_guest, get_vapid_public_key, send_push, web_push_subscribe};

#[derive(Clone)]
pub enum EmailNotification {
    Invitation {
        party_name: String,
        inviter_name: String,
        invitation_url: String,
    },
    Update {
        party_name: String,
        inviter_name: String,
        update: String,
        invitation_url: String,
    },
}

struct RenderedEmail {
    subject: String,
    text: String,
    html: String,
}

impl EmailNotification {
    fn render(&self, guest_name: &str, language: &str) -> RenderedEmail {
        let german = language == "de";
        let guest_name = if guest_name.trim().is_empty() {
            if german { "dort" } else { "there" }
        } else {
            guest_name.trim()
        };

        let (subject, heading, intro, details, action, url) = match self {
            Self::Invitation {
                party_name,
                inviter_name,
                invitation_url,
            } if german => (
                format!("Einladung: {party_name}"),
                "Du bist eingeladen!",
                format!("{inviter_name} hat dich zu {party_name} eingeladen."),
                String::new(),
                "Einladung ansehen",
                invitation_url,
            ),
            Self::Invitation {
                party_name,
                inviter_name,
                invitation_url,
            } => (
                format!("You're invited to {party_name}"),
                "You're invited!",
                format!("{inviter_name} invited you to {party_name}."),
                String::new(),
                "View invitation",
                invitation_url,
            ),
            Self::Update {
                party_name,
                inviter_name,
                update,
                invitation_url,
            } if german => (
                format!("Update: {party_name}"),
                "Neuigkeiten zu deiner Einladung",
                format!("{inviter_name} hat ein Update zu {party_name} geteilt."),
                update.clone(),
                "Einladung ansehen",
                invitation_url,
            ),
            Self::Update {
                party_name,
                inviter_name,
                update,
                invitation_url,
            } => (
                format!("Update: {party_name}"),
                "An update to your invitation",
                format!("{inviter_name} shared an update about {party_name}."),
                update.clone(),
                "View invitation",
                invitation_url,
            ),
        };

        let greeting = if german {
            format!("Hallo {guest_name},")
        } else {
            format!("Hi {guest_name},")
        };
        let text = if details.is_empty() {
            format!("{greeting}\n\n{intro}\n\n{action}: {url}")
        } else {
            format!("{greeting}\n\n{intro}\n\n{details}\n\n{action}: {url}")
        };
        let details_html = if details.is_empty() {
            String::new()
        } else {
            format!(
                "<div style=\"margin:24px 0;padding:16px;border-left:4px solid #667eea;background:#f5f6fb;color:#333;\">{}</div>",
                escape_html(&details).replace('\n', "<br>")
            )
        };
        let html = format!(
            "<!doctype html><html><body style=\"margin:0;padding:24px;background:#f4f6fb;font-family:Arial,sans-serif;color:#222;\"><div style=\"max-width:560px;margin:0 auto;background:#fff;border-radius:12px;overflow:hidden;\"><div style=\"padding:24px 32px;background:#667eea;color:#fff;\"><h1 style=\"margin:0;font-size:24px;\">PartyHub</h1></div><div style=\"padding:32px;\"><p style=\"color:#555;\">{}</p><h2 style=\"margin:0 0 16px;font-size:22px;\">{}</h2><p style=\"line-height:1.6;\">{}</p>{}<p style=\"margin:28px 0;\"><a href=\"{}\" style=\"display:inline-block;padding:12px 20px;background:#667eea;color:#fff;text-decoration:none;border-radius:6px;font-weight:bold;\">{}</a></p><p style=\"font-size:13px;color:#777;\">{}</p></div></div></body></html>",
            escape_html(&greeting),
            escape_html(heading),
            escape_html(&intro),
            details_html,
            escape_html(url),
            escape_html(action),
            escape_html(url)
        );

        RenderedEmail {
            subject,
            text,
            html,
        }
    }
}

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn build_email(
    from: &str,
    to: &str,
    to_email: &str,
    notification: &EmailNotification,
    language: Option<&str>,
    message_id: Option<String>,
) -> Result<Message, String> {
    let email_language = if language == Some("de") { "de" } else { "en" };
    let rendered = notification.render(to, email_language);
    let recipient: Mailbox = if to.trim().is_empty() {
        to_email
            .parse()
            .map_err(|error| format!("Invalid to address: {error}"))?
    } else {
        format!("{} <{}>", to, to_email)
            .parse()
            .map_err(|error| format!("Invalid to address: {error}"))?
    };

    let builder = Message::builder()
        .from(
            from.parse()
                .map_err(|error| format!("Invalid from address: {error}"))?,
        )
        .to(recipient)
        .subject(rendered.subject);
    let builder = builder.message_id(message_id);

    builder
        .multipart(
            MultiPart::alternative()
                .singlepart(SinglePart::plain(rendered.text))
                .singlepart(SinglePart::html(rendered.html)),
        )
        .map_err(|error| format!("Failed to build email: {error}"))
}

/// Main email sending function that chooses between client and direct sending
pub async fn send_emails(
    db: web::Data<r2d2::Pool<r2d2_sqlite::SqliteConnectionManager>>,
    config: &AppConfig,
    notification: EmailNotification,
    guest_ids: Vec<String>,
) -> Result<(), String> {
    match &config.mail_sendtype {
        MailSendType::Client => send_emails_via_client(db, config, notification, guest_ids).await,
        MailSendType::Direct => send_emails_direct(db, config, notification, guest_ids).await,
        MailSendType::Auto | MailSendType::Invalid(_) => {
            if config.smtp_client_configured() {
                send_emails_via_client(db, config, notification, guest_ids).await
            } else {
                send_emails_direct(db, config, notification, guest_ids).await
            }
        }
    }
}

pub fn subroutes() -> Scope {
    web::scope("/notifications")
        .service(get_vapid_public_key)
        .service(web_push_subscribe)
        .service(associate_guest)
}

#[cfg(test)]
mod tests {
    use super::{EmailNotification, build_email};

    #[test]
    fn invitation_and_update_emails_are_localized_and_html_escaped() {
        let invitation = EmailNotification::Invitation {
            party_name: "Pasta & Friends".to_string(),
            inviter_name: "Sam <Host>".to_string(),
            invitation_url: "https://example.test/invite".to_string(),
        };
        let english = invitation.render("Alex", "en");
        assert!(english.subject.contains("Pasta & Friends"));
        assert!(english.text.contains("Sam <Host> invited you"));
        assert!(english.html.contains("Sam &lt;Host&gt;"));
        assert!(english.html.contains("Pasta &amp; Friends"));

        let update = EmailNotification::Update {
            party_name: "Geburtstag".to_string(),
            inviter_name: "Sam".to_string(),
            update: "<script>unsafe</script>".to_string(),
            invitation_url: "https://example.test/einladung".to_string(),
        };
        let german = update.render("Alex", "de");
        assert!(german.subject.starts_with("Update:"));
        assert!(german.text.contains("Sam hat ein Update"));
        assert!(german.html.contains("&lt;script&gt;unsafe&lt;/script&gt;"));
        assert!(!german.html.contains("<script>"));

        let message = build_email(
            "PartyHub <noreply@example.test>",
            "Alex",
            "alex@example.test",
            &invitation,
            Some("en"),
            None,
        )
        .unwrap();
        let formatted = String::from_utf8_lossy(&message.formatted()).into_owned();
        assert!(formatted.contains("multipart/alternative"));
        assert!(formatted.contains("text/html"));
        assert!(formatted.contains("View invitation"));
    }
}
