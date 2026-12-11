use crate::auth::is_authenticated_as_author;
use crate::config::AppConfig;
use crate::db::{InvitationTheme, Party};
use crate::detect_language;
use crate::notification::EmailNotification;
use actix_web::{HttpRequest, HttpResponse, Responder, Scope, delete, get, post, put, web};
use r2d2::Pool;
use r2d2_sqlite::SqliteConnectionManager;
use serde::Deserialize;
use serde_json::json;
use std::fs;
use uuid::Uuid;

#[derive(Deserialize)]
struct PartyPath {
    party_id: String,
}

#[derive(Deserialize)]
struct PartyGuestPath {
    party_id: String,
    guest_id: String,
}

#[get("/")]
pub async fn home(req: actix_web::HttpRequest, config: web::Data<AppConfig>) -> impl Responder {
    // Detect language from Accept-Language header
    let language = detect_language(&req);

    let filename = match language.as_str() {
        "de" => config.page_path("de/index_de.html"),
        _ => config.page_path("en/index_en.html"), // Default to English
    };

    let html_content =
        fs::read_to_string(filename).unwrap_or_else(|_| "<h1>404: File Not Found</h1>".to_string());
    HttpResponse::Ok()
        .content_type("text/html")
        .body(html_content)
}

#[get("/dashboard")]
pub async fn dashboard(
    req: actix_web::HttpRequest,
    db: web::Data<Pool<SqliteConnectionManager>>,
    config: web::Data<AppConfig>,
) -> impl Responder {
    // Check if user is authenticated
    if is_authenticated_as_author(&req, &db).is_none() {
        // Redirect to auth page if not authenticated
        return HttpResponse::Found()
            .append_header(("Location", "/auth"))
            .finish();
    }

    // Detect language from Accept-Language header
    let language = detect_language(&req);

    let filename = match language.as_str() {
        "de" => config.page_path("de/manage_de.html"),
        _ => config.page_path("en/manage_en.html"), // Default to English
    };

    let html_content =
        fs::read_to_string(filename).unwrap_or_else(|_| "<h1>404: File Not Found</h1>".to_string());
    HttpResponse::Ok()
        .content_type("text/html")
        .body(html_content)
}

#[get("")]
async fn get_parties(
    req: actix_web::HttpRequest,
    db: web::Data<Pool<SqliteConnectionManager>>,
) -> impl Responder {
    // Check if user is authenticated
    let author_id = match is_authenticated_as_author(&req, &db) {
        Some(id) => id,
        None => {
            return HttpResponse::Unauthorized().json(json!({
                "error": "Authentication required"
            }));
        }
    };

    let conn = match db.get() {
        Ok(conn) => conn,
        Err(_) => {
            return HttpResponse::InternalServerError().json(json!({
                "error": "Database connection failed"
            }));
        }
    };

    // Get all parties for this author
    let parties_result = conn
        .prepare("SELECT id, name, author, invitation_blocks, date, duration, location, respond_until, frozen, public, max_guests, has_rsvp_block, theme FROM parties WHERE author = ?1")
        .and_then(|mut stmt| {
            let party_iter = stmt.query_map([&author_id], Party::from_row)?;

            let mut parties = Vec::new();
            for party_result in party_iter {
                if let Ok(party) = party_result {
                    parties.push(party.to_summary_json());
                }
            }
            Ok(parties)
        });

    match parties_result {
        Ok(parties) => HttpResponse::Ok().json(parties),
        Err(e) => {
            eprintln!("Database error: {}", e);
            HttpResponse::InternalServerError().json(json!({
                "error": "Failed to fetch parties"
            }))
        }
    }
}

