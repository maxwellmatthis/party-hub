use rusqlite::{Connection, Result, Row};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;

pub fn hash_author_secret(secret: &str) -> String {
    format!("{:x}", Sha256::digest(secret.as_bytes()))
}

#[derive(Debug, Serialize, Deserialize)]
pub struct InvitationTheme {
    pub kind: String,
    pub color_a: String,
    pub color_b: String,
}

impl Default for InvitationTheme {
    fn default() -> Self {
        Self {
            kind: "colorwash".to_string(),
            color_a: "#667eea".to_string(),
            color_b: "#764ba2".to_string(),
        }
    }
}

impl InvitationTheme {
    pub fn is_valid(&self) -> bool {
        matches!(
            self.kind.as_str(),
            "colorwash" | "christmas" | "easter" | "birthday"
        ) && [self.color_a.as_str(), self.color_b.as_str()]
            .iter()
            .all(|color| {
                color.len() == 7
                    && color.starts_with('#')
                    && color[1..]
                        .chars()
                        .all(|character| character.is_ascii_hexdigit())
            })
    }
}

#[cfg(test)]
mod tests {
    use super::InvitationTheme;

    #[test]
    fn invitation_theme_accepts_supported_kinds_and_hex_colors() {
        for kind in ["colorwash", "christmas", "easter", "birthday"] {
            let theme = InvitationTheme {
                kind: kind.to_string(),
                ..InvitationTheme::default()
            };
            assert!(theme.is_valid());
        }

        let invalid_color = InvitationTheme {
            color_a: "red; background: url(x)".to_string(),
            ..InvitationTheme::default()
        };
        assert!(!invalid_color.is_valid());

        let invalid_kind = InvitationTheme {
            kind: "unknown".to_string(),
            ..InvitationTheme::default()
        };
        assert!(!invalid_kind.is_valid());
    }

    #[test]
    fn author_secret_hash_is_a_sha256_digest() {
        assert_eq!(
            super::hash_author_secret("secret"),
            "2bb80d537b1da3e38bd30361aa855686bde0eacd7162fef6a25fe97bf527a25b"
        );
    }

    #[test]
    fn database_startup_hashes_and_clears_legacy_author_secrets() {
        use rusqlite::Connection;
        use uuid::Uuid;

        let db_path = std::env::temp_dir().join(format!("party-hub-{}.db", Uuid::new_v4()));
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE authors (id TEXT PRIMARY KEY, name TEXT NOT NULL, author_secret TEXT NOT NULL);
             ALTER TABLE authors ADD COLUMN author_secret_hash TEXT;
             INSERT INTO authors (id, name, author_secret) VALUES ('author-1', 'Host', 'legacy-secret');
             CREATE TABLE guests (id TEXT PRIMARY KEY, language TEXT);",
        )
        .unwrap();
        drop(conn);

        super::prepare_db(db_path.to_str().unwrap()).unwrap();

