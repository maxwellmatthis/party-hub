use super::{EmailNotification, build_email};
use crate::config::AppConfig;
use actix_web::web;
use hickory_resolver::TokioResolver;
use hickory_resolver::proto::rr::RData;
use lettre::transport::smtp::client::{Tls, TlsParameters};
use lettre::{SmtpTransport, Transport};
use r2d2::Pool;
use r2d2_sqlite::SqliteConnectionManager;
use uuid::Uuid;

/// Get MX records for a domain, sorted by priority (lower number = higher priority)
async fn get_mx_records(domain: &str) -> Result<Vec<(u16, String)>, String> {
    let resolver = TokioResolver::builder_tokio()
        .map_err(|e| format!("Failed to create DNS resolver: {}", e))?
        .build()
        .map_err(|e| format!("Failed to create DNS resolver: {}", e))?;

    let mx_records = resolver
        .mx_lookup(domain)
        .await
        .map_err(|e| format!("Failed to resolve MX records for {}: {}", domain, e))?;

    let mut records: Vec<(u16, String)> = mx_records
        .answers()
        .iter()
        .filter_map(|record| match &record.data {
            RData::MX(mx) => Some((mx.preference, mx.exchange.to_utf8())),
            _ => None,
        })
        .collect();

    // Sort by priority (lower number = higher priority)
    records.sort_by_key(|r| r.0);

    Ok(records)
}

/// Send email directly to recipient's mail server (bypasses sender's SMTP server)
/// This is useful when you have SPF/DKIM configured for your domain
async fn send_email_direct(
    from_addr: &str,
    to_addr: &str,
    to_email: &str,
    notification: &EmailNotification,
    language: Option<&str>,
) -> Result<(), String> {
    // Extract domain from recipient email
    let to_domain = to_email
        .split('@')
        .nth(1)
        .ok_or_else(|| "Invalid recipient email address".to_string())?;

    // Get MX records for the recipient's domain
    let mx_records = get_mx_records(to_domain).await?;

    if mx_records.is_empty() {
        return Err(format!("No MX records found for {}", to_domain));
    }

    // Generate a unique Message-ID
    let from_domain = from_addr
        .split('@')
        .nth(1)
        .and_then(|s| s.split('>').next())
        .unwrap_or("localhost");
    let message_id = format!(
        "<{}.{}@{}>",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs(),
        Uuid::new_v4(),
        from_domain
    );

    // Create the email message with Message-ID header
    let rendered_name = to_addr
        .split('<')
        .next()
        .unwrap_or_default()
        .trim()
        .trim_matches('"');
    let message = build_email(
        from_addr,
        rendered_name,
        to_email,
        notification,
        language,
        Some(message_id),
    )?;

    // Try each MX server in order of priority
    for (_priority, mx_host) in mx_records {
        // For direct MX connections, we need to be more lenient with TLS
        // Many MX servers have certificates that don't exactly match their hostname
        let tls = match TlsParameters::builder(mx_host.clone())
            .dangerous_accept_invalid_hostnames(true)
            .build()
        {
            Ok(params) => params,
            Err(e) => {
                eprintln!(
                    "[EMAIL] Failed to create TLS parameters for {}: {}",
                    mx_host, e
                );
                continue;
            }
        };

        // Try to connect and send
        let mailer = match SmtpTransport::relay(&mx_host) {
            Ok(builder) => builder.tls(Tls::Opportunistic(tls)).port(25).build(),
            Err(e) => {
                eprintln!(
                    "[EMAIL] Failed to create SMTP transport for {}: {}",
                    mx_host, e
                );
                continue;
            }
        };

        match mailer.send(&message) {
            Ok(_) => {
                return Ok(());
            }
            Err(e) => {
                eprintln!("[EMAIL] Failed to send via {}: {}", mx_host, e);
                continue;
            }
        }
    }

    Err(format!(
        "Failed to send email via any MX server for {}",
        to_domain
    ))
}

/// Sends emails to guests directly to their mail servers (requires SPF/DKIM setup)
pub async fn send_emails_direct(
    db: web::Data<Pool<SqliteConnectionManager>>,
    config: &AppConfig,
    notification: EmailNotification,
    guest_ids: Vec<String>,
) -> Result<(), String> {
    let smtp_from = match &config.smtp_from {
        Some(addr) => addr,
        None => {
            return Ok(());
        }
    };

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

    // Send email to each guest
    for (email, first, last, language) in guest_emails {
        let recipient_name = format!("{} {}", first, last).trim().to_string();
        let to_addr = format!("{} <{}>", recipient_name, email);

        match send_email_direct(
            smtp_from,
            &to_addr,
            &email,
            &notification,
            language.as_deref(),
        )
        .await
        {
            Ok(_) => {}
            Err(e) => {
                eprintln!("[EMAIL ERROR] Failed to send to {}: {}", email, e);
            }
        }
    }

    Ok(())
}