#[post("")]
async fn create_party(
    pool: web::Data<r2d2::Pool<SqliteConnectionManager>>,
    req: HttpRequest,
) -> impl Responder {
    // Check authentication
    if let Some(author_id) = is_authenticated_as_author(&req, &pool) {
        let conn = pool.get().unwrap();

        // Create new party ID
        let party_id = Uuid::new_v4().to_string();

        // Create empty party with default values
        let default_name = "New Party";
        let default_invitation_blocks = "[]";
        let default_date = "";
        let default_duration = 1.0;
        let default_location = "";
        let default_respond_until = "";
        let default_frozen = false;
        let default_public = false;
        let default_max_guests = 0;
        let default_has_rsvp_block = false;

        let result = conn
            .prepare(
                "INSERT INTO parties (id, name, invitation_blocks, author, date, duration, location, respond_until, frozen, public, max_guests, has_rsvp_block) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            )
            .and_then(|mut stmt| {
                stmt.execute(rusqlite::params![
                    &party_id,
                    default_name,
                    default_invitation_blocks,
                    &author_id,
                    default_date,
                    default_duration,
                    default_location,
                    default_respond_until,
                    default_frozen,
                    default_public,
                    default_max_guests,
                    default_has_rsvp_block,
                ])
            });

        match result {
            Ok(_) => HttpResponse::Ok().json(json!({
                "status": "success",
                "message": "Party created successfully",
                "party_id": party_id
            })),
            Err(e) => {
                eprintln!("Database error creating party: {}", e);
                HttpResponse::InternalServerError().json(json!({
                    "error": "Failed to create party"
                }))
            }
        }
    } else {
        HttpResponse::Unauthorized().json(json!({
            "error": "Authentication required"
        }))
    }
}

#[get("/{party_id}")]
async fn get_party_details(
    path: web::Path<PartyPath>,
    req: actix_web::HttpRequest,
    db: web::Data<Pool<SqliteConnectionManager>>,
) -> impl Responder {
    let party_id = path.into_inner().party_id;

    // Check if user is authenticated
    let author_id = match is_authenticated_as_author(&req, &db) {
        Some(id) => id,
        None => {
            return HttpResponse::Unauthorized().json(json!({
                "error": "Authentication required"
            }));
        }
    };

    let conn = match db.get() {
        Ok(conn) => conn,
        Err(_) => {
            return HttpResponse::InternalServerError().json(json!({
                "error": "Database connection failed"
            }));
        }
    };

    // Get party details, ensuring it belongs to the authenticated author
    let party = match conn
        .prepare(
            "SELECT id, name, author, invitation_blocks, date, duration, location, respond_until, frozen, public, max_guests, has_rsvp_block, theme FROM parties WHERE id = ?1 AND author = ?2",
        )
        .and_then(|mut stmt| stmt.query_row([&party_id, &author_id], Party::from_row))
    {
        Ok(party) => party,
        Err(_) => {
            return HttpResponse::NotFound().json(json!({
                "error": "Party not found or access denied"
            }));
        }
    };

    // Parse invitation blocks JSON
    let invitation_blocks = party.get_invitation_blocks_json();

    // Get all guests for this party
    let guests_result = conn.prepare("SELECT g.id, g.salutation, g.first, g.last, i.organizer, i.id, g.selfcreated FROM guests g INNER JOIN invitations i ON g.id = i.guest_id WHERE i.party_id = ?1")
        .and_then(|mut stmt| {
            let guest_iter = stmt.query_map([&party_id], |row| {
                let guest_id: String = row.get(0)?;
                let salutation: String = row.get(1)?;
                let first: String = row.get(2)?;
                let last: String = row.get(3)?;
                let organizer: bool = row.get(4)?;
                let invitation_id: String = row.get(5)?;
                let selfcreated: bool = row.get(6)?;
                Ok(json!({
                    "id": guest_id,
                    "salutation": salutation,
                    "first": first,
                    "last": last,
                    "name": format!("{} {}", first, last).trim(),
                    "organizer": organizer,
                    "invitation_id": invitation_id,
                    "selfcreated": selfcreated
                }))
            })?;

            let mut guests = Vec::new();
            for guest_result in guest_iter {
                if let Ok(guest) = guest_result {
                    guests.push(guest);
                }
            }
            Ok(guests)
        });

    let guests = guests_result.unwrap_or_else(|_| Vec::new());

    let response = json!({
        "id": party.id,
        "name": party.name,
        "date": party.date,
        "duration": party.duration,
        "location": party.location,
        "respond_until": party.respond_until,
        "frozen": party.frozen,
        "public": party.public,
        "max_guests": party.max_guests,
        "has_rsvp_block": party.has_rsvp_block,
        "theme": party.get_theme_json(),
        "invitation_blocks": invitation_blocks,
        "guests": guests
    });

    HttpResponse::Ok().json(response)
}

#[derive(serde::Serialize)]
struct PartyResponse {
    invitation_id: String,
    guest_id: String,
    party_id: String,
    salutation: String,
    first: String,
    last: String,
    organizer: bool,
    answers: serde_json::Value,
}

#[get("/{party_id}/responses")]
async fn get_party_responses(
    path: web::Path<PartyPath>,
    pool: web::Data<Pool<SqliteConnectionManager>>,
    req: HttpRequest,
) -> impl Responder {
    let party_id = path.into_inner().party_id;
    let author_id = match is_authenticated_as_author(&req, &pool) {
        Some(id) => id,
        None => {
            return HttpResponse::Unauthorized().json(json!({"error": "Authentication required"}));
        }
    };

    match verify_party_ownership(&pool, &party_id, &author_id) {
        Ok(true) => {}
        Ok(false) => {
            return HttpResponse::Forbidden()
                .json(json!({"error": "Party not found or access denied"}));
        }
        Err(_) => {
            return HttpResponse::InternalServerError().json(json!({"error": "Database error"}));
        }
    }

    let conn = match pool.get() {
        Ok(conn) => conn,
        Err(_) => {
            return HttpResponse::InternalServerError()
                .json(json!({"error": "Database connection failed"}));
        }
    };

    let responses = conn
        .prepare(
            "SELECT i.id, i.guest_id, i.party_id, g.salutation, g.first, g.last,
                    i.organizer, i.invitation_block_answers
             FROM invitations i
             JOIN guests g ON g.id = i.guest_id
             WHERE i.party_id = ?1",
        )
        .and_then(|mut stmt| {
            stmt.query_map([&party_id], |row| {
                let answers: String = row.get(7)?;
                Ok(PartyResponse {
                    invitation_id: row.get(0)?,
                    guest_id: row.get(1)?,
                    party_id: row.get(2)?,
                    salutation: row.get(3)?,
                    first: row.get(4)?,
                    last: row.get(5)?,
                    organizer: row.get(6)?,
                    answers: serde_json::from_str(&answers).unwrap_or_else(|_| json!({})),
                })
            })?
            .collect::<Result<Vec<_>, _>>()
        });

    match responses {
        Ok(responses) => HttpResponse::Ok().json(responses),
        Err(_) => HttpResponse::InternalServerError()
            .json(json!({"error": "Failed to fetch party responses"})),
    }
}

#[derive(Deserialize)]
struct SavePartyForm {
    name: String,
    invitation_blocks: Option<String>,
    date: Option<String>,
    duration: Option<f64>,
    location: Option<String>,
    respond_until: Option<String>,
    frozen: Option<bool>,
    public: Option<bool>,
    max_guests: Option<i64>,
    theme: Option<InvitationTheme>,
    changelog: Option<String>,
}

#[put("/{party_id}")]
async fn update_party(
    path: web::Path<PartyPath>,
    form: web::Json<SavePartyForm>,
    pool: web::Data<r2d2::Pool<SqliteConnectionManager>>,
    config: web::Data<AppConfig>,
    req: HttpRequest,
) -> impl Responder {
    let party_id = path.into_inner().party_id;

    // Check authentication
    if let Some(author_id) = is_authenticated_as_author(&req, &pool) {
        // Verify party ownership
        match verify_party_ownership(&pool, &party_id, &author_id) {
            Ok(true) => {
                let conn = pool.get().unwrap();
                let invitation_blocks = form.invitation_blocks.as_deref().unwrap_or("[]");
                let date = form.date.as_deref().unwrap_or("");
                let duration = form.duration.unwrap_or(0.0);
                let location = form.location.as_deref().unwrap_or("");
                let respond_until = form.respond_until.as_deref().unwrap_or("");
                let frozen = form.frozen.unwrap_or(false);
                let public = form.public.unwrap_or(false);
                let max_guests = form.max_guests.unwrap_or(0);
                let theme = match &form.theme {
                    Some(theme) if !theme.is_valid() => {
                        return HttpResponse::BadRequest().json(json!({
                            "error": "Invalid invitation theme"
                        }));
                    }
                    Some(theme) => Some(serde_json::to_string(theme).unwrap()),
                    None => None,
                };

                // Validate attendance blocks: parse the JSON and count attendance blocks
                let has_rsvp_block =
                    match serde_json::from_str::<Vec<serde_json::Value>>(invitation_blocks) {
                        Ok(blocks) => {
                            let attendance_count = blocks
                                .iter()
                                .filter(|block| {
                                    block
                                        .get("template")
                                        .and_then(|t| t.as_str())
                                        .map(|t| t == "attendance")
                                        .unwrap_or(false)
                                })
                                .count();

                            if attendance_count > 1 {
                                return HttpResponse::BadRequest().json(json!({
                                    "error": "Only one attendance block is allowed per party"
                                }));
                            }

                            attendance_count == 1
                        }
                        Err(_) => {
                            return HttpResponse::BadRequest().json(json!({
                                "error": "Invalid invitation_blocks JSON"
                            }));
                        }
                    };

                let result = conn
                    .prepare("UPDATE parties SET name = ?1, invitation_blocks = ?2, date = ?3, duration = ?4, location = ?5, respond_until = ?6, frozen = ?7, public = ?8, max_guests = ?9, has_rsvp_block = ?10, theme = COALESCE(?11, theme) WHERE id = ?12 AND author = ?13")
                    .and_then(|mut stmt| stmt.execute(rusqlite::params![&form.name, invitation_blocks, date, duration, location, respond_until, frozen, public, max_guests, has_rsvp_block, theme, &party_id, &author_id]));

                match result {
                    Ok(rows_affected) => {
                        if rows_affected > 0 {
                            // If changelog is provided, send notifications to all guests
                            if let Some(changelog) = &form.changelog {
                                let changelog_trimmed = changelog.trim();
                                if !changelog_trimmed.is_empty() {
                                    // Truncate to 2000 characters if needed
                                    let changelog_limited = if changelog_trimmed.len() > 2000 {
                                        &changelog_trimmed[..2000]
                                    } else {
                                        changelog_trimmed
                                    };

                                    // Get all guest IDs and invitation IDs for this party
                                    let guest_invitation_map: std::collections::HashMap<String, String> = conn
                                        .prepare("SELECT guest_id, id FROM invitations WHERE party_id = ?1")
                                        .and_then(|mut stmt| {
                                            let map = stmt.query_map([&party_id], |row| {
                                                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                                            })?
                                            .filter_map(|r| r.ok())
                                            .collect();
                                            Ok(map)
                                        })
                                        .unwrap_or_default();

                                    // Send push notifications
                                    if !guest_invitation_map.is_empty() {
                                        let notification_content = format!(
                                            "Update regarding {}: {}",
                                            form.name, changelog_limited
                                        );

                                        // Send push notifications
                                        let _ = crate::notification::send_push(
                                            pool.clone(),
                                            config.as_ref(),
                                            notification_content.clone(),
                                            guest_invitation_map.clone(),
                                        )
                                        .await;

                                        // Send emails individually with correct invitation links
                                        let inviter_name = get_party_author_name(&conn, &party_id);

                                        for (guest_id, invitation_id) in guest_invitation_map {
                                            let _ = crate::notification::send_emails(
                                                pool.clone(),
                                                config.as_ref(),
                                                EmailNotification::Update {
                                                    party_name: form.name.clone(),
                                                    inviter_name: inviter_name.clone(),
                                                    update: changelog_limited.to_string(),
                                                    invitation_url: format!(
                                                        "{}/{}",
                                                        config.base_url.trim_end_matches('/'),
                                                        invitation_id
                                                    ),
                                                },
                                                vec![guest_id],
                                            )
                                            .await;
                                        }
                                    }
                                }
                            }

                            HttpResponse::Ok().json(json!({
                                "status": "success",
                                "message": "Party updated successfully"
                            }))
                        } else {
                            HttpResponse::NotFound().json(json!({
                                "error": "Party not found"
                            }))
                        }
                    }
                    Err(e) => {
                        eprintln!("Database error updating party: {}", e);
                        HttpResponse::InternalServerError().json(json!({
                            "error": "Failed to update party"
                        }))
                    }
                }
            }
            Ok(false) => HttpResponse::Forbidden().json(json!({
                "error": "Party not found or access denied"
            })),
            Err(_) => HttpResponse::InternalServerError().json(json!({
                "error": "Database error"
            })),
        }
    } else {
        HttpResponse::Unauthorized().json(json!({
            "error": "Authentication required"
        }))
    }
}

#[delete("/{party_id}")]
async fn delete_party(
    path: web::Path<PartyPath>,
    pool: web::Data<r2d2::Pool<SqliteConnectionManager>>,
    req: HttpRequest,
) -> impl Responder {
    let party_id = path.into_inner().party_id;

    // Check authentication
    if let Some(author_id) = is_authenticated_as_author(&req, &pool) {
        // Verify party ownership
        match verify_party_ownership(&pool, &party_id, &author_id) {
            Ok(true) => {
                let conn = pool.get().unwrap();

                // Start a transaction to delete party and related invitations
                let tx = conn.unchecked_transaction().unwrap();

                // Delete all invitations for this party first
                let delete_invitations_result = tx
                    .prepare("DELETE FROM invitations WHERE party_id = ?1")
                    .and_then(|mut stmt| stmt.execute([&party_id]));

                let delete_assignments_result = tx
                    .prepare("DELETE FROM secret_santa_assignments WHERE party_id = ?1")
                    .and_then(|mut stmt| stmt.execute([&party_id]));

                // Delete the party
                let delete_party_result = tx
                    .prepare("DELETE FROM parties WHERE id = ?1 AND author = ?2")
                    .and_then(|mut stmt| stmt.execute([&party_id, &author_id]));

                match (
                    delete_invitations_result,
                    delete_assignments_result,
                    delete_party_result,
                ) {
                    (Ok(_), Ok(_), Ok(rows_affected)) => {
                        if rows_affected > 0 {
                            tx.commit().unwrap();
                            HttpResponse::Ok().json(json!({
                                "status": "success",
                                "message": "Party deleted successfully"
                            }))
                        } else {
                            tx.rollback().unwrap();
                            HttpResponse::NotFound().json(json!({
                                "error": "Party not found"
                            }))
                        }
                    }
                    _ => {
                        tx.rollback().unwrap();
                        HttpResponse::InternalServerError().json(json!({
                            "error": "Failed to delete party"
                        }))
                    }
                }
            }
            Ok(false) => HttpResponse::Forbidden().json(json!({
                "error": "Party not found or access denied"
            })),
            Err(_) => HttpResponse::InternalServerError().json(json!({
                "error": "Database error"
            })),
        }
    } else {
        HttpResponse::Unauthorized().json(json!({
            "error": "Authentication required"
        }))
    }
}

fn verify_party_ownership(
    pool: &r2d2::Pool<r2d2_sqlite::SqliteConnectionManager>,
    party_id: &str,
    author_id: &str,
) -> Result<bool, rusqlite::Error> {
    let conn = pool.get().unwrap();
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM parties WHERE id = ?1 AND author = ?2",
        [party_id, author_id],
        |row| row.get(0),
    )?;
    Ok(count > 0)
}

