use std::time::Duration;

use reqwest::Client;
use serde::{Deserialize, Serialize};
use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use urlencoding::decode;

const SCOPES: &str = "https://www.googleapis.com/auth/youtube.upload https://www.googleapis.com/auth/youtube.readonly";
const KEYRING_SERVICE: &str = "youtube-merger";
const KEYRING_USER: &str = "google-oauth";
const KEYRING_CONFIG: &str = "google-oauth-config";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OAuthConfig {
    pub client_id: String,
    pub client_secret: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenBundle {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuthStatus {
    pub logged_in: bool,
    pub channel_title: Option<String>,
    pub oauth_configured: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct OAuthSettings {
    pub client_id: String,
    pub client_secret: String,
    pub configured: bool,
}

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct ChannelListResponse {
    items: Option<Vec<ChannelItem>>,
}

#[derive(Debug, Deserialize)]
struct ChannelItem {
    snippet: Option<ChannelSnippet>,
}

#[derive(Debug, Deserialize)]
struct ChannelSnippet {
    title: Option<String>,
}

pub fn get_oauth_settings() -> Result<OAuthSettings, String> {
    match load_oauth_config()? {
        Some(config) => Ok(OAuthSettings {
            client_id: config.client_id,
            client_secret: config.client_secret,
            configured: true,
        }),
        None => Ok(OAuthSettings {
            client_id: String::new(),
            client_secret: String::new(),
            configured: false,
        }),
    }
}

pub fn save_oauth_settings(config: OAuthConfig) -> Result<(), String> {
    let client_id = config.client_id.trim();
    let client_secret = config.client_secret.trim();
    if client_id.is_empty() || client_secret.is_empty() {
        return Err("client_id and client_secret required".into());
    }
    let entry = keyring::Entry::new(KEYRING_SERVICE, KEYRING_CONFIG).map_err(|e| e.to_string())?;
    entry
        .set_password(
            &serde_json::to_string(&OAuthConfig {
                client_id: client_id.to_string(),
                client_secret: client_secret.to_string(),
            })
            .map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())
}

fn load_oauth_config() -> Result<Option<OAuthConfig>, String> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, KEYRING_CONFIG).map_err(|e| e.to_string())?;
    match entry.get_password() {
        Ok(raw) => Ok(Some(serde_json::from_str(&raw).map_err(|e| e.to_string())?)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

fn require_oauth_config() -> Result<OAuthConfig, String> {
    load_oauth_config()?.ok_or_else(|| {
        "Google OAuth not configured. Open advanced settings and save Client ID and Secret.".into()
    })
}

fn load_tokens() -> Result<Option<TokenBundle>, String> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER).map_err(|e| e.to_string())?;
    match entry.get_password() {
        Ok(raw) => Ok(Some(serde_json::from_str(&raw).map_err(|e| e.to_string())?)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

fn save_tokens(tokens: &TokenBundle) -> Result<(), String> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER).map_err(|e| e.to_string())?;
    entry
        .set_password(&serde_json::to_string(tokens).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())
}

fn clear_tokens() -> Result<(), String> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER).map_err(|e| e.to_string())?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

async fn wait_oauth_code(port: u16) -> Result<String, String> {
    let listener = TcpListener::bind(format!("127.0.0.1:{port}"))
        .await
        .map_err(|e| e.to_string())?;

    loop {
        let (mut stream, _) = listener.accept().await.map_err(|e| e.to_string())?;
        let mut buf = vec![0u8; 8192];
        let n = stream.read(&mut buf).await.map_err(|e| e.to_string())?;
        let req = String::from_utf8_lossy(&buf[..n]);

        let Some(line) = req.lines().next() else {
            continue;
        };
        let Some(path) = line.split_whitespace().nth(1) else {
            continue;
        };

        if let Some(query) = path.split('?').nth(1) {
            for param in query.split('&') {
                if let Some(code) = param.strip_prefix("code=") {
                    let body = "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nConnection: close\r\n\r\n<html><body><h1>OK</h1><p>Close this tab.</p></body></html>";
                    stream.write_all(body.as_bytes()).await.ok();
                    stream.shutdown().await.ok();
                    return Ok(decode(code)
                        .map_err(|e| e.to_string())?
                        .into_owned());
                }
                if param.starts_with("error=") {
                    return Err(format!("OAuth error: {param}"));
                }
            }
        }
    }
}

pub async fn login(app: AppHandle) -> Result<(), String> {
    let config = require_oauth_config()?;
    let port = portpicker::pick_unused_port().ok_or("no free port")?;
    let redirect_uri = format!("http://127.0.0.1:{port}/oauth/callback");

    let auth_url = format!(
        "https://accounts.google.com/o/oauth2/v2/auth?client_id={}&redirect_uri={}&response_type=code&scope={}&access_type=offline&prompt=consent",
        urlencoding::encode(&config.client_id),
        urlencoding::encode(&redirect_uri),
        urlencoding::encode(SCOPES),
    );

    let code_task = wait_oauth_code(port);
    app.opener()
        .open_url(&auth_url, None::<&str>)
        .map_err(|e| e.to_string())?;

    let code = tokio::time::timeout(Duration::from_secs(300), code_task)
        .await
        .map_err(|_| "OAuth timeout".to_string())??;

    let client = Client::new();
    let token: TokenResponse = client
        .post("https://oauth2.googleapis.com/token")
        .form(&[
            ("code", code.as_str()),
            ("client_id", config.client_id.as_str()),
            ("client_secret", config.client_secret.as_str()),
            ("redirect_uri", redirect_uri.as_str()),
            ("grant_type", "authorization_code"),
        ])
        .send()
        .await
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;

    let expires_at = token.expires_in.map(|sec| chrono::Utc::now().timestamp() + sec - 60);

    save_tokens(&TokenBundle {
        access_token: token.access_token,
        refresh_token: token.refresh_token,
        expires_at,
    })
}

pub fn logout() -> Result<(), String> {
    clear_tokens()
}

pub async fn auth_status() -> Result<AuthStatus, String> {
    let oauth_configured = load_oauth_config()?.is_some();

    let Some(tokens) = load_tokens()? else {
        return Ok(AuthStatus {
            logged_in: false,
            channel_title: None,
            oauth_configured,
        });
    };

    match fetch_channel_title(&tokens.access_token).await {
        Ok(title) => Ok(AuthStatus {
            logged_in: true,
            channel_title: title,
            oauth_configured,
        }),
        Err(_) => Ok(AuthStatus {
            logged_in: tokens.refresh_token.is_some(),
            channel_title: None,
            oauth_configured,
        }),
    }
}

async fn fetch_channel_title(access_token: &str) -> Result<Option<String>, String> {
    let client = Client::new();
    let resp: ChannelListResponse = client
        .get("https://www.googleapis.com/youtube/v3/channels")
        .query(&[("part", "snippet"), ("mine", "true")])
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;

    Ok(resp
        .items
        .and_then(|items| items.into_iter().next())
        .and_then(|item| item.snippet)
        .and_then(|s| s.title))
}

pub async fn access_token(_app: &AppHandle) -> Result<String, String> {
    let mut tokens = load_tokens()?.ok_or("not logged in")?;
    let now = chrono::Utc::now().timestamp();

    if tokens.expires_at.map(|exp| now >= exp).unwrap_or(false) {
        let config = require_oauth_config()?;
        let refresh = tokens
            .refresh_token
            .as_ref()
            .ok_or("refresh token missing, login again")?;

        let client = Client::new();
        let refreshed: TokenResponse = client
            .post("https://oauth2.googleapis.com/token")
            .form(&[
                ("client_id", config.client_id.as_str()),
                ("client_secret", config.client_secret.as_str()),
                ("refresh_token", refresh.as_str()),
                ("grant_type", "refresh_token"),
            ])
            .send()
            .await
            .map_err(|e| e.to_string())?
            .json()
            .await
            .map_err(|e| e.to_string())?;

        tokens.access_token = refreshed.access_token;
        tokens.expires_at = refreshed.expires_in.map(|sec| now + sec - 60);
        if let Some(rt) = refreshed.refresh_token {
            tokens.refresh_token = Some(rt);
        }
        save_tokens(&tokens)?;
    }

    Ok(tokens.access_token)
}
