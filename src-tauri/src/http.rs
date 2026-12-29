use reqwest::{Client, Response};
use std::future::Future;
use std::time::Duration;

pub const USER_AGENT: &str = "LVLauncher/0.2.2";
const MAX_RETRIES: usize = 2;
const RETRY_DELAY_MS: u64 = 300;

pub fn build_client(no_proxy: bool) -> Result<Client, String> {
    let mut builder = Client::builder()
        .user_agent(USER_AGENT)
        .pool_idle_timeout(Duration::from_secs(10))
        .tcp_keepalive(Duration::from_secs(15))
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30));

    if no_proxy {
        builder = builder.no_proxy();
    }

    builder
        .build()
        .map_err(|e| format!("Ошибка создания HTTP-клиента: {}", e))
}

pub fn is_retryable_error(err: &reqwest::Error) -> bool {
    err.is_timeout() || err.is_connect() || err.is_request() || err.is_body()
}

/// Sends an HTTP request with retry and automatic `.no_proxy()` fallback
/// to handle VPN toggles and stale system proxy settings.
pub async fn send_with_fallback<F, Fut>(mut make_req: F) -> Result<Response, String>
where
    F: FnMut(Client) -> Fut,
    Fut: Future<Output = Result<Response, reqwest::Error>>,
{
    let mut last_err: Option<reqwest::Error> = None;

    for no_proxy in [false, true] {
        let client = build_client(no_proxy)?;
        for attempt in 0..=MAX_RETRIES {
            match make_req(client.clone()).await {
                Ok(resp) => return Ok(resp),
                Err(err) => {
                    let retryable = is_retryable_error(&err);
                    last_err = Some(err);
                    if !retryable {
                        break;
                    }
                    if attempt < MAX_RETRIES {
                        tokio::time::sleep(Duration::from_millis(RETRY_DELAY_MS)).await;
                    }
                }
            }
        }
        // If error was not retryable (e.g. invalid URL), don't bother retrying with no_proxy
        if let Some(ref e) = last_err {
            if !is_retryable_error(e) {
                break;
            }
        }
    }

    Err(last_err
        .map(|e| e.to_string())
        .unwrap_or_else(|| "Неизвестная сетевая ошибка".to_string()))
}