fn get_party_author_name(conn: &rusqlite::Connection, party_id: &str) -> String {
    conn.query_row(
        "SELECT a.name FROM authors a JOIN parties p ON p.author = a.id WHERE p.id = ?1",
        [party_id],
        |row| row.get(0),
    )
    .unwrap_or_else(|_| "The host".to_string())
}

#[post("/{party_id}/guests/{guest_id}")]
async fn add_guest_to_party(
    path: web::Path<PartyGuestPath>,
    pool: web::Data<r2d2::Pool<SqliteConnectionManager>>,
    config: web::Data<AppConfig>,
    req: HttpRequest,
) -> impl Responder {
    let path = path.into_inner();
    let party_id = path.party_id;
    let guest_id = path.guest_id;

    // Check authentication
    if let Some(author_id) = is_authenticated_as_author(&req, &pool) {
        // Verify party ownership
        match verify_party_ownership(&pool, &party_id, &author_id) {
            Ok(true) => {
                let conn = pool.get().unwrap();
                // Check if guest exists and belongs to the author
                let guest_exists: Result<bool, _> = conn.query_row(
                    "SELECT COUNT(*) FROM guests WHERE id = ?1 AND author = ?2",
                    [&guest_id, &author_id],
                    |row| {
                        let count: i64 = row.get(0)?;
                        Ok(count > 0)
                    },
                );

                match guest_exists {
                    Ok(true) => {
                        // Check if invitation already exists
                        let invitation_exists: Result<bool, _> = conn.query_row(
                            "SELECT COUNT(*) FROM invitations WHERE guest_id = ?1 AND party_id = ?2",
                            [&guest_id, &party_id],
                            |row| {
                                let count: i64 = row.get(0)?;
                                Ok(count > 0)
                            }
                        );

                        match invitation_exists {
                            Ok(false) => {
                                // Create new invitation
                                let invitation_id = Uuid::new_v4().to_string();
                                let result = conn
                                    .prepare("INSERT INTO invitations (id, guest_id, party_id, invitation_block_answers, organizer) VALUES (?1, ?2, ?3, '{}', 0)")
                                    .and_then(|mut stmt| stmt.execute([&invitation_id, &guest_id, &party_id]));

                                match result {
                                    Ok(_) => {
                                        // Get party name for notification
                                        let party_name: String = conn
                                            .prepare("SELECT name FROM parties WHERE id = ?1")
                                            .and_then(|mut stmt| {
                                                stmt.query_row([&party_id], |row| row.get(0))
                                            })
                                            .unwrap_or_else(|_| "a party".to_string());

                                        // Send push notification to the guest
                                        let mut guest_invitation_map =
                                            std::collections::HashMap::new();
                                        guest_invitation_map
                                            .insert(guest_id.clone(), invitation_id.clone());

                                        let notification_content =
                                            format!("You've been invited to {}!", party_name);
                                        let _ = crate::notification::send_push(
                                            pool.clone(),
                                            config.as_ref(),
                                            notification_content.clone(),
                                            guest_invitation_map,
                                        )
                                        .await;

                                        // Send email notification
                                        let _ = crate::notification::send_emails(
                                            pool.clone(),
                                            config.as_ref(),
                                            EmailNotification::Invitation {
                                                party_name,
                                                inviter_name: get_party_author_name(
                                                    &conn, &party_id,
                                                ),
                                                invitation_url: format!(
                                                    "{}/{}",
                                                    config.base_url.trim_end_matches('/'),
                                                    invitation_id
                                                ),
                                            },
                                            vec![guest_id.clone()],
                                        )
                                        .await;

                                        HttpResponse::Ok().json(json!({"status": "success", "message": "Guest added to party"}))
                                    }
                                    Err(_) => HttpResponse::InternalServerError()
                                        .json(json!({"error": "Failed to add guest to party"})),
                                }
                            }
                            Ok(true) => HttpResponse::Conflict()
                                .json(json!({"error": "Guest is already invited to this party"})),
                            Err(_) => HttpResponse::InternalServerError()
                                .json(json!({"error": "Database error"})),
                        }
                    }
                    Ok(false) => HttpResponse::NotFound()
                        .json(json!({"error": "Guest not found or does not belong to you"})),
                    Err(_) => {
                        HttpResponse::InternalServerError().json(json!({"error": "Database error"}))
                    }
                }
            }
            Ok(false) => {
                HttpResponse::Forbidden().json(json!({"error": "Party not found or access denied"}))
            }
            Err(_) => HttpResponse::InternalServerError().json(json!({"error": "Database error"})),
        }
    } else {
        HttpResponse::Unauthorized().json(json!({"error": "Authentication required"}))
    }
}

