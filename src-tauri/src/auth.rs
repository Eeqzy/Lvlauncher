use crate::config::{load_config_inner, save_config_inner, LauncherConfig};
use md5::{Digest, Md5};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager, Url, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_opener::OpenerExt;
use tokio::sync::oneshot;

/// Official Minecraft Launcher Azure/MSA Client ID.
pub const DEFAULT_MS_CLIENT_ID: &str = "00000000402b5328";
const OAUTH_WINDOW_LABEL: &str = "ms-oauth";

const MS_AUTHORIZE_URL: &str = "https://login.live.com/oauth20_authorize.srf";
const MS_TOKEN_URL: &str = "https://login.live.com/oauth20_token.srf";
const MS_REDIRECT_URI: &str = "https://login.live.com/oauth20_desktop.srf";
const MS_SCOPE: &str = "service::user.auth.xboxlive.com::MBI_SSL";

const XBL_AUTH_URL: &str = "https://user.auth.xboxlive.com/user/authenticate";
const XSTS_AUTH_URL: &str = "https://xsts.auth.xboxlive.com/xsts/authorize";
const MC_LOGIN_URL: &str = "https://api.minecraftservices.com/authentication/login_with_xbox";
const MC_PROFILE_URL: &str = "https://api.minecraftservices.com/minecraft/profile";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Account {
    pub username: String,
    pub uuid: String,
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub account_type: String,
}

#[derive(Debug, Deserialize)]
struct MsTokenResponse {
    access_token: Option<String>,
    refresh_token: Option<String>,
    error: Option<String>,
    error_description: Option<String>,
}

#[derive(Debug, Deserialize)]
struct XboxAuthResponse {
    #[serde(rename = "Token")]
    token: String,
    #[serde(rename = "DisplayClaims")]
    display_claims: XboxDisplayClaims,
}

#[derive(Debug, Deserialize)]
struct XboxDisplayClaims {
    xui: Vec<XboxXui>,
}

#[derive(Debug, Deserialize)]
struct XboxXui {
    uhs: String,
}

#[derive(Debug, Deserialize)]
struct McLoginResponse {
    access_token: String,
}

#[derive(Debug, Deserialize)]
struct McProfileResponse {
    id: String,
    name: String,
}

fn build_client() -> Result<Client, String> {
    crate::http::build_client(false)
}

fn generate_offline_uuid(username: &str) -> String {
    let mut hasher = Md5::new();
    hasher.update(format!("OfflinePlayer:{}", username).as_bytes());
    let mut bytes: [u8; 16] = hasher.finalize().into();

    // RFC 4122 version 3 (MD5) & variant 1
    bytes[6] = (bytes[6] & 0x0f) | 0x30;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;

    let h = hex::encode(bytes);
    format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    )
}

fn upsert_account_and_save(account: &Account, app_handle: &AppHandle) -> Result<(), String> {
    let mut config = load_config_inner(app_handle)?;
    if let Some(existing) = config.accounts.iter_mut().find(|a| a.uuid == account.uuid) {
        *existing = account.clone();
    } else {
        config.accounts.push(account.clone());
    }
    config.active_account_uuid = Some(account.uuid.clone());
    save_config_inner(&config, app_handle)
}

fn resolve_client_id(client_id: Option<String>) -> String {
    let trimmed = client_id.unwrap_or_default();
    let trimmed = trimmed.trim();
    if trimmed.is_empty() {
        DEFAULT_MS_CLIENT_ID.to_string()
    } else {
        trimmed.to_string()
    }
}

fn build_authorize_url(client_id: &str) -> Result<Url, String> {
    let mut url = Url::parse(MS_AUTHORIZE_URL)
        .map_err(|e| format!("Некорректный URL авторизации Microsoft: {}", e))?;
    url.query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("response_type", "code")
        .append_pair("redirect_uri", MS_REDIRECT_URI)
        .append_pair("scope", MS_SCOPE)
        .append_pair("display", "touch");
    Ok(url)
}

fn extract_oauth_code(input: &str) -> Result<String, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("Вставьте ссылку после входа или код авторизации Microsoft".to_string());
    }

    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        let parsed = Url::parse(trimmed)
            .map_err(|e| format!("Некорректный URL авторизации: {}", e))?;
        let mut code: Option<String> = None;
        let mut error: Option<String> = None;
        let mut error_description: Option<String> = None;

        for (key, value) in parsed.query_pairs() {
            match key.as_ref() {
                "code" => code = Some(value.into_owned()),
                "error" => error = Some(value.into_owned()),
                "error_description" => error_description = Some(value.into_owned()),
                _ => {}
            }
        }

        if let Some(c) = code.filter(|v| !v.trim().is_empty()) {
            return Ok(c);
        }
        if let Some(err) = error {
            let desc = error_description.unwrap_or_default();
            return Err(format!(
                "Авторизация Microsoft отклонена ({}): {}",
                err, desc
            ));
        }
        return Err("В ссылке не найден параметр code=".to_string());
    }

    if trimmed.contains("code=") {
        let fake_url = format!("https://login.live.com/oauth20_desktop.srf?{}", trimmed.trim_start_matches('?'));
        if let Ok(parsed) = Url::parse(&fake_url) {
            for (key, value) in parsed.query_pairs() {
                if key == "code" && !value.trim().is_empty() {
                    return Ok(value.into_owned());
                }
            }
        }
    }

    Ok(trimmed.to_string())
}

