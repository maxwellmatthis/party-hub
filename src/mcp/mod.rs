use crate::auth::author_id_from_secret;
use crate::config::AppConfig;
use actix_web::HttpRequest;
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
use std::{sync::Arc, time::Duration};

const API_DOCUMENTATION: &str = include_str!("../../openapi.yaml");

const API_OPERATIONS: &[(&str, &str, bool)] = &[
    ("GET", "/parties", true),
    ("POST", "/parties", true),
    ("GET", "/parties/{party_id}", true),
    ("PUT", "/parties/{party_id}", true),
    ("DELETE", "/parties/{party_id}", true),
    ("GET", "/parties/{party_id}/responses", true),
    ("POST", "/parties/{party_id}/guests/{guest_id}", true),
    ("DELETE", "/parties/{party_id}/guests/{guest_id}", true),
    (
        "PUT",
        "/parties/{party_id}/guests/{guest_id}/organizer",
        true,
    ),
    (
        "DELETE",
        "/parties/{party_id}/guests/{guest_id}/organizer",
        true,
    ),
    ("POST", "/parties/{party_id}/public-guests", false),
    ("GET", "/parties/{party_id}/secret-santa", true),
    ("POST", "/parties/{party_id}/secret-santa/shuffle", true),
    ("PUT", "/parties/{party_id}/secret-santa/assignments", true),
    ("GET", "/guests", true),
    ("POST", "/guests", true),
    ("GET", "/guests/{guest_id}", true),
    ("PUT", "/guests/{guest_id}", true),
    ("DELETE", "/guests/{guest_id}", true),
    ("GET", "/invitations/{invitation_id}", false),
    ("POST", "/invitations/{invitation_id}", false),
    ("GET", "/invitations/{invitation_id}/calendar", false),
    ("GET", "/notifications/vapid-public-key", false),
    (
        "POST",
        "/notifications/guests/{guest_id}/subscriptions",
        false,
    ),
    (
        "PUT",
        "/notifications/guests/{guest_id}/subscriptions",
        false,
    ),
];

#[derive(Clone)]
struct McpCredential(String);

#[derive(Clone)]
enum CredentialKind {
    Author,
    Invitation(String),
}

#[derive(Clone)]
pub(crate) struct PartyHubServer {
    pool: r2d2::Pool<SqliteConnectionManager>,
    port: u16,
    #[allow(dead_code)]
    tool_router: ToolRouter<PartyHubServer>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ApiRequest {
    #[schemars(description = "HTTP method for an operation in the API documentation.")]
    method: String,
    #[schemars(
        description = "API path relative to /api, such as /parties or /invitations/<invitation_id>."
    )]
    path: String,
    #[schemars(description = "Optional JSON request body for POST and PUT operations.")]
    body: Option<Value>,
}

