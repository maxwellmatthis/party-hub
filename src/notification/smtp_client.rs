use super::{EmailNotification, build_email};
use crate::config::AppConfig;
use actix_web::web;
use lettre::transport::smtp::authentication::Credentials;
use lettre::{SmtpTransport, Transport};
use r2d2::Pool;
use r2d2_sqlite::SqliteConnectionManager;

pub fn is_smtp_client_configured(config: &AppConfig) -> bool {
    config.smtp_client_configured()
}

/// Sends emails to guests via SMTP client (authenticated with mail provider)
/// If not configured, silently skips sending emails
pub async fn send_emails_via_client(
    db: web::Data<Pool<SqliteConnectionManager>>,
    config: &AppConfig,
    notification: EmailNotification,
    guest_ids: Vec<String>,
) -> Result<(), String> {
    // Check if SMTP is configured - if not, skip silently
    if !is_smtp_client_configured(config) {
        return Ok(());
    }

    let smtp_server = config.smtp_server.as_ref().unwrap();
    let smtp_username = config.smtp_username.as_ref().unwrap();
    let smtp_password = config.smtp_password.as_ref().unwrap();
    let smtp_from = config.smtp_from.as_ref().unwrap();

    let conn = db.get().map_err(|_| "Database connection failed")?;

    // Get email addresses for all guests
    let placeholders = guest_ids.iter().map(|_| "?").collect::<Vec<_>>().join(", ");
    let query = format!(
        "SELECT email, first, last, language FROM guests WHERE id IN ({}) AND email != ''",
        placeholders
    );

    let mut stmt = conn
        .prepare(&query)
        .map_err(|e| format!("Failed to prepare query: {}", e))?;

    let params: Vec<&dyn rusqlite::ToSql> = guest_ids
        .iter()
        .map(|id| id as &dyn rusqlite::ToSql)
        .collect();

    let guest_emails: Vec<(String, String, String, Option<String>)> = stmt
        .query_map(params.as_slice(), |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<String>>(3)?,
            ))
        })
        .map_err(|e| format!("Failed to execute query: {}", e))?
        .filter_map(|r| r.ok())
        .collect();

    if guest_emails.is_empty() {
        return Ok(()); // No guests with email addresses
    }

    // Create SMTP transport
    let creds = Credentials::new(smtp_username.clone(), smtp_password.clone());
    let mailer = SmtpTransport::relay(smtp_server)
        .map_err(|e| format!("Failed to create SMTP transport: {}", e))?
        .credentials(creds)
        .build();

    // Send email to each guest
    for (email, first, last, language) in guest_emails {
        let recipient_name = format!("{} {}", first, last).trim().to_string();

        let message = build_email(
            smtp_from,
            &recipient_name,
            &email,
            &notification,
            language.as_deref(),
            None,
        )?;

        match mailer.send(&message) {
            Ok(_) => {}
            Err(e) => {
                eprintln!("[EMAIL ERROR] Failed to send email to {}: {}", email, e);
            }
        }
    }

    Ok(())
}