        let conn = Connection::open(&db_path).unwrap();
        let (legacy_secret, secret_hash): (String, String) = conn
            .query_row(
                "SELECT author_secret, author_secret_hash FROM authors WHERE id = 'author-1'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();

        assert!(legacy_secret.is_empty());
        assert_eq!(secret_hash, super::hash_author_secret("legacy-secret"));

        drop(conn);
        std::fs::remove_file(db_path).unwrap();
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Party {
    pub id: String,
    pub name: String,
    pub author: String,
    pub invitation_blocks: String, // Store as JSON string for simplicity
    pub date: String,              // ISO 8601 date string
    pub respond_until: String,     // ISO 8601 date string
    pub frozen: bool,
    pub public: bool,
    pub max_guests: i64,
    pub has_rsvp_block: bool,
    pub duration: f64,    // Duration in hours
    pub location: String, // Party location/address
    pub theme: String,
}

impl Party {
    pub fn from_row(row: &Row) -> rusqlite::Result<Self> {
        Ok(Party {
            id: row.get("id")?,
            name: row.get("name")?,
            author: row.get("author")?,
            invitation_blocks: row.get("invitation_blocks")?,
            date: row.get("date")?,
            respond_until: row.get("respond_until")?,
            frozen: row.get("frozen")?,
            public: row.get("public")?,
            max_guests: row.get("max_guests")?,
            has_rsvp_block: row.get("has_rsvp_block")?,
            duration: row.get("duration")?,
            location: row.get("location")?,
            theme: row.get("theme")?,
        })
    }

    // Convenience method to parse invitation_blocks as JSON
    pub fn get_invitation_blocks_json(&self) -> serde_json::Value {
        serde_json::from_str(&self.invitation_blocks).unwrap_or(serde_json::json!([]))
    }

    pub fn get_theme_json(&self) -> serde_json::Value {
        serde_json::from_str(&self.theme)
            .unwrap_or_else(|_| serde_json::json!(InvitationTheme::default()))
    }

    // Convert to JSON representation for API responses
    pub fn to_summary_json(&self) -> serde_json::Value {
        serde_json::json!({
            "id": self.id,
            "name": self.name,
            "date": self.date,
            "respond_until": self.respond_until,
            "frozen": self.frozen,
            "public": self.public,
            "max_guests": self.max_guests,
            "has_rsvp_block": self.has_rsvp_block
        })
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Invitation {
    pub id: String,
    pub guest_id: String,
    pub party_id: String,
    pub invitation_block_answers: String, // Store as JSON string
    pub organizer: bool,
}

impl Invitation {
    pub fn from_row(row: &Row) -> rusqlite::Result<Self> {
        Ok(Invitation {
            id: row.get("id")?,
            guest_id: row.get("guest_id")?,
            party_id: row.get("party_id")?,
            invitation_block_answers: row.get("invitation_block_answers")?,
            organizer: row.get("organizer")?,
        })
    }

    // Convenience method to parse invitation_block_answers as JSON
    pub fn get_answers_json(&self) -> serde_json::Value {
        serde_json::from_str(&self.invitation_block_answers).unwrap_or(serde_json::json!({}))
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Guest {
    pub id: String,
    pub salutation: String,
    pub first: String,
    pub last: String,
    pub email: String,
    pub note: String,
    pub author: String,
    pub selfcreated: bool,
    pub language: Option<String>,
    pub receives_email: bool,
    pub receives_push: bool,
}

impl Guest {
    pub fn from_row(row: &Row) -> rusqlite::Result<Self> {
        Ok(Guest {
            id: row.get("id")?,
            salutation: row.get("salutation")?,
            first: row.get("first")?,
            last: row.get("last")?,
            email: row.get("email")?,
            note: row.get("note")?,
            author: row.get("author")?,
            selfcreated: row.get("selfcreated")?,
            language: row.get("language")?,
            receives_email: row.get("receives_email")?,
            receives_push: row.get("receives_push")?,
        })
    }

    // Convert to JSON representation for API responses
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "id": self.id,
            "salutation": self.salutation,
            "first": self.first,
            "last": self.last,
            "email": self.email,
            "note": self.note,
            "selfcreated": self.selfcreated,
            "language": self.language,
            "receives_email": self.receives_email,
            "receives_push": self.receives_push
        })
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Author {
    pub id: String,
    pub name: String,
    pub author_secret_hash: String,
}

impl Author {
    pub fn from_row(row: &Row) -> rusqlite::Result<Self> {
        Ok(Author {
            id: row.get("id")?,
            name: row.get("name")?,
            author_secret_hash: row.get("author_secret_hash")?,
        })
    }
}

pub fn prepare_db(sqlite_db_path: &str) -> Result<()> {
    if let Some(parent) = Path::new(sqlite_db_path).parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|error| {
                rusqlite::Error::SqliteFailure(
                    rusqlite::ffi::Error::new(error.raw_os_error().unwrap_or(1)),
                    Some(error.to_string()),
                )
            })?;
        }
    }

    let mut conn = Connection::open(sqlite_db_path)?;

    conn.execute(
        "CREATE TABLE IF NOT EXISTS parties (
            id    TEXT PRIMARY KEY,
            name  TEXT NOT NULL,
            author TEXT NOT NULL,
            invitation_blocks JSON,
            date TEXT NOT NULL DEFAULT '',
            respond_until TEXT NOT NULL DEFAULT '',
            frozen BOOLEAN NOT NULL DEFAULT FALSE,
            public BOOLEAN NOT NULL DEFAULT FALSE,
            max_guests INTEGER NOT NULL DEFAULT 0,
            has_rsvp_block BOOLEAN NOT NULL DEFAULT FALSE,
            duration REAL NOT NULL DEFAULT 0,
            location TEXT NOT NULL DEFAULT '',
            theme TEXT NOT NULL DEFAULT '{\"kind\":\"colorwash\",\"color_a\":\"#667eea\",\"color_b\":\"#764ba2\"}'
        )",
        (),
    )?;

    conn.execute(
        "CREATE TABLE IF NOT EXISTS invitations (
            id    TEXT PRIMARY KEY,
            guest_id TEXT NOT NULL,
            party_id TEXT NOT NULL,
            invitation_block_answers JSON,
            organizer BOOLEAN NOT NULL DEFAULT FALSE
        )",
        (),
    )?;