#[delete("/{party_id}/guests/{guest_id}")]
async fn remove_guest_from_party(
    path: web::Path<PartyGuestPath>,
    pool: web::Data<r2d2::Pool<SqliteConnectionManager>>,
    req: HttpRequest,
) -> impl Responder {
    let path = path.into_inner();
    let party_id = path.party_id;
    let guest_id = path.guest_id;

    // Check authentication
    if let Some(author_id) = is_authenticated_as_author(&req, &pool) {
        // Verify party ownership
        match verify_party_ownership(&pool, &party_id, &author_id) {
            Ok(true) => {
                let conn = pool.get().unwrap();
                let tx = conn.unchecked_transaction().unwrap();
                let result = tx
                    .prepare("DELETE FROM invitations WHERE guest_id = ?1 AND party_id = ?2")
                    .and_then(|mut stmt| stmt.execute([&guest_id, &party_id]));
                let assignment_result = tx
                    .prepare("DELETE FROM secret_santa_assignments WHERE party_id = ?1 AND (giver_id = ?2 OR receiver_id = ?2)")
                    .and_then(|mut stmt| stmt.execute([&party_id, &guest_id]));

                match (result, assignment_result) {
                    (Ok(rows_affected), Ok(_)) => {
                        if rows_affected > 0 {
                            tx.commit().unwrap();
                            HttpResponse::Ok().json(
                                json!({"status": "success", "message": "Guest removed from party"}),
                            )
                        } else {
                            tx.rollback().unwrap();
                            HttpResponse::NotFound()
                                .json(json!({"error": "Guest invitation not found"}))
                        }
                    }
                    _ => {
                        tx.rollback().unwrap();
                        HttpResponse::InternalServerError()
                            .json(json!({"error": "Failed to remove guest from party"}))
                    }
                }
            }
            Ok(false) => {
                HttpResponse::Forbidden().json(json!({"error": "Party not found or access denied"}))
            }
            Err(_) => HttpResponse::InternalServerError().json(json!({"error": "Database error"})),
        }
    } else {
        HttpResponse::Unauthorized().json(json!({"error": "Authentication required"}))
    }
}