fn validate_external_url(url: &Url) -> Result<(), String> {
    match url.scheme() {
        "https" | "http" => Ok(()),
        other => Err(format!("Запрещённая схема URL: {}", other)),
    }
}

async fn exchange_authorization_code(
    _client: &Client,
    client_id: &str,
    code: &str,
) -> Result<(String, Option<String>), String> {
    let cid = client_id.to_string();
    let code_owned = code.to_string();
    let token_resp: MsTokenResponse = crate::http::send_with_fallback(|c| {
        let cid = cid.clone();
        let code_owned = code_owned.clone();
        async move {
            c.post(MS_TOKEN_URL)
                .header(reqwest::header::ACCEPT, "application/json")
                .form(&[
                    ("grant_type", "authorization_code"),
                    ("client_id", cid.as_str()),
                    ("code", code_owned.as_str()),
                    ("redirect_uri", MS_REDIRECT_URI),
                    ("scope", MS_SCOPE),
                ])
                .send()
                .await
        }
    })
    .await
    .map_err(|e| format!("Ошибка обмена кода Microsoft: {}", e))?
    .json()
    .await
    .map_err(|e| format!("Ошибка разбора ответа токена Microsoft: {}", e))?;

    if let Some(access) = token_resp.access_token {
        return Ok((access, token_resp.refresh_token));
    }

    let err = token_resp.error.unwrap_or_else(|| "unknown".to_string());
    let desc = token_resp.error_description.unwrap_or_default();
    Err(format!("Ошибка токена Microsoft ({}): {}", err, desc))
}

async fn refresh_ms_token(
    _client: &Client,
    client_id: &str,
    refresh_token: &str,
) -> Result<(String, Option<String>), String> {
    let cid = client_id.to_string();
    let rt = refresh_token.to_string();
    let token_resp: MsTokenResponse = crate::http::send_with_fallback(|c| {
        let cid = cid.clone();
        let rt = rt.clone();
        async move {
            c.post(MS_TOKEN_URL)
                .header(reqwest::header::ACCEPT, "application/json")
                .form(&[
                    ("grant_type", "refresh_token"),
                    ("client_id", cid.as_str()),
                    ("refresh_token", rt.as_str()),
                    ("redirect_uri", MS_REDIRECT_URI),
                    ("scope", MS_SCOPE),
                ])
                .send()
                .await
        }
    })
    .await
    .map_err(|e| format!("Ошибка обновления токена Microsoft: {}", e))?
    .json()
    .await
    .map_err(|e| format!("Ошибка разбора refresh-токена Microsoft: {}", e))?;

    if let Some(access) = token_resp.access_token {
        // Prefer newly issued refresh token; fall back to the previous one.
        let next_refresh = token_resp
            .refresh_token
            .or_else(|| Some(refresh_token.to_string()));
        return Ok((access, next_refresh));
    }

    let err = token_resp.error.unwrap_or_else(|| "unknown".to_string());
    let desc = token_resp.error_description.unwrap_or_default();
    Err(format!(
        "Не удалось обновить токен Microsoft ({}): {}",
        err, desc
    ))
}

