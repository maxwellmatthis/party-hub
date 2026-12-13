use crate::{auth::author_id_from_secret, config::AppConfig};
use actix_web::{
    Error, HttpRequest, HttpResponse,
    body::{BoxBody, MessageBody},
    dev::{ServiceRequest, ServiceResponse},
    middleware::Next,
    web,
};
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
use serde_json::{Value as JsonValue, json};
use std::{sync::Arc, time::Duration};
use yaml_serde::Value as YamlValue;

const API_DOCUMENTATION: &str = include_str!("../../openapi.yaml");
const HTTP_METHODS: &[&str] = &[
    "get", "post", "put", "delete", "patch", "options", "head", "trace",
];

type ApiOperations = Vec<(String, String)>;

#[derive(Clone)]
struct McpCredential(String);

#[derive(Clone)]
pub(crate) struct PartyHubServer {
    port: u16,
    api_operations: Arc<ApiOperations>,
    #[allow(dead_code)]
    tool_router: ToolRouter<PartyHubServer>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ApiRequest {
    #[schemars(description = "HTTP method for an operation in the API documentation.")]
    method: String,
    #[schemars(
        description = "API path relative to /api, such as /parties or /parties/{party_id}."
    )]
    path: String,
    #[schemars(
        description = "Optional JSON request body. Provide any request schema as a JSON value, following the matching OpenAPI schema."
    )]
    body: Option<JsonValue>,
}

pub async fn require_author(
    request: ServiceRequest,
    next: Next<impl MessageBody + 'static>,
) -> Result<ServiceResponse<BoxBody>, Error> {
    let path = request.path();
    if path == "/mcp/health" && request.method().as_str() == "GET" {
        return next
            .call(request)
            .await
            .map(ServiceResponse::map_into_boxed_body);
    }

    if (path == "/mcp" || path.starts_with("/mcp/"))
        && !request
            .app_data::<web::Data<Pool<SqliteConnectionManager>>>()
            .is_some_and(|pool| valid_author_request(request.request(), pool))
    {
        return Ok(request
            .into_response(HttpResponse::Unauthorized().finish())
            .map_into_boxed_body());
    }

    next.call(request)
        .await
        .map(ServiceResponse::map_into_boxed_body)
}

pub async fn health() -> HttpResponse {
    HttpResponse::Ok().json(json!({"status": "healthy"}))
}

fn valid_author_request(request: &HttpRequest, pool: &Pool<SqliteConnectionManager>) -> bool {
    request_credential(request)
        .is_some_and(|credential| author_id_from_secret(&credential, pool).is_some())
}