#[put("/{party_id}/guests/{guest_id}/organizer")]
async fn promote_guest_to_organizer(
    path: web::Path<PartyGuestPath>,
    pool: web::Data<r2d2::Pool<SqliteConnectionManager>>,
    req: HttpRequest,
) -> impl Responder {
    let path = path.into_inner();
    let party_id = path.party_id;
    let guest_id = path.guest_id;

    // Check authentication
    if let Some(author_id) = is_authenticated_as_author(&req, &pool) {
        // Verify party ownership
        match verify_party_ownership(&pool, &party_id, &author_id) {
            Ok(true) => {
                let conn = pool.get().unwrap();
                // Update invitation to set organizer = true
                let result = conn
                    .prepare("UPDATE invitations SET organizer = 1 WHERE guest_id = ?1 AND party_id = ?2")
                    .and_then(|mut stmt| stmt.execute([&guest_id, &party_id]));

                match result {
                    Ok(rows_affected) => {
                        if rows_affected > 0 {
                            HttpResponse::Ok().json(json!({"status": "success", "message": "Guest promoted to organizer"}))
                        } else {
                            HttpResponse::NotFound()
                                .json(json!({"error": "Guest invitation not found"}))
                        }
                    }
                    Err(_) => HttpResponse::InternalServerError()
                        .json(json!({"error": "Failed to promote guest"})),
                }
            }
            Ok(false) => {
                HttpResponse::Forbidden().json(json!({"error": "Party not found or access denied"}))
            }
            Err(_) => HttpResponse::InternalServerError().json(json!({"error": "Database error"})),
        }
    } else {
        HttpResponse::Unauthorized().json(json!({"error": "Authentication required"}))
    }
}

#[delete("/{party_id}/guests/{guest_id}/organizer")]
async fn demote_organizer_to_guest(
    path: web::Path<PartyGuestPath>,
    pool: web::Data<r2d2::Pool<SqliteConnectionManager>>,
    req: HttpRequest,
) -> impl Responder {
    let path = path.into_inner();
    let party_id = path.party_id;
    let guest_id = path.guest_id;

    // Check authentication
    if let Some(author_id) = is_authenticated_as_author(&req, &pool) {
        // Verify party ownership
        match verify_party_ownership(&pool, &party_id, &author_id) {
            Ok(true) => {
                let conn = pool.get().unwrap();
                // Update invitation to set organizer = false
                let result = conn
                    .prepare("UPDATE invitations SET organizer = 0 WHERE guest_id = ?1 AND party_id = ?2")
                    .and_then(|mut stmt| stmt.execute([&guest_id, &party_id]));

                match result {
                    Ok(rows_affected) => {
                        if rows_affected > 0 {
                            HttpResponse::Ok().json(json!({"status": "success", "message": "Organizer demoted to guest"}))
                        } else {
                            HttpResponse::NotFound()
                                .json(json!({"error": "Guest invitation not found"}))
                        }
                    }
                    Err(_) => HttpResponse::InternalServerError()
                        .json(json!({"error": "Failed to demote organizer"})),
                }
            }
            Ok(false) => {
                HttpResponse::Forbidden().json(json!({"error": "Party not found or access denied"}))
            }
            Err(_) => HttpResponse::InternalServerError().json(json!({"error": "Database error"})),
        }
    } else {
        HttpResponse::Unauthorized().json(json!({"error": "Authentication required"}))
    }
}