async fn minecraft_login_chain(
    _client: &Client,
    ms_access_token: &str,
    ms_refresh_token: Option<String>,
) -> Result<Account, String> {
    // Xbox Live authentication (official launcher uses d= prefix)
    let xbl_body = json!({
        "Properties": {
            "AuthMethod": "RPS",
            "SiteName": "user.auth.xboxlive.com",
            "RpsTicket": format!("d={}", ms_access_token)
        },
        "RelyingParty": "http://auth.xboxlive.com",
        "TokenType": "JWT"
    });
    let xbl_resp: XboxAuthResponse = crate::http::send_with_fallback(|c| {
        let body = xbl_body.clone();
        async move { c.post(XBL_AUTH_URL).json(&body).send().await }
    })
    .await
    .map_err(|e| format!("Ошибка авторизации Xbox Live: {}", e))?
    .error_for_status()
    .map_err(|e| format!("Xbox Live вернул ошибку: {}", e))?
    .json()
    .await
    .map_err(|e| format!("Ошибка разбора ответа Xbox Live: {}", e))?;

    let uhs = xbl_resp
        .display_claims
        .xui
        .first()
        .ok_or("В ответе Xbox Live отсутствует uhs")?
        .uhs
        .clone();

    // XSTS token
    let xsts_body = json!({
        "Properties": {
            "SandboxId": "RETAIL",
            "UserTokens": [xbl_resp.token]
        },
        "RelyingParty": "rp://api.minecraftservices.com/",
        "TokenType": "JWT"
    });
    let xsts_resp: XboxAuthResponse = crate::http::send_with_fallback(|c| {
        let body = xsts_body.clone();
        async move { c.post(XSTS_AUTH_URL).json(&body).send().await }
    })
    .await
    .map_err(|e| format!("Ошибка авторизации XSTS: {}", e))?
    .error_for_status()
    .map_err(|e| format!("XSTS вернул ошибку: {}", e))?
    .json()
    .await
    .map_err(|e| format!("Ошибка разбора ответа XSTS: {}", e))?;

    // Minecraft Services login
    let mc_login_body = json!({
        "identityToken": format!("XBL3.0 x={};{}", uhs, xsts_resp.token)
    });
    let mc_login: McLoginResponse = crate::http::send_with_fallback(|c| {
        let body = mc_login_body.clone();
        async move { c.post(MC_LOGIN_URL).json(&body).send().await }
    })
    .await
    .map_err(|e| format!("Ошибка входа в Minecraft Services: {}", e))?
    .error_for_status()
    .map_err(|e| format!("Minecraft Services вернул ошибку: {}", e))?
    .json()
    .await
    .map_err(|e| format!("Ошибка разбора ответа Minecraft Services: {}", e))?;

    // Fetch Minecraft profile
    let mc_token = mc_login.access_token.clone();
    let profile: McProfileResponse = crate::http::send_with_fallback(|c| {
        let tok = mc_token.clone();
        async move { c.get(MC_PROFILE_URL).bearer_auth(&tok).send().await }
    })
    .await
    .map_err(|e| format!("Ошибка получения профиля Minecraft: {}", e))?
    .error_for_status()
    .map_err(|e| {
        format!(
            "Профиль Minecraft недоступен (возможно, игра не куплена): {}",
            e
        )
    })?
    .json()
    .await
    .map_err(|e| format!("Ошибка разбора профиля Minecraft: {}", e))?;

    Ok(Account {
        username: profile.name,
        uuid: profile.id,
        access_token: mc_login.access_token,
        refresh_token: ms_refresh_token,
        account_type: "microsoft".to_string(),
    })
}

#[tauri::command]
pub fn add_offline_account(username: String, app_handle: AppHandle) -> Result<Account, String> {
    let trimmed = username.trim();
    if trimmed.is_empty() {
        return Err("Имя пользователя не может быть пустым".to_string());
    }
    if !(3..=16).contains(&trimmed.len())
        || !trimmed.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err("Никнейм должен содержать от 3 до 16 латинских букв, цифр или _".to_string());
    }

    let account = Account {
        username: trimmed.to_string(),
        uuid: generate_offline_uuid(trimmed),
        access_token: "0".to_string(),
        refresh_token: None,
        account_type: "offline".to_string(),
    };

    upsert_account_and_save(&account, &app_handle)?;
    Ok(account)
}

/// Refreshes a Microsoft account using its stored refresh_token.
#[tauri::command]
pub async fn refresh_microsoft_account(
    uuid: String,
    app_handle: AppHandle,
    client_id: Option<String>,
) -> Result<Account, String> {
    let config = load_config_inner(&app_handle)?;
    let existing = config
        .accounts
        .iter()
        .find(|a| a.uuid == uuid && a.account_type == "microsoft")
        .cloned()
        .ok_or_else(|| format!("Microsoft-аккаунт {} не найден", uuid))?;

    let refresh = existing
        .refresh_token
        .as_deref()
        .filter(|t| !t.is_empty())
        .ok_or_else(|| "У аккаунта нет refresh_token — войдите снова".to_string())?;

    let client_id = resolve_client_id(client_id);
    let http = build_client()?;
    let (ms_access, ms_refresh) = refresh_ms_token(&http, &client_id, refresh).await?;
    let account = minecraft_login_chain(&http, &ms_access, ms_refresh).await?;
    upsert_account_and_save(&account, &app_handle)?;
    Ok(account)
}

#[tauri::command]
pub fn remove_account(uuid: String, app_handle: AppHandle) -> Result<LauncherConfig, String> {
    let mut config = load_config_inner(&app_handle)?;
    config.accounts.retain(|a| a.uuid != uuid);

    if config.active_account_uuid.as_deref() == Some(uuid.as_str()) {
        config.active_account_uuid = config.accounts.first().map(|a| a.uuid.clone());
    }

    save_config_inner(&config, &app_handle)?;
    Ok(config)
}

