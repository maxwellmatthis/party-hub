use actix_files::NamedFile;
use actix_web::middleware;
use actix_web::{App, HttpResponse, HttpServer, get, web};
mod config;
use crate::config::{AppConfig, MailSendType};
use db::prepare_db;
use r2d2_sqlite::SqliteConnectionManager;
use std::fs;
mod admin;
mod auth;
mod db;
mod guest;
mod invitation;
mod mcp;
mod notification;
mod party;

#[get("/static/{filename:.*}")]
async fn serve_static(
    path: web::Path<String>,
    config: web::Data<AppConfig>,
) -> actix_web::Result<NamedFile> {
    let filename = path.into_inner();
    Ok(NamedFile::open(config.static_path(&filename))?)
}

#[get("/web-push-service-worker.js")]
async fn serve_service_worker(config: web::Data<AppConfig>) -> HttpResponse {
    let file_path = config.static_path("web-push-service-worker.js");

    let file_content = match fs::read(file_path) {
        Ok(content) => content,
        Err(_) => return HttpResponse::NotFound().body("Service worker script not found"),
    };

    HttpResponse::Ok()
        .content_type("application/javascript")
        .insert_header(("Service-Worker-Allowed", "/"))
        .body(file_content)
}

#[get("/favicon.ico")]
async fn serve_favicon(config: web::Data<AppConfig>) -> actix_web::Result<NamedFile> {
    Ok(NamedFile::open(config.static_path("logo/favicon.ico"))?)
}

#[get("/manifest.json")]
async fn serve_manifest(config: web::Data<AppConfig>) -> actix_web::Result<NamedFile> {
    Ok(NamedFile::open(config.static_path("manifest.json"))?)
}

fn detect_language(req: &actix_web::HttpRequest) -> String {
    if let Some(accept_lang) = req.headers().get("accept-language") {
        if let Ok(lang_str) = accept_lang.to_str() {
            // Parse Accept-Language header (e.g., "de-DE,de;q=0.8,en;q=0.6")
            for lang_part in lang_str.split(',') {
                let lang_code = lang_part.split(';').next().unwrap_or("").trim();

                // Check for German variants
                if lang_code.starts_with("de") {
                    return "de".to_string();
                }
                // Default to English for any other language
            }
        }
    }
    "en".to_string() // Default to English
}

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    let config = AppConfig::from_env();
    prepare_db(&config.sqlite_db_path).expect("FATAL: Unable to set up DB!");
    let manager = SqliteConnectionManager::file(&config.sqlite_db_path);
    let pool = r2d2::Pool::new(manager).unwrap();

    // Check email configuration and warn if not set up properly
    let smtp_client_configured = config.smtp_client_configured();
    let smtp_direct_configured = config.smtp_direct_configured();

    match &config.mail_sendtype {
        MailSendType::Client => {
            if smtp_client_configured {
                println!(
                    "INFO: Email notifications enabled via SMTP client (MAIL_SENDTYPE=client)"
                );
            } else {
                println!("WARNING: MAIL_SENDTYPE set to 'client' but SMTP client not configured.");
                println!(
                    "         Set SMTP_SERVER, SMTP_USERNAME, SMTP_PASSWORD, and SMTP_FROM to enable."
                );
            }
        }
        MailSendType::Direct => {
            if smtp_direct_configured {
                println!(
                    "INFO: Email notifications enabled via direct SMTP (MAIL_SENDTYPE=direct)"
                );
                println!(
                    "      Make sure your domain has proper SPF/DKIM/DMARC records configured."
                );
            } else {
                println!("WARNING: MAIL_SENDTYPE set to 'direct' but direct SMTP not configured.");
                println!("         Set SMTP_FROM to enable direct SMTP sending.");
            }
        }
        MailSendType::Invalid(other) => {
            println!(
                "WARNING: Invalid MAIL_SENDTYPE value '{}'. Use 'client' or 'direct'.",
                other
            );
            if !smtp_client_configured && !smtp_direct_configured {
                println!("         Email notifications disabled (no email method configured).");
            }
        }
        MailSendType::Auto => {
            // No MAIL_SENDTYPE set, auto-detect
            if smtp_client_configured {
                println!("INFO: Email notifications enabled via SMTP client (auto-detected)");
            } else if smtp_direct_configured {
                println!("INFO: Email notifications enabled via direct SMTP (auto-detected)");
                println!(
                    "      Make sure your domain has proper SPF/DKIM/DMARC records configured."
                );
            } else {
                println!("WARNING: Email notifications disabled (no email method configured).");
                println!(
                    "         Set SMTP_SERVER, SMTP_USERNAME, SMTP_PASSWORD, and SMTP_FROM for SMTP client,"
                );
                println!(
                    "         or set SMTP_FROM for direct SMTP, or use MAIL_SENDTYPE to specify a method."
                );
            }
        }
    }

    println!(
        "INFO: Starting Party Hub server on http://127.0.0.1:{}",
        config.port
    );
    match config.env_mode.as_deref() {
        Some(val) => println!("INFO: Running in {val} mode."),
        None => println!(
            "WARNING: No ENV found in environment. Defaulting to production mode. FOR SECURITY REASONS COOKIES WILL NOT WORK WITHOUT HTTPS."
        ),
    }

    let server_config = config.clone();
    let mcp_service = config
        .mcp_enabled
        .then(|| mcp::http_service(config.clone()));

    HttpServer::new(move || {
        let app = App::new()
            .app_data(web::Data::new(pool.clone()))
            .app_data(web::Data::new(server_config.clone()))
            .wrap(middleware::from_fn(mcp::require_author))
            .service(serve_service_worker)
            .service(serve_manifest)
            .service(serve_favicon)
            .service(serve_static)
            .service(admin::subroutes())
            .service(auth::subroutes())
            .service(
                web::scope("/api")
                    .service(guest::subroutes())
                    .service(notification::subroutes())
                    .service(party::subroutes())
                    .service(invitation::subroutes()),
            )
            .service(party::home)
            .service(party::dashboard)
            .service(invitation::register);

        if let Some(mcp_service) = &mcp_service {
            app.route("/mcp/health", web::get().to(mcp::health))
                .service(mcp_service.clone().scope_with_path("/mcp"))
                .service(invitation::invitation_page)
        } else {
            app.service(invitation::invitation_page)
        }
    })
    .bind(("0.0.0.0", config.port))?
    .run()
    .await
}