pub(crate) fn http_service(config: AppConfig) -> StreamableHttpService<PartyHubServer> {
    let operations =
        Arc::new(parse_api_operations(API_DOCUMENTATION).expect("Invalid OpenAPI document"));
    let allowed_hosts = base_url_authority(&config.base_url)
        .map(|authority| vec![authority])
        .unwrap_or_else(|| vec!["localhost".to_string()]);

    StreamableHttpService::builder()
        .service_factory(Arc::new(move || {
            Ok(PartyHubServer {
                port: config.port,
                api_operations: Arc::clone(&operations),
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
    let value = request
        .headers()
        .get(actix_web::http::header::AUTHORIZATION)?
        .to_str()
        .ok()?;
    let (scheme, token) = value.split_once(' ')?;
    (scheme.eq_ignore_ascii_case("bearer") && !token.trim().is_empty())
        .then(|| token.trim().to_string())
}

fn parse_api_operations(yaml: &str) -> Result<ApiOperations, yaml_serde::Error> {
    let document: YamlValue = yaml_serde::from_str(yaml)?;
    let paths = document
        .get("paths")
        .and_then(YamlValue::as_mapping)
        .expect("OpenAPI document must contain paths");

    Ok(paths
        .iter()
        .flat_map(|(path, methods)| {
            methods.as_mapping().into_iter().flat_map(move |methods| {
                methods.iter().filter_map(move |(method, _)| {
                    let method = method.as_str()?;
                    let path = path.as_str()?;
                    HTTP_METHODS
                        .contains(&method.to_ascii_lowercase().as_str())
                        .then(|| (method.to_ascii_uppercase(), path.to_string()))
                })
            })
        })
        .collect())
}

fn valid_api_path(path: &str) -> bool {
    path.starts_with('/')
        && !path.starts_with("//")
        && path.split('/').skip(1).all(|segment| {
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

fn api_operation<'a>(operations: &'a ApiOperations, method: &str, path: &str) -> Option<&'a str> {
    operations
        .iter()
        .find(|(allowed_method, pattern)| allowed_method == method && path_matches(pattern, path))
        .map(|(_, pattern)| pattern.as_str())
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
        if request.body.is_some() && !matches!(method.as_str(), "POST" | "PUT" | "PATCH") {
            return Err(McpError::invalid_params(
                "Only POST, PUT, or PATCH operations accept a JSON body",
                None,
            ));
        }
        if api_operation(&self.api_operations, &method, &request.path).is_none() {
            return Err(McpError::invalid_params(
                "This method and path are not a documented Party Hub API operation",
                None,
            ));
        }

        let credential = Self::credential(&context)
            .ok_or_else(|| McpError::invalid_request("A valid author token is required", None))?
            .to_string();
        let port = self.port;
        let response = actix_web::rt::task::spawn_blocking(move || {
            proxy_api_request(port, &method, &request.path, request.body, &credential)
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
    body: Option<JsonValue>,
    credential: &str,
) -> Result<JsonValue, curl::Error> {
    let mut easy = curl::easy::Easy::new();
    easy.url(&format!("http://127.0.0.1:{port}/api{path}"))?;
    easy.proxy("")?;
    easy.noproxy("*")?;
    easy.connect_timeout(Duration::from_secs(2))?;
    easy.timeout(Duration::from_secs(10))?;
    easy.follow_location(false)?;
    easy.custom_request(method)?;
    easy.cookie(&format!("auth_token={credential}"))?;

    let mut headers = curl::easy::List::new();
    headers.append("Accept: application/json, text/calendar")?;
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
        serde_json::from_str(&body).unwrap_or(JsonValue::String(body))
    } else {
        JsonValue::String(body)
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
        description = "Call a documented Party Hub API operation. Provide method and path from party_hub_get_documentation. If the operation has a request schema, supply body as a JSON value that matches that schema; do not send a string containing JSON."
    )]
    async fn party_hub_call_api(
        &self,
        Parameters(request): Parameters<ApiRequest>,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, McpError> {
        self.proxy_api_request(request, context).await
    }

    #[tool(
        description = "Read the Party Hub OpenAPI document to discover supported API routes, methods, request schemas, and descriptions."
    )]
    fn party_hub_get_documentation(&self) -> Result<CallToolResult, McpError> {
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
            .with_instructions("Every request to this MCP server requires a valid Party Hub author secret in the authorization header. Use party_hub_call_api for documented API operations and provide request schemas as JSON values. Call party_hub_get_documentation to discover methods, paths, and schemas.")
    }
}

#[cfg(test)]
mod tests {
    use super::{
        API_DOCUMENTATION, api_operation, base_url_authority, parse_api_operations,
        request_credential, valid_api_path,
    };
    use actix_web::{App, http::StatusCode, middleware, test, web};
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
    async fn only_bearer_author_tokens_can_access_mcp_routes() {
        let db_path = std::env::temp_dir().join(format!("party-hub-mcp-{}.db", Uuid::new_v4()));
        crate::db::prepare_db(db_path.to_str().unwrap()).unwrap();

        let conn = Connection::open(&db_path).unwrap();
        conn.execute(
            "INSERT INTO authors (id, name, author_secret_hash)
             VALUES ('author-1', 'Host', ?1)",
            [crate::db::hash_author_secret("author-secret")],
        )
        .unwrap();
        drop(conn);

        let pool = Pool::new(SqliteConnectionManager::file(&db_path)).unwrap();
        let app = test::init_service(
            App::new()
                .app_data(web::Data::new(pool.clone()))
                .wrap(middleware::from_fn(super::require_author))
                .route("/mcp/", web::get().to(|| async { "ok" })),
        )
        .await;

        let unauthorized =
            test::call_service(&app, test::TestRequest::get().uri("/mcp/").to_request()).await;
        assert_eq!(unauthorized.status(), StatusCode::UNAUTHORIZED);

        let invalid_token = test::call_service(
            &app,
            test::TestRequest::get()
                .uri("/mcp/")
                .insert_header((
                    "Authorization",
                    format!("{} {}", concat!("Be", "arer"), "not-an-author-secret"),
                ))
                .to_request(),
        )
        .await;
        assert_eq!(invalid_token.status(), StatusCode::UNAUTHORIZED);

        let cookie_only = test::call_service(
            &app,
            test::TestRequest::get()
                .uri("/mcp/")
                .cookie(actix_web::cookie::Cookie::new(
                    "auth_token",
                    "author-secret",
                ))
                .to_request(),
        )
        .await;
        assert_eq!(cookie_only.status(), StatusCode::UNAUTHORIZED);

        let valid = test::call_service(
            &app,
            test::TestRequest::get()
                .uri("/mcp/")
                .insert_header((
                    "Authorization",
                    format!("{} {}", concat!("Be", "arer"), "author-secret"),
                ))
                .to_request(),
        )
        .await;
        assert_eq!(valid.status(), StatusCode::OK);

        drop(pool);
        std::fs::remove_file(db_path).unwrap();
    }

    #[actix_web::test]
    async fn mcp_health_check_is_available_without_author_credentials() {
        let app = test::init_service(
            App::new()
                .wrap(middleware::from_fn(super::require_author))
                .route("/mcp/health", web::get().to(super::health)),
        )
        .await;

        let response = test::call_service(
            &app,
            test::TestRequest::get().uri("/mcp/health").to_request(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);

        let body: serde_json::Value = test::read_body_json(response).await;
        assert_eq!(body, serde_json::json!({"status": "healthy"}));
    }

    #[actix_web::test]
    async fn api_operations_are_parsed_from_the_openapi_document() {
        let operations = parse_api_operations(API_DOCUMENTATION).unwrap();
        assert!(operations.len() >= 20);
        assert!(api_operation(&operations, "POST", "/parties/party-1/guests/guest_1").is_some());
        assert!(api_operation(&operations, "POST", "/admin").is_none());
    }

    #[actix_web::test]
    async fn api_proxy_paths_reject_unsafe_paths() {
        assert!(valid_api_path("/parties/party-1/guests/guest_1"));
        assert!(!valid_api_path("/parties/../admin"));
        assert!(!valid_api_path("//example.com/api/parties"));
        assert!(!valid_api_path("/parties?secret=value"));
    }

    #[actix_web::test]
    async fn mcp_credentials_only_accept_the_authorization_header() {
        let request = test::TestRequest::default()
            .insert_header((
                "Authorization",
                format!("{} {}", concat!("Be", "arer"), "author-secret"),
            ))
            .to_http_request();
        assert_eq!(
            request_credential(&request).as_deref(),
            Some("author-secret")
        );

        let cookie = test::TestRequest::default()
            .cookie(actix_web::cookie::Cookie::new(
                "auth_token",
                "author-secret",
            ))
            .to_http_request();
        assert_eq!(request_credential(&cookie), None);
    }
}