fn is_ms_redirect_url(url: &Url) -> bool {
    let host = url.host_str().unwrap_or("");
    let is_live = host.eq_ignore_ascii_case("login.live.com")
        || host.eq_ignore_ascii_case("live.com")
        || host.eq_ignore_ascii_case("www.live.com");
    url.scheme() == "https" && is_live && url.path().contains("oauth20_desktop.srf")
}

/// Instant Microsoft OAuth inside an embedded Tauri WebView window.
#[tauri::command]
pub async fn start_microsoft_oauth(
    app_handle: AppHandle,
    client_id: Option<String>,
) -> Result<Account, String> {
    let client_id = resolve_client_id(client_id);
    let auth_url = build_authorize_url(&client_id)?;

    if let Some(existing) = app_handle.get_webview_window(OAUTH_WINDOW_LABEL) {
        let _ = existing.close();
    }

    let (tx, rx) = oneshot::channel::<Result<String, String>>();
    let tx = Arc::new(Mutex::new(Some(tx)));
    let handled = Arc::new(AtomicBool::new(false));

    let nav_tx = Arc::clone(&tx);
    let nav_handled = Arc::clone(&handled);
    let nav_app = app_handle.clone();

    let window = WebviewWindowBuilder::new(
        &app_handle,
        OAUTH_WINDOW_LABEL,
        WebviewUrl::External(auth_url),
    )
    .title("Вход Microsoft — LVLauncher")
    .incognito(true)
    .inner_size(520.0, 680.0)
    .center()
    .resizable(true)
    .on_navigation(move |url| {
        if !is_ms_redirect_url(url) {
            return true;
        }
        if nav_handled.swap(true, Ordering::SeqCst) {
            return false;
        }

        let result = extract_oauth_code(url.as_str());
        if let Some(sender) = nav_tx.lock().ok().and_then(|mut g| g.take()) {
            let _ = sender.send(result);
        }
        if let Some(win) = nav_app.get_webview_window(OAUTH_WINDOW_LABEL) {
            let _ = win.close();
        }
        false
    })
    .build()
    .map_err(|e| format!("Не удалось открыть окно входа Microsoft: {}", e))?;

    let close_tx = Arc::clone(&tx);
    let close_handled = Arc::clone(&handled);
    window.on_window_event(move |event| {
        if matches!(event, WindowEvent::Destroyed) && !close_handled.swap(true, Ordering::SeqCst) {
            if let Some(sender) = close_tx.lock().ok().and_then(|mut g| g.take()) {
                let _ = sender.send(Err("Вход отменён пользователем".to_string()));
            }
        }
    });

    let auth_code = rx
        .await
        .map_err(|_| "Окно входа Microsoft было закрыто".to_string())??;

    let http = build_client()?;
    let (ms_access, ms_refresh) =
        exchange_authorization_code(&http, &client_id, &auth_code).await?;
    let account = minecraft_login_chain(&http, &ms_access, ms_refresh).await?;
    upsert_account_and_save(&account, &app_handle)?;
    Ok(account)
}

/// Opens the Microsoft OAuth flow in system browser
#[tauri::command]
pub async fn open_microsoft_oauth_browser(
    app_handle: AppHandle,
    client_id: Option<String>,
) -> Result<(), String> {
    let client_id = resolve_client_id(client_id);
    let auth_url = build_authorize_url(&client_id)?;
    validate_external_url(&auth_url)?;

    if let Err(e) = app_handle.opener().open_url(auth_url.as_str(), None::<&str>) {
        return Err(format!("Не удалось открыть системный браузер: {}", e));
    }

    Ok(())
}

/// Completes the Microsoft OAuth flow after user authorization (accepts redirect URL or raw code)
#[tauri::command]
pub async fn complete_microsoft_oauth(
    app_handle: AppHandle,
    code: String,
    client_id: Option<String>,
) -> Result<Account, String> {
    let client_id = resolve_client_id(client_id);
    let auth_code = extract_oauth_code(&code)?;

    let http = build_client()?;
    let (ms_access, ms_refresh) =
        exchange_authorization_code(&http, &client_id, &auth_code).await?;
    let account = minecraft_login_chain(&http, &ms_access, ms_refresh).await?;
    upsert_account_and_save(&account, &app_handle)?;

    Ok(account)
}

#[tauri::command]
pub fn set_active_account(uuid: String, app_handle: AppHandle) -> Result<LauncherConfig, String> {
    let mut config = load_config_inner(&app_handle)?;
    if !config.accounts.iter().any(|a| a.uuid == uuid) {
        return Err(format!("Аккаунт с UUID {} не найден", uuid));
    }
    config.active_account_uuid = Some(uuid);
    save_config_inner(&config, &app_handle)?;
    Ok(config)
}