pub(crate) fn http_service(
    pool: r2d2::Pool<SqliteConnectionManager>,
    config: AppConfig,
) -> StreamableHttpService<PartyHubServer> {
    let service_pool = pool.clone();
    let allowed_hosts = base_url_authority(&config.base_url)
        .map(|authority| vec![authority])
        .unwrap_or_else(|| vec!["localhost".to_string()]);

    StreamableHttpService::builder()
        .service_factory(Arc::new(move || {
            Ok(PartyHubServer {
                pool: service_pool.clone(),
                port: config.port,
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

fn valid_api_path(path: &str) -> bool {
    if !path.starts_with('/') || path.starts_with("//") {
        return false;
    }

    path.split('/').skip(1).all(|segment| {
        !segment.is_empty()
            && segment != "."
            && segment != ".."
            && segment
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    })
}

fn path_matches(pattern: &str, path: &str) -> bool {
    let pattern_segments = pattern.split('/').collect::<Vec<_>>();
    let path_segments = path.split('/').collect::<Vec<_>>();

    pattern_segments.len() == path_segments.len()
        && pattern_segments
            .iter()
            .zip(path_segments)
            .all(|(expected, actual)| {
                if expected.starts_with('{') && expected.ends_with('}') {
                    !actual.is_empty()
                        && actual
                            .bytes()
                            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
                } else {
                    *expected == actual
                }
            })
}

fn api_operation(method: &str, path: &str) -> Option<bool> {
    API_OPERATIONS
        .iter()
        .find(|(allowed_method, pattern, _)| {
            *allowed_method == method && path_matches(pattern, path)
        })
        .map(|(_, _, requires_author)| *requires_author)
}

fn invitation_operation_matches(method: &str, path: &str, invitation_id: &str) -> bool {
    (method == "GET" || method == "POST") && path == format!("/invitations/{invitation_id}")
        || method == "GET" && path == format!("/invitations/{invitation_id}/calendar")
}

fn classify_credential(
    pool: &r2d2::Pool<SqliteConnectionManager>,
    credential: &str,
) -> Result<CredentialKind, McpError> {
    if author_id_from_secret(credential, pool).is_some() {
        return Ok(CredentialKind::Author);
    }

    let conn = pool
        .get()
        .map_err(|_| McpError::internal_error("Database connection failed", None))?;
    let is_invitation = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM invitations WHERE id = ?1)",
            [credential],
            |row| row.get::<_, bool>(0),
        )
        .map_err(|_| McpError::internal_error("Database query failed", None))?;

    if is_invitation {
        Ok(CredentialKind::Invitation(credential.to_string()))
    } else {
        Err(McpError::invalid_request(
            "Credential must be a valid author secret or invitation ID; guest IDs are not credentials",
            None,
        ))
    }
}

impl PartyHubServer {
    fn credential(context: &RequestContext<RoleServer>) -> Option<&str> {
        on_request_extensions(&context.extensions)
            .and_then(|extensions| extensions.get::<McpCredential>())
            .map(|credential| credential.0.as_str())
    }

    async fn proxy_api_request(
        &self,
        request: ApiRequest,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, McpError> {
        let method = request.method.to_ascii_uppercase();
        if !valid_api_path(&request.path) {
            return Err(McpError::invalid_params(
                "Path must be a relative Party Hub API route without query strings",
                None,
            ));
        }
        if !matches!(method.as_str(), "GET" | "POST" | "PUT" | "DELETE") {
            return Err(McpError::invalid_params(
                "Only GET, POST, PUT, and DELETE are supported",
                None,
            ));
        }
        if request.body.is_some() && !matches!(method.as_str(), "POST" | "PUT") {
            return Err(McpError::invalid_params(
                "Only POST and PUT operations accept a JSON body",
                None,
            ));
        }
        let requires_author = api_operation(&method, &request.path).ok_or_else(|| {
            McpError::invalid_params(
                "This method and path are not a documented Party Hub API operation",
                None,
            )
        })?;

        let credential_kind = Self::credential(&context)
            .map(|credential| classify_credential(&self.pool, credential))
            .transpose()?;

        if requires_author && !matches!(credential_kind, Some(CredentialKind::Author)) {
            return Err(McpError::invalid_request(
                "This API operation requires an author secret",
                None,
            ));
        }

        if request.path.starts_with("/invitations/") {
            let Some(CredentialKind::Invitation(invitation_id)) = &credential_kind else {
                return Err(McpError::invalid_request(
                    "Invitation operations require the matching invitation ID credential",
                    None,
                ));
            };
            if !invitation_operation_matches(&method, &request.path, invitation_id) {
                return Err(McpError::invalid_request(
                    "Invitation credentials can only access their own invitation and calendar",
                    None,
                ));
            }
        }

        let credential = Self::credential(&context).map(str::to_string);
        let port = self.port;
        let path = request.path;
        let body = request.body;
        let response = actix_web::rt::task::spawn_blocking(move || {
            proxy_api_request(port, &method, &path, body, credential.as_deref())
        })
        .await
        .map_err(|_| McpError::internal_error("API request task failed", None))?
        .map_err(|_| McpError::internal_error("Party Hub API request failed", None))?;

        Ok(CallToolResult::success(vec![ContentBlock::text(
            response.to_string(),
        )]))
    }
}

fn proxy_api_request(
    port: u16,
    method: &str,
    path: &str,
    body: Option<Value>,
    credential: Option<&str>,
) -> Result<Value, curl::Error> {
    let mut easy = curl::easy::Easy::new();
    easy.url(&format!("http://127.0.0.1:{port}/api{path}"))?;
    easy.proxy("")?;
    easy.noproxy("*")?;
    easy.connect_timeout(Duration::from_secs(2))?;
    easy.timeout(Duration::from_secs(10))?;
    easy.follow_location(false)?;
    easy.custom_request(method)?;

    let mut headers = curl::easy::List::new();
    headers.append("Accept: application/json, text/calendar")?;
    if let Some(credential) = credential {
        headers.append(&format!("Cookie: auth_token={credential}"))?;
    }
    let body = body.map(|value| value.to_string());
    if let Some(body) = &body {
        headers.append("Content-Type: application/json")?;
        easy.post_fields_copy(body.as_bytes())?;
    }
    easy.http_headers(headers)?;

    let mut response_body = Vec::new();
    {
        let mut transfer = easy.transfer();
        transfer.write_function(|data| {
            response_body.extend_from_slice(data);
            Ok(data.len())
        })?;
        transfer.perform()?;
    }

    let status = easy.response_code()?;
    let content_type = easy.content_type()?.unwrap_or_default().to_string();
    let body = String::from_utf8_lossy(&response_body).into_owned();
    let body = if content_type.starts_with("application/json") {
        serde_json::from_str(&body).unwrap_or(Value::String(body))
    } else {
        Value::String(body)
    };

    Ok(json!({
        "status": status,
        "content_type": content_type,
        "body": body
    }))
}

#[tool_router]
impl PartyHubServer {
    #[tool(
        description = "Call a documented Party Hub API operation. See the get_api_documentation tool for every route, method, request schema, and behavior. Provide an author secret or invitation ID in the HTTP authorization header; API authorization and validation are enforced by the existing handlers."
    )]
    async fn api_request(
        &self,
        Parameters(request): Parameters<ApiRequest>,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, McpError> {
        self.proxy_api_request(request, context).await
    }

    #[tool(
        description = "Read the Party Hub OpenAPI document to discover supported API routes, request schemas, and descriptions."
    )]
    fn get_api_documentation(&self) -> Result<CallToolResult, McpError> {
        Ok(CallToolResult::success(vec![ContentBlock::text(
            API_DOCUMENTATION,
        )]))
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
            .with_instructions("Party Hub exposes its documented API through api_request. Call get_api_documentation first to discover operations. Use an author secret for author management, or an invitation ID for that invitation's details, calendar, and responses. Guest IDs are not credentials.")
    }
}

#[cfg(test)]
mod tests {
    use super::{
        API_OPERATIONS, CredentialKind, api_operation, base_url_authority, classify_credential,
        invitation_operation_matches, path_matches, request_credential, valid_api_path,
    };
    use actix_web::test;
    use r2d2::Pool;
    use r2d2_sqlite::SqliteConnectionManager;
    use rusqlite::Connection;
    use uuid::Uuid;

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
    }

    #[actix_web::test]
    async fn api_proxy_only_accepts_documented_paths_and_methods() {
        assert!(valid_api_path("/parties/party-1/guests/guest_1"));
        assert!(!valid_api_path("/parties/../admin"));
        assert!(!valid_api_path("//example.com/api/parties"));
        assert!(!valid_api_path("/parties?secret=value"));
        assert!(path_matches(
            "/invitations/{invitation_id}",
            "/invitations/invitation-1"
        ));
        assert!(!path_matches(
            "/invitations/{invitation_id}",
            "/invitations/invitation-1/calendar"
        ));
        assert_eq!(
            api_operation("POST", "/invitations/invitation-1"),
            Some(false)
        );
        assert_eq!(
            api_operation("POST", "/parties/party-1/guests/guest-1"),
            Some(true)
        );
        assert_eq!(api_operation("DELETE", "/admin"), None);
        assert!(API_OPERATIONS.len() >= 20);
        assert!(invitation_operation_matches(
            "POST",
            "/invitations/invitation-1",
            "invitation-1"
        ));
        assert!(!invitation_operation_matches(
            "POST",
            "/invitations/invitation-2",
            "invitation-1"
        ));
    }

    #[actix_web::test]
    async fn guest_ids_are_not_accepted_as_mcp_credentials() {
        let db_path = std::env::temp_dir().join(format!("party-hub-mcp-{}.db", Uuid::new_v4()));
        crate::db::prepare_db(db_path.to_str().unwrap()).unwrap();

        let conn = Connection::open(&db_path).unwrap();
        conn.execute(
            "INSERT INTO authors (id, name, author_secret, author_secret_hash)
             VALUES ('author-1', 'Host', '', ?1)",
            [crate::db::hash_author_secret("author-secret")],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO guests (id, salutation, first, last, author)
             VALUES ('guest-1', '', 'Guest', 'One', 'author-1')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO parties (id, name, author, invitation_blocks)
             VALUES ('party-1', 'Private', 'author-1', '[]')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO invitations (id, guest_id, party_id, invitation_block_answers)
             VALUES ('invitation-1', 'guest-1', 'party-1', '{}')",
            [],
        )
        .unwrap();
        drop(conn);

        let pool = Pool::new(SqliteConnectionManager::file(&db_path)).unwrap();
        assert!(matches!(
            classify_credential(&pool, "author-secret").unwrap(),
            CredentialKind::Author
        ));
        assert!(matches!(
            classify_credential(&pool, "invitation-1").unwrap(),
            CredentialKind::Invitation(id) if id == "invitation-1"
        ));
        assert!(classify_credential(&pool, "guest-1").is_err());

        drop(pool);
        std::fs::remove_file(db_path).unwrap();
    }
}