#[get("/{party_id}/secret-santa")]
async fn get_secret_santa_assignments(
    path: web::Path<PartyPath>,
    pool: web::Data<Pool<SqliteConnectionManager>>,
    req: HttpRequest,
) -> impl Responder {
    let party_id = path.into_inner().party_id;
    let author_id = match is_authenticated_as_author(&req, &pool) {
        Some(id) => id,
        None => {
            return HttpResponse::Unauthorized().json(json!({"error": "Authentication required"}));
        }
    };
    match verify_party_ownership(&pool, &party_id, &author_id) {
        Ok(true) => {
            let conn = pool.get().unwrap();
            let result = conn.prepare(
                "SELECT giver.id, giver.first, giver.last, a.receiver_id, receiver.first, receiver.last,
                        NOT EXISTS (
                            SELECT 1 FROM secret_santa_exclusions e
                            WHERE e.party_id = i.party_id AND e.guest_id = giver.id
                        )
                 FROM invitations i
                 JOIN guests giver ON giver.id = i.guest_id
                 LEFT JOIN secret_santa_assignments a ON a.party_id = i.party_id AND a.giver_id = giver.id
                 LEFT JOIN guests receiver ON receiver.id = a.receiver_id
                 WHERE i.party_id = ?1 ORDER BY giver.last, giver.first"
            ).and_then(|mut stmt| {
                let rows = stmt.query_map([&party_id], |row| Ok(json!({
                    "giver_id": row.get::<_, String>(0)?,
                    "giver_name": format!("{} {}", row.get::<_, String>(1)?, row.get::<_, String>(2)?).trim().to_string(),
                    "receiver_id": row.get::<_, Option<String>>(3)?,
                    "receiver_name": row.get::<_, Option<String>>(4)?.unwrap_or_default() + " " + &row.get::<_, Option<String>>(5)?.unwrap_or_default(),
                    "participating": row.get::<_, bool>(6)?
                })))?.filter_map(|row| row.ok()).collect::<Vec<_>>();
                Ok(rows)
            });
            match result {
                Ok(assignments) => HttpResponse::Ok().json(assignments),
                Err(_) => HttpResponse::InternalServerError()
                    .json(json!({"error": "Failed to fetch assignments"})),
            }
        }
        Ok(false) => {
            HttpResponse::Forbidden().json(json!({"error": "Party not found or access denied"}))
        }
        Err(_) => HttpResponse::InternalServerError().json(json!({"error": "Database error"})),
    }
}

#[post("/{party_id}/secret-santa/shuffle")]
async fn shuffle_secret_santa(
    path: web::Path<PartyPath>,
    pool: web::Data<Pool<SqliteConnectionManager>>,
    req: HttpRequest,
) -> impl Responder {
    let party_id = path.into_inner().party_id;
    let author_id = match is_authenticated_as_author(&req, &pool) {
        Some(id) => id,
        None => {
            return HttpResponse::Unauthorized().json(json!({"error": "Authentication required"}));
        }
    };
    if !matches!(
        verify_party_ownership(&pool, &party_id, &author_id),
        Ok(true)
    ) {
        return HttpResponse::Forbidden()
            .json(json!({"error": "Party not found or access denied"}));
    }
    let conn = pool.get().unwrap();
    let guests = conn
        .prepare(
            "SELECT i.guest_id FROM invitations i
             LEFT JOIN secret_santa_exclusions e
                ON e.party_id = i.party_id AND e.guest_id = i.guest_id
             WHERE i.party_id = ?1 AND e.guest_id IS NULL
             ORDER BY random()",
        )
        .and_then(|mut stmt| {
            stmt.query_map([&party_id], |row| row.get::<_, String>(0))
                .map(|rows| rows.filter_map(|row| row.ok()).collect::<Vec<_>>())
        });
    let guests = match guests {
        Ok(guests) if guests.len() >= 2 => guests,
        Ok(_) => {
            return HttpResponse::BadRequest()
                .json(json!({"error": "At least two guests are required"}));
        }
        Err(_) => {
            return HttpResponse::InternalServerError()
                .json(json!({"error": "Failed to fetch guests"}));
        }
    };
    let tx = conn.unchecked_transaction().unwrap();
    if tx
        .execute(
            "DELETE FROM secret_santa_assignments WHERE party_id = ?1",
            [&party_id],
        )
        .is_err()
    {
        return HttpResponse::InternalServerError()
            .json(json!({"error": "Failed to clear assignments"}));
    }
    for (index, giver_id) in guests.iter().enumerate() {
        let receiver_id = &guests[(index + 1) % guests.len()];
        if tx.execute(
            "INSERT INTO secret_santa_assignments (party_id, giver_id, receiver_id) VALUES (?1, ?2, ?3)",
            rusqlite::params![&party_id, giver_id, receiver_id]
        ).is_err() {
            return HttpResponse::InternalServerError().json(json!({"error": "Failed to create assignments"}));
        }
    }
    tx.commit().unwrap();
    HttpResponse::Ok().json(json!({"status": "success", "count": guests.len()}))
}

#[derive(Deserialize)]
struct SecretSantaParticipationForm {
    participating: bool,
}

