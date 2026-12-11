use crate::config::AppConfig;
use crate::db::hash_author_secret;
use actix_web::{HttpResponse, Responder, Scope, get, post, web};
use r2d2::Pool;
use r2d2_sqlite::SqliteConnectionManager;
use rand::RngExt;
use rand_distr::Alphanumeric;
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

pub fn subroutes() -> Scope {
    web::scope("/admin")
        .service(create_author_page)
        .service(create_author)
}

#[get("")]
async fn create_author_page() -> impl Responder {
    HttpResponse::Ok()
        .content_type("text/html; charset=utf-8")
        .body(
            r#"<!doctype html>
<html lang="en">
<head><meta charset="utf-8"><title>Create Author</title>
    <link rel="icon" type="image/png" sizes="16x16" href="/static/logo/favicon-16.png">
    <link rel="icon" type="image/png" sizes="32x32" href="/static/logo/favicon-32.png">
    <link rel="icon" type="image/x-icon" href="/static/logo/favicon.ico">
    <link rel="apple-touch-icon" href="/static/logo/logo.png">
    <link rel="manifest" href="/manifest.json"></head>
<body>
    <h1>Create Author</h1>
    <form action="/admin/create-author" method="post">
        <label>Author name <input type="text" name="name" required></label>
        <label>Admin token <input type="password" name="admin_token" required></label>
        <button type="submit">Create Author</button>
    </form>
    <footer>
        <p><a href="/">PartyHub</a> &middot; &copy; <span data-copyright-year>2025</span> Maxwell Matthis and Contributors &middot; <a href="https://github.com/maxwellmatthis/party-hub">License and Source Code</a></p>
    </footer>
    <script src="/static/copyright.js" defer></script>
</body>
</html>"#,
        )
}

#[derive(Deserialize)]
struct CreateAuthorForm {
    name: String,
    admin_token: String,
}

#[post("/create-author")]
async fn create_author(
    form: web::Form<CreateAuthorForm>,
    db: web::Data<Pool<SqliteConnectionManager>>,
    config: web::Data<AppConfig>,
) -> impl Responder {
    if !is_valid_admin_token(&config.admin_token, &form.admin_token) {
        return HttpResponse::Unauthorized().finish();
    }

    let name = form.name.trim();
    if name.is_empty() {
        return HttpResponse::BadRequest().json(json!({
            "error": "Author name is required"
        }));
    }

    let conn = match db.get() {
        Ok(conn) => conn,
        Err(error) => {
            eprintln!("[DATABASE ERROR] Failed to get connection to create author: {error}");
            return HttpResponse::InternalServerError().finish();
        }
    };

    let author_id = Uuid::new_v4().to_string();
    let author_secret = create_author_secret();
    let author_secret_hash = hash_author_secret(&author_secret);
    let result = conn
        .prepare("INSERT INTO authors (id, name, author_secret, author_secret_hash) VALUES (?1, ?2, '', ?3)")
        .and_then(|mut stmt| stmt.execute([&author_id, name, &author_secret_hash]));

    match result {
        Ok(_) => HttpResponse::Ok()
            .content_type("text/html; charset=utf-8")
            .body(format!(
                r#"<!doctype html>
<html lang="en">
<head><meta charset="utf-8"><title>Author Created</title>
    <link rel="icon" type="image/png" sizes="16x16" href="/static/logo/favicon-16.png">
    <link rel="icon" type="image/png" sizes="32x32" href="/static/logo/favicon-32.png">
    <link rel="icon" type="image/x-icon" href="/static/logo/favicon.ico">
    <link rel="apple-touch-icon" href="/static/logo/logo.png">
    <link rel="manifest" href="/manifest.json"></head>
<body>
    <h1>Author created</h1>
    <p>Save this author secret; it is needed to sign in and will not be shown again.</p>
    <p><code>{author_secret}</code></p>
    <p><a href="/admin">Create another author</a></p>
    <footer>
        <p><a href="/">PartyHub</a> &middot; &copy; <span data-copyright-year>2025</span> Maxwell Matthis and Contributors &middot; <a href="https://github.com/maxwellmatthis/party-hub">License and Source Code</a></p>
    </footer>
    <script src="/static/copyright.js" defer></script>
</body>
</html>"#
            )),
        Err(error) => {
            eprintln!("[DATABASE ERROR] Failed to create author: {error}");
            HttpResponse::InternalServerError().finish()
        }
    }
}

fn is_valid_admin_token(admin_token: &str, submitted_token: &str) -> bool {
    admin_token.chars().count() > 10 && submitted_token == admin_token
}

pub fn create_author_secret() -> String {
    let mut rng = rand::rng();
    (0..64).map(|_| rng.sample(Alphanumeric) as char).collect()
}

#[cfg(test)]
mod tests {
    use super::{create_author_secret, is_valid_admin_token};

    #[test]
    fn author_secret_is_64_alphanumeric_characters() {
        let secret = create_author_secret();

        assert_eq!(secret.len(), 64);
        assert!(
            secret
                .chars()
                .all(|character| character.is_ascii_alphanumeric())
        );
    }

    #[test]
    fn admin_token_must_match_and_be_longer_than_ten_characters() {
        assert!(!is_valid_admin_token("1234567890", "1234567890"));
        assert!(is_valid_admin_token("12345678901", "12345678901"));
        assert!(!is_valid_admin_token("12345678901", "different-token"));
    }
}
