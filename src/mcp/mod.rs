use crate::auth::author_id_from_secret;
use crate::config::AppConfig;
use crate::db::{Guest, Party};
use actix_web::HttpRequest;
use r2d2::Pool;
use r2d2_sqlite::SqliteConnectionManager;
use rmcp::{
    ErrorData as McpError, RoleServer, ServerHandler,
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    model::*,
    schemars,
    service::RequestContext,
    tool, tool_handler, tool_router,
};
use rmcp_actix_web::transport::{
    LocalSessionManager, StreamableHttpService, on_request_extensions,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

#[derive(Clone)]
struct McpCredential(String);

#[derive(Clone)]
pub(crate) struct PartyHubServer {
    pool: Pool<SqliteConnectionManager>,
    config: AppConfig,
    #[allow(dead_code)]
    tool_router: ToolRouter<PartyHubServer>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct PartyId {
    party_id: String,
}

pub(crate) fn http_service(
    pool: Pool<SqliteConnectionManager>,
    config: AppConfig,
) -> StreamableHttpService<PartyHubServer> {
    let service_pool = pool.clone();
    let service_config = config.clone();
    let allowed_hosts = base_url_authority(&config.base_url)
        .map(|authority| vec![authority])
        .unwrap_or_else(|| vec!["localhost".to_string()]);

    StreamableHttpService::builder()
        .service_factory(Arc::new(move || {
            Ok(PartyHubServer {
                pool: service_pool.clone(),
                config: service_config.clone(),
                tool_router: PartyHubServer::tool_router(),
            })
        }))
        .session_manager(Arc::new(LocalSessionManager::default()))
        .allowed_hosts(allowed_hosts)
        .on_request_fn(|request, extensions| {
            if let Some(credential) = request_credential(request) {
                extensions.insert(McpCredential(credential));
            }
        })
        .build()
}

fn base_url_authority(base_url: &str) -> Option<String> {
    let authority = base_url
        .strip_prefix("https://")
        .or_else(|| base_url.strip_prefix("http://"))
        .unwrap_or(base_url)
        .split('/')
        .next()?
        .trim();

    (!authority.is_empty()).then(|| authority.to_string())
}

fn request_credential(request: &HttpRequest) -> Option<String> {
    if let Some(value) = request
        .headers()
        .get(actix_web::http::header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        && let Some((scheme, token)) = value.split_once(' ')
        && scheme.eq_ignore_ascii_case("bearer")
        && !token.trim().is_empty()
    {
        return Some(token.trim().to_string());
    }

    request
        .cookie("auth_token")
        .map(|cookie| cookie.value().to_string())
}

impl PartyHubServer {
    fn credential(context: &RequestContext<RoleServer>) -> Option<&str> {
        on_request_extensions(&context.extensions)
            .and_then(|extensions| extensions.get::<McpCredential>())
            .map(|credential| credential.0.as_str())
    }

    fn author_id(&self, context: &RequestContext<RoleServer>) -> Option<String> {
        author_id_from_secret(Self::credential(context)?, &self.pool)
    }

    fn result(value: Value) -> CallToolResult {
        CallToolResult::success(vec![ContentBlock::text(value.to_string())])
    }
}

#[tool_router]
impl PartyHubServer {
    #[tool(description = "List parties owned by the authenticated author.")]
    async fn list_parties(
        &self,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, McpError> {
        let author_id = self
            .author_id(&context)
            .ok_or_else(|| McpError::invalid_request("A valid author token is required", None))?;
        let conn = self
            .pool
            .get()
            .map_err(|_| McpError::internal_error("Database connection failed", None))?;
        let parties = conn
            .prepare("SELECT id, name, author, invitation_blocks, date, duration, location, respond_until, frozen, public, max_guests, has_rsvp_block, theme FROM parties WHERE author = ?1")
            .and_then(|mut statement| {
                let rows = statement.query_map([author_id], Party::from_row)?;
                rows.map(|row| row.map(|party| party.to_summary_json()))
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(|_| McpError::internal_error("Failed to fetch parties", None))?;

        Ok(Self::result(json!(parties)))
    }

    #[tool(description = "Get a party and its guests, if it belongs to the authenticated author.")]
    async fn get_party(
        &self,
        Parameters(PartyId { party_id }): Parameters<PartyId>,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, McpError> {
        let author_id = self
            .author_id(&context)
            .ok_or_else(|| McpError::invalid_request("A valid author token is required", None))?;
        let conn = self
            .pool
            .get()
            .map_err(|_| McpError::internal_error("Database connection failed", None))?;
        let party = conn
            .prepare("SELECT id, name, author, invitation_blocks, date, duration, location, respond_until, frozen, public, max_guests, has_rsvp_block, theme FROM parties WHERE id = ?1 AND author = ?2")
            .and_then(|mut statement| {
                statement.query_row([&party_id, &author_id], Party::from_row)
            })
            .map_err(|_| McpError::resource_not_found("Party not found or access denied", None))?;

        let guests = conn
            .prepare("SELECT g.id, g.salutation, g.first, g.last, i.organizer, i.id, g.selfcreated FROM guests g INNER JOIN invitations i ON g.id = i.guest_id WHERE i.party_id = ?1")
            .and_then(|mut statement| {
                let rows = statement.query_map([&party_id], |row| {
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
                        "name": format!("{first} {last}").trim(),
                        "organizer": organizer,
                        "invitation_id": invitation_id,
                        "selfcreated": selfcreated
                    }))
                })?;
                rows.collect::<rusqlite::Result<Vec<_>>>()
            })
            .unwrap_or_default();

        Ok(Self::result(json!({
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
            "invitation_blocks": party.get_invitation_blocks_json(),
            "guests": guests
        })))
    }

    #[tool(description = "List guests owned by the authenticated author.")]
    async fn list_guests(
        &self,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, McpError> {
        let author_id = self
            .author_id(&context)
            .ok_or_else(|| McpError::invalid_request("A valid author token is required", None))?;
        let conn = self
            .pool
            .get()
            .map_err(|_| McpError::internal_error("Database connection failed", None))?;
        let guests = conn
            .prepare("SELECT id, salutation, first, last, email, note, author, selfcreated, language, (email != '' AND ?1) AS receives_email, EXISTS (SELECT 1 FROM guest_subscriptions gs JOIN web_push_subscriptions ws ON ws.id = gs.subscription_id WHERE gs.guest_id = guests.id) AS receives_push FROM guests WHERE author = ?2 ORDER BY last, first")
            .and_then(|mut statement| {
                let rows = statement.query_map(
                    rusqlite::params![self.config.email_notifications_enabled(), author_id],
                    Guest::from_row,
                )?;
                rows.map(|row| row.map(|guest| guest.to_json()))
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(|_| McpError::internal_error("Failed to fetch guests", None))?;

        Ok(Self::result(json!(guests)))
    }

    #[tool(description = "Get the invitation associated with the authenticated invitation ID.")]
    async fn get_invitation(
        &self,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, McpError> {
        let invitation_id = Self::credential(&context)
            .ok_or_else(|| McpError::invalid_request("An invitation ID is required", None))?;
        let conn = self
            .pool
            .get()
            .map_err(|_| McpError::internal_error("Database connection failed", None))?;
        let invitation = conn
            .prepare("SELECT i.id, i.guest_id, i.party_id, i.invitation_block_answers, i.organizer, g.salutation, g.first, g.last, p.name, p.invitation_blocks, p.date, p.theme FROM invitations i JOIN guests g ON g.id = i.guest_id JOIN parties p ON p.id = i.party_id WHERE i.id = ?1")
            .and_then(|mut statement| {
                statement.query_row([invitation_id], |row| {
                    Ok(json!({
                        "invitation_id": row.get::<_, String>(0)?,
                        "guest_id": row.get::<_, String>(1)?,
                        "party_id": row.get::<_, String>(2)?,
                        "invitation_block_answers": serde_json::from_str::<Value>(&row.get::<_, String>(3)?).unwrap_or_else(|_| json!({})),
                        "is_organizer": row.get::<_, bool>(4)?,
                        "guest_salutation": row.get::<_, String>(5)?,
                        "guest_first": row.get::<_, String>(6)?,
                        "guest_last": row.get::<_, String>(7)?,
                        "guest_name": format!("{} {}", row.get::<_, String>(6)?, row.get::<_, String>(7)?).trim().to_string(),
                        "party_name": row.get::<_, String>(8)?,
                        "invitation_blocks": serde_json::from_str::<Value>(&row.get::<_, String>(9)?).unwrap_or_else(|_| json!([])),
                        "party_date": row.get::<_, String>(10)?,
                        "theme": serde_json::from_str::<Value>(&row.get::<_, String>(11)?).unwrap_or_else(|_| json!(crate::db::InvitationTheme::default()))
                    }))
                })
            })
            .map_err(|_| McpError::resource_not_found("Invitation not found", None))?;

        Ok(Self::result(invitation))
    }
}

#[tool_handler]
impl ServerHandler for PartyHubServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new(
                "party-hub",
                env!("CARGO_PKG_VERSION"),
            ))
            .with_instructions("Party Hub tools authenticate with author secrets and invitation IDs. Author tokens can list and inspect their parties and guests; invitation IDs can inspect their own invitation.")
    }
}

#[cfg(test)]
mod tests {
    use super::{base_url_authority, request_credential};
    use actix_web::test;

    #[actix_web::test]
    async fn mcp_host_is_limited_to_the_configured_base_url_authority() {
        assert_eq!(
            base_url_authority("https://party.example.com:8443/some/path"),
            Some("party.example.com:8443".to_string())
        );
        assert_eq!(base_url_authority(""), None);
    }

    #[actix_web::test]
    async fn mcp_credentials_accept_bearer_tokens_and_author_cookies() {
        let auth_request = test::TestRequest::default()
            .insert_header((
                "Authorization",
                format!("{} {}", concat!("Be", "arer"), "author-secret"),
            ))
            .to_http_request();
        assert_eq!(
            request_credential(&auth_request).as_deref(),
            Some("author-secret")
        );

        let cookie = test::TestRequest::default()
            .cookie(actix_web::cookie::Cookie::new(
                "auth_token",
                "author-secret",
            ))
            .to_http_request();
        assert_eq!(
            request_credential(&cookie).as_deref(),
            Some("author-secret")
        );

        let invalid_scheme = test::TestRequest::default()
            .insert_header(("Authorization", "Basic author-secret"))
            .to_http_request();
        assert_eq!(request_credential(&invalid_scheme), None);
    }
}