#[put("/{party_id}/secret-santa/participation/{guest_id}")]
async fn update_secret_santa_participation(
    path: web::Path<PartyGuestPath>,
    form: web::Json<SecretSantaParticipationForm>,
    pool: web::Data<Pool<SqliteConnectionManager>>,
    req: HttpRequest,
) -> impl Responder {
    let path = path.into_inner();
    let author_id = match is_authenticated_as_author(&req, &pool) {
        Some(id) => id,
        None => {
            return HttpResponse::Unauthorized().json(json!({"error": "Authentication required"}));
        }
    };
    if !matches!(
        verify_party_ownership(&pool, &path.party_id, &author_id),
        Ok(true)
    ) {
        return HttpResponse::Forbidden()
            .json(json!({"error": "Party not found or access denied"}));
    }

    let conn = pool.get().unwrap();
    let is_party_guest = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM invitations WHERE party_id = ?1 AND guest_id = ?2)",
            rusqlite::params![&path.party_id, &path.guest_id],
            |row| row.get::<_, bool>(0),
        )
        .unwrap_or(false);
    if !is_party_guest {
        return HttpResponse::BadRequest()
            .json(json!({"error": "Guest must belong to this party"}));
    }

    let tx = conn.unchecked_transaction().unwrap();
    let update_result = if form.participating {
        tx.execute(
            "DELETE FROM secret_santa_exclusions WHERE party_id = ?1 AND guest_id = ?2",
            rusqlite::params![&path.party_id, &path.guest_id],
        )
    } else {
        tx.execute(
            "INSERT INTO secret_santa_exclusions (party_id, guest_id) VALUES (?1, ?2)
             ON CONFLICT(party_id, guest_id) DO NOTHING",
            rusqlite::params![&path.party_id, &path.guest_id],
        )
    };
    if update_result.is_err()
        || tx
            .execute(
                "DELETE FROM secret_santa_assignments WHERE party_id = ?1",
                [&path.party_id],
            )
            .is_err()
    {
        return HttpResponse::InternalServerError()
            .json(json!({"error": "Failed to update participation"}));
    }
    if tx.commit().is_err() {
        return HttpResponse::InternalServerError()
            .json(json!({"error": "Failed to update participation"}));
    }
    HttpResponse::Ok().json(json!({
        "status": "success",
        "participating": form.participating
    }))
}

#[derive(Deserialize)]
struct SecretSantaAssignmentForm {
    giver_id: String,
    receiver_id: String,
}

#[put("/{party_id}/secret-santa/assignments")]
async fn update_secret_santa_assignment(
    path: web::Path<PartyPath>,
    form: web::Json<SecretSantaAssignmentForm>,
    pool: web::Data<Pool<SqliteConnectionManager>>,
    req: HttpRequest,
) -> impl Responder {
    let party_id = path.into_inner().party_id;
    let author_id = match is_authenticated_as_author(&req, &pool) {
        Some(id) => id,
        None => {
            return HttpResponse::Unauthorized().json(json!({"error": "Authentication required"}));
        }
    };
    if !matches!(
        verify_party_ownership(&pool, &party_id, &author_id),
        Ok(true)
    ) {
        return HttpResponse::Forbidden()
            .json(json!({"error": "Party not found or access denied"}));
    }
    if form.giver_id == form.receiver_id {
        return HttpResponse::BadRequest()
            .json(json!({"error": "A guest cannot be assigned to themselves"}));
    }
    let conn = pool.get().unwrap();
    let member_count = conn
        .query_row(
            "SELECT count(*) FROM invitations i
             LEFT JOIN secret_santa_exclusions e
                ON e.party_id = i.party_id AND e.guest_id = i.guest_id
             WHERE i.party_id = ?1 AND i.guest_id IN (?2, ?3) AND e.guest_id IS NULL",
            rusqlite::params![&party_id, &form.giver_id, &form.receiver_id],
            |row| row.get::<_, i64>(0),
        )
        .unwrap_or(0);
    if member_count != 2 {
        return HttpResponse::BadRequest()
            .json(json!({"error": "Both guests must belong to this party"}));
    }
    match conn.execute(
        "INSERT INTO secret_santa_assignments (party_id, giver_id, receiver_id) VALUES (?1, ?2, ?3)
         ON CONFLICT(party_id, giver_id) DO UPDATE SET receiver_id = excluded.receiver_id",
        rusqlite::params![&party_id, &form.giver_id, &form.receiver_id],
    ) {
        Ok(_) => HttpResponse::Ok().json(json!({"status": "success"})),
        Err(_) => {
            HttpResponse::InternalServerError().json(json!({"error": "Failed to save assignment"}))
        }
    }
}

pub fn subroutes() -> Scope {
    web::scope("/parties")
        .service(create_party)
        .service(update_party)
        .service(delete_party)
        .service(get_parties)
        .service(get_party_details)
        .service(get_party_responses)
        .service(add_guest_to_party)
        .service(remove_guest_from_party)
        .service(crate::guest::create_public_guest)
        .service(promote_guest_to_organizer)
        .service(demote_organizer_to_guest)
        .service(get_secret_santa_assignments)
        .service(shuffle_secret_santa)
        .service(update_secret_santa_participation)
        .service(update_secret_santa_assignment)
}

#[cfg(test)]
mod tests {
    use actix_web::{App, cookie::Cookie, test};
    use r2d2::Pool;
    use r2d2_sqlite::SqliteConnectionManager;
    use rusqlite::Connection;
    use uuid::Uuid;