    conn.execute(
        "CREATE TABLE IF NOT EXISTS guests (
            id    TEXT PRIMARY KEY,
            salutation TEXT NOT NULL DEFAULT '',
            first TEXT NOT NULL DEFAULT '',
            last TEXT NOT NULL DEFAULT '',
            email TEXT NOT NULL DEFAULT '',
            note TEXT NOT NULL DEFAULT '',
            author TEXT NOT NULL,
            selfcreated BOOLEAN NOT NULL DEFAULT FALSE,
            language TEXT
        )",
        (),
    )?;

    conn.execute(
        "CREATE TABLE IF NOT EXISTS authors (
            id    TEXT PRIMARY KEY,
            name  TEXT NOT NULL,
            author_secret TEXT NOT NULL DEFAULT '',
            author_secret_hash TEXT
        )",
        (),
    )?;

    conn.execute(
        "CREATE TABLE IF NOT EXISTS web_push_subscriptions (
            id        TEXT PRIMARY KEY,
            endpoint  TEXT NOT NULL UNIQUE,
            p256dh    TEXT NOT NULL,
            auth      TEXT NOT NULL,
            created_at INTEGER DEFAULT (strftime('%s', 'now'))
        )",
        (),
    )?;

    conn.execute(
        "CREATE TABLE IF NOT EXISTS guest_subscriptions (
            guest_id        TEXT NOT NULL,
            subscription_id TEXT NOT NULL,
            created_at      INTEGER DEFAULT (strftime('%s', 'now')),
            PRIMARY KEY (guest_id, subscription_id),
            FOREIGN KEY (guest_id) REFERENCES guests(id),
            FOREIGN KEY (subscription_id) REFERENCES web_push_subscriptions(id)
        )",
        (),
    )?;

    conn.execute(
        "CREATE TABLE IF NOT EXISTS secret_santa_assignments (
            party_id TEXT NOT NULL,
            giver_id TEXT NOT NULL,
            receiver_id TEXT NOT NULL,
            PRIMARY KEY (party_id, giver_id),
            FOREIGN KEY (party_id) REFERENCES parties(id),
            FOREIGN KEY (giver_id) REFERENCES guests(id),
            FOREIGN KEY (receiver_id) REFERENCES guests(id)
        )",
        (),
    )?;

    conn.execute(
        "CREATE TABLE IF NOT EXISTS secret_santa_exclusions (
            party_id TEXT NOT NULL,
            guest_id TEXT NOT NULL,
            PRIMARY KEY (party_id, guest_id),
            FOREIGN KEY (party_id) REFERENCES parties(id),
            FOREIGN KEY (guest_id) REFERENCES guests(id)
        )",
        (),
    )?;

    migrate_author_secrets(&mut conn)?;

    Ok(())
}

fn migrate_author_secrets(conn: &mut Connection) -> Result<()> {
    let tx = conn.transaction()?;
    let authors = {
        let mut stmt = tx.prepare(
            "SELECT id, author_secret FROM authors
             WHERE author_secret_hash IS NULL OR author_secret_hash = ''",
        )?;
        stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<Result<Vec<_>>>()?
    };

    for (author_id, secret) in authors {
        if !secret.is_empty() {
            let secret_hash = hash_author_secret(&secret);
            tx.execute(
                "UPDATE authors SET author_secret_hash = ?1, author_secret = ''
                 WHERE id = ?2 AND (author_secret_hash IS NULL OR author_secret_hash = '')",
                (&secret_hash, &author_id),
            )?;
        }
    }

    tx.commit()
}
