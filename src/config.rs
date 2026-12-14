use std::env;

#[derive(Clone, Debug)]
pub struct AppConfig {
    pub web_assets_path: String,
    pub sqlite_db_path: String,
    pub base_url: String,
    pub public_vapid_key: String,
    pub private_vapid_key: String,
    pub admin_token: String,
    pub smtp_server: Option<String>,
    pub smtp_username: Option<String>,
    pub smtp_password: Option<String>,
    pub smtp_from: Option<String>,
    pub mail_sendtype: MailSendType,
    pub port: u16,
    pub env_mode: Option<String>,
    pub mcp_enabled: bool,
}

#[derive(Clone, Debug)]
pub enum MailSendType {
    Auto,
    Client,
    Direct,
    Invalid(String),
}

impl AppConfig {
    pub fn from_env() -> Self {
        let env_mode = env_value("ENV");
        let web_assets_path = env_value("WEB_ASSETS_PATH").unwrap_or(String::from("."));
        let sqlite_db_path = env_value("SQLITE_DB_PATH").unwrap_or(String::from("party.db"));
        let safe_default_base_url = if env_mode.as_ref().is_some_and(|m| m == "DEV") {
            "http://localhost:8080".to_string()
        } else {
            "<base-url-here>".to_string()
        };
        let base_url = env_value("BASE_URL").unwrap_or(safe_default_base_url);
        let public_vapid_key = load_vapid_key("PUBLIC_VAPID_KEY", "PUBLIC_VAPID_KEY_PATH");
        let private_vapid_key = load_vapid_key("PRIVATE_VAPID_KEY", "PRIVATE_VAPID_KEY_PATH");
        let admin_token = env_value("ADMIN_TOKEN").unwrap_or_else(|| {
            let token = crate::admin::create_author_secret();
            println!(
                "WARNING: ADMIN_TOKEN is not set. A temporary admin token was generated: {token}.\n         To set up a new author, go to {base_url}/admin (with {token})\n         This token will change when the server restarts. Set ADMIN_TOKEN to a new long random string of characters to make it permanent and prevent access using stolen log files."
            );
            token
        });
        let smtp_server = env_value("SMTP_SERVER");
        let smtp_username = env_value("SMTP_USERNAME");
        let smtp_password = env_value("SMTP_PASSWORD");
        let smtp_from = env_value("SMTP_FROM");

        let mail_sendtype = match env_value("MAIL_SENDTYPE") {
            Some(value) => match value.as_str() {
                "client" => MailSendType::Client,
                "direct" => MailSendType::Direct,
                other => MailSendType::Invalid(other.to_string()),
            },
            None => MailSendType::Auto,
        };

        let port = env_value("PORT")
            .unwrap_or_else(|| "8080".to_string())
            .parse::<u16>()
            .unwrap_or(8080);

        let mcp_enabled = env_value("MCP_ENABLED").is_some_and(|value| parse_mcp_enabled(&value));

        Self {
            web_assets_path,
            sqlite_db_path,
            base_url,
            public_vapid_key,
            private_vapid_key,
            admin_token,
            smtp_server,
            smtp_username,
            smtp_password,
            smtp_from,
            mail_sendtype,
            port,
            env_mode,
            mcp_enabled,
        }
    }

    pub fn smtp_client_configured(&self) -> bool {
        self.smtp_server.is_some()
            && self.smtp_username.is_some()
            && self.smtp_password.is_some()
            && self.smtp_from.is_some()
    }

    pub fn smtp_direct_configured(&self) -> bool {
        self.smtp_from.is_some()
    }

    pub fn email_notifications_enabled(&self) -> bool {
        match &self.mail_sendtype {
            MailSendType::Client => self.smtp_client_configured(),
            MailSendType::Direct => self.smtp_direct_configured(),
            MailSendType::Auto => self.smtp_client_configured() || self.smtp_direct_configured(),
            MailSendType::Invalid(_) => {
                self.smtp_client_configured() || self.smtp_direct_configured()
            }
        }
    }

    pub fn page_path(&self, relative_path: &str) -> String {
        join_path(&self.web_assets_path, "pages", relative_path)
    }

    pub fn static_path(&self, relative_path: &str) -> String {
        join_path(&self.web_assets_path, "static", relative_path)
    }
}

fn parse_mcp_enabled(value: &str) -> bool {
    value.eq_ignore_ascii_case("true")
}

fn env_value(name: &str) -> Option<String> {
    env::var(name).ok().and_then(trim_non_empty)
}

fn trim_non_empty(value: String) -> Option<String> {
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_string())
}

fn load_vapid_key(key_env: &str, path_env: &str) -> String {
    let key = env_value(key_env).or_else(|| {
        env_value(path_env).map(|path| {
            std::fs::read_to_string(&path)
                .unwrap_or_else(|error| panic!("Failed to read VAPID key from {path}: {error}"))
        })
    });

    match key.map(|key| key.trim().to_string()) {
        Some(key) if !key.is_empty() => key,
        _ => {
            println!(
                "WARNING: No {key_env} or {path_env} found. Web push notifications are disabled."
            );
            String::new()
        }
    }
}

fn join_path(base_path: &str, directory: &str, relative_path: &str) -> String {
    let base_path = base_path.trim_end_matches('/');
    let relative_path = relative_path.trim_start_matches('/');

    if base_path.is_empty() {
        format!("/{}/{}", directory, relative_path)
    } else {
        format!("{}/{}/{}", base_path, directory, relative_path)
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_mcp_enabled, trim_non_empty};

    #[test]
    fn mcp_is_enabled_only_by_true() {
        assert!(parse_mcp_enabled("true"));
        assert!(parse_mcp_enabled("TRUE"));
        assert!(!parse_mcp_enabled("false"));
        assert!(!parse_mcp_enabled("1"));
        assert!(!parse_mcp_enabled(""));
    }

    #[test]
    fn environment_values_are_trimmed_and_empty_values_are_ignored() {
        assert_eq!(
            trim_non_empty(" value \n".to_string()),
            Some("value".to_string())
        );
        assert_eq!(trim_non_empty("".to_string()), None);
        assert_eq!(trim_non_empty(" \t\n".to_string()), None);
    }
}