    #[actix_web::test]
    async fn party_routes_include_public_guest_and_response_endpoints() {
        let db_path = std::env::temp_dir().join(format!("party-hub-{}.db", Uuid::new_v4()));
        crate::db::prepare_db(db_path.to_str().unwrap()).unwrap();

        let conn = Connection::open(&db_path).unwrap();
        conn.execute(
            "INSERT INTO authors (id, name, author_secret, author_secret_hash)
             VALUES ('author-1', 'Host', '', ?1)",
            [crate::db::hash_author_secret("secret")],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO parties (id, name, author) VALUES ('party-1', 'Party', 'author-1')",
            [],
        )
        .unwrap();
        conn.execute_batch(
            "INSERT INTO guests (id, salutation, first, last, author)
                 VALUES ('guest-1', 'Mx', 'Ada', 'Lovelace', 'author-1'),
                        ('guest-2', '', 'Grace', 'Hopper', 'author-1');
             INSERT INTO invitations (id, guest_id, party_id, invitation_block_answers)
                 VALUES ('invitation-1', 'guest-1', 'party-1', '{\"block\":\"yes\"}'),
                        ('invitation-2', 'guest-2', 'party-1', '{}');",
        )
        .unwrap();
        drop(conn);

        let manager = SqliteConnectionManager::file(&db_path);
        let pool = Pool::new(manager).unwrap();
        let app = test::init_service(
            App::new()
                .app_data(actix_web::web::Data::new(pool.clone()))
                .service(actix_web::web::scope("/api").service(super::subroutes())),
        )
        .await;
        let list_request = test::TestRequest::get().uri("/api/parties").to_request();
        let list_response = test::call_service(&app, list_request).await;
        assert_eq!(
            list_response.status(),
            actix_web::http::StatusCode::UNAUTHORIZED
        );
        let public_guest_request = test::TestRequest::post()
            .uri("/api/parties/party-1/public-guests")
            .set_json(serde_json::json!({}))
            .to_request();
        let public_guest_response = test::call_service(&app, public_guest_request).await;
        assert_eq!(
            public_guest_response.status(),
            actix_web::http::StatusCode::BAD_REQUEST
        );

        let request = test::TestRequest::get()
            .uri("/api/parties/party-1/responses")
            .cookie(Cookie::new("auth_token", "secret"))
            .to_request();

        let responses: Vec<serde_json::Value> = test::call_and_read_body_json(&app, request).await;

        assert_eq!(responses.len(), 2);
        let ada = responses
            .iter()
            .find(|response| response["guest_id"] == "guest-1")
            .unwrap();
        let grace = responses
            .iter()
            .find(|response| response["guest_id"] == "guest-2")
            .unwrap();
        assert_eq!(ada["answers"]["block"], "yes");
        assert_eq!(grace["answers"], serde_json::json!({}));
        assert_eq!(ada["first"], "Ada");
        assert_eq!(ada["last"], "Lovelace");
        assert!(ada.get("name").is_none());
        assert!(ada.get("reply").is_none());

        drop(app);
        drop(pool);
        std::fs::remove_file(db_path).unwrap();
    }

    #[actix_web::test]
    async fn secret_santa_exclusions_are_respected_by_shuffle_and_assignments() {
        let db_path = std::env::temp_dir().join(format!("party-hub-{}.db", Uuid::new_v4()));
        crate::db::prepare_db(db_path.to_str().unwrap()).unwrap();

        let conn = Connection::open(&db_path).unwrap();
        conn.execute(
            "INSERT INTO authors (id, name, author_secret, author_secret_hash)
             VALUES ('author-1', 'Host', '', ?1)",
            [crate::db::hash_author_secret("secret")],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO parties (id, name, author) VALUES ('party-1', 'Party', 'author-1')",
            [],
        )
        .unwrap();
        conn.execute_batch(
            "INSERT INTO guests (id, first, last, author)
                 VALUES ('guest-1', 'Ada', 'Lovelace', 'author-1'),
                        ('guest-2', 'Grace', 'Hopper', 'author-1'),
                        ('guest-3', 'Katherine', 'Johnson', 'author-1');
             INSERT INTO invitations (id, guest_id, party_id)
                 VALUES ('invitation-1', 'guest-1', 'party-1'),
                        ('invitation-2', 'guest-2', 'party-1'),
                        ('invitation-3', 'guest-3', 'party-1');",
        )
        .unwrap();
        drop(conn);

        let pool = Pool::new(SqliteConnectionManager::file(&db_path)).unwrap();
        let app = test::init_service(
            App::new()
                .app_data(actix_web::web::Data::new(pool.clone()))
                .service(actix_web::web::scope("/api").service(super::subroutes())),
        )
        .await;

        let exclude_request = test::TestRequest::put()
            .uri("/api/parties/party-1/secret-santa/participation/guest-2")
            .cookie(Cookie::new("auth_token", "secret"))
            .set_json(serde_json::json!({"participating": false}))
            .to_request();
        let exclude_response = test::call_service(&app, exclude_request).await;
        assert_eq!(exclude_response.status(), actix_web::http::StatusCode::OK);

        let shuffle_request = test::TestRequest::post()
            .uri("/api/parties/party-1/secret-santa/shuffle")
            .cookie(Cookie::new("auth_token", "secret"))
            .to_request();
        let shuffle: serde_json::Value = test::call_and_read_body_json(&app, shuffle_request).await;
        assert_eq!(shuffle["count"], 2);

        let assignments_request = test::TestRequest::get()
            .uri("/api/parties/party-1/secret-santa")
            .cookie(Cookie::new("auth_token", "secret"))
            .to_request();
        let assignments: Vec<serde_json::Value> =
            test::call_and_read_body_json(&app, assignments_request).await;
        let excluded = assignments
            .iter()
            .find(|assignment| assignment["giver_id"] == "guest-2")
            .unwrap();
        assert_eq!(excluded["participating"], false);
        assert!(excluded["receiver_id"].is_null());
        for assignment in assignments
            .iter()
            .filter(|assignment| assignment["participating"] == true)
        {
            assert_ne!(assignment["receiver_id"], "guest-2");
        }

        let invalid_assignment = test::TestRequest::put()
            .uri("/api/parties/party-1/secret-santa/assignments")
            .cookie(Cookie::new("auth_token", "secret"))
            .set_json(serde_json::json!({
                "giver_id": "guest-2",
                "receiver_id": "guest-1"
            }))
            .to_request();
        let invalid_response = test::call_service(&app, invalid_assignment).await;
        assert_eq!(
            invalid_response.status(),
            actix_web::http::StatusCode::BAD_REQUEST
        );

        drop(app);
        drop(pool);
        std::fs::remove_file(db_path).unwrap();
    }
}
