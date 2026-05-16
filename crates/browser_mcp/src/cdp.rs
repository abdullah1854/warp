//! Thin wrapper around `chromiumoxide` that owns a single browser process and
//! a single default page reused across MCP tool calls.

use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use chromiumoxide::browser::{Browser, BrowserConfig as CdpBrowserConfig};
use chromiumoxide::cdp::browser_protocol::page::{
    CaptureScreenshotFormat, GetNavigationHistoryParams, NavigateToHistoryEntryParams, Viewport,
};
use chromiumoxide::page::ScreenshotParams;
use chromiumoxide::Page;
use futures::StreamExt;
use tokio::sync::Mutex;
use tokio::task::JoinHandle;
use tokio::time::{sleep, Instant};

use crate::tools::{ImageFormat, ScreenshotRegion, WaitUntil};
use crate::BrowserConfig;

const NO_SANDBOX_ENV: &str = "WARP_BROWSER_MCP_NO_SANDBOX";

fn no_sandbox_enabled() -> bool {
    matches!(std::env::var(NO_SANDBOX_ENV).as_deref(), Ok("1"))
}

/// One headless browser process plus a single default page reused across tool
/// calls so cookies and navigation history persist within an agent session.
///
/// The `chromiumoxide::Browser` API requires a long-lived task to drain the
/// `Handler` stream; otherwise the protocol pump stalls and every page call
/// hangs. We spawn that task in [`Self::launch`] and keep the JoinHandle so
/// it stays alive until [`Self::close`].
pub struct BrowserSession {
    browser: Browser,
    page: Page,
    handler_task: JoinHandle<()>,
}

impl BrowserSession {
    pub async fn launch(config: BrowserConfig) -> anyhow::Result<Self> {
        let mut builder = CdpBrowserConfig::builder();
        if let Some(path) = config.chrome_path {
            builder = builder.chrome_executable(path);
        }
        if let Some(dir) = config.profile_dir {
            builder = builder.user_data_dir(dir);
        }
        if config.headed {
            builder = builder.with_head();
        }
        builder = builder.arg("--disable-dev-shm-usage").arg("--disable-gpu");
        if no_sandbox_enabled() {
            builder = builder.no_sandbox();
        }

        let cdp_config = builder
            .build()
            .map_err(|e| anyhow::anyhow!("invalid browser config: {e}"))?;

        let (browser, mut handler) = Browser::launch(cdp_config)
            .await
            .context("failed to launch headless browser")?;

        let handler_task = tokio::spawn(async move {
            while let Some(res) = handler.next().await {
                if res.is_err() {
                    break;
                }
            }
        });

        let page = browser
            .new_page("about:blank")
            .await
            .context("failed to open initial page")?;

        Ok(Self {
            browser,
            page,
            handler_task,
        })
    }

    pub fn page(&self) -> &Page {
        &self.page
    }

    pub async fn close(mut self) -> anyhow::Result<()> {
        let _ = self.browser.close().await;
        let _ = self.browser.wait().await;
        self.handler_task.abort();
        Ok(())
    }
}

/// Shared session container. Lazy-launched on the first tool call so the MCP
/// server starts up instantly even when Chrome is missing — the failure
/// surfaces only when an agent actually requests a browser action.
#[derive(Clone, Default)]
pub struct SharedSession {
    inner: Arc<Mutex<Option<BrowserSession>>>,
}

impl SharedSession {
    pub fn new() -> Self {
        Self::default()
    }

    /// Run a closure with the live page, launching the browser on first use.
    ///
    /// The shared page is intentionally serialized for the full operation. MCP
    /// hosts can dispatch tool calls concurrently, but interleaving navigate,
    /// screenshot, DOM reads, and clicks on one tab would make results depend on
    /// timing rather than the requested tool order.
    pub async fn with_page<F, Fut, T>(&self, config: &BrowserConfig, f: F) -> anyhow::Result<T>
    where
        F: FnOnce(Page) -> Fut,
        Fut: std::future::Future<Output = anyhow::Result<T>>,
    {
        let mut guard = self.inner.lock().await;
        if guard.is_none() {
            *guard = Some(BrowserSession::launch(config.clone()).await?);
        }
        let page = guard.as_ref().unwrap().page().clone();
        f(page).await
    }
}

/// Encode raw image bytes as base64 for transport.
pub fn encode_screenshot(bytes: Vec<u8>, format: ImageFormat) -> (String, ImageFormat) {
    use base64::Engine as _;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    (b64, format)
}

/// Translate our [`ImageFormat`] into chromiumoxide's CDP format enum.
pub fn cdp_format(fmt: ImageFormat) -> CaptureScreenshotFormat {
    match fmt {
        ImageFormat::Png => CaptureScreenshotFormat::Png,
        ImageFormat::Jpeg => CaptureScreenshotFormat::Jpeg,
    }
}

/// Build [`ScreenshotParams`] from tool args.
pub fn screenshot_params(
    full_page: bool,
    format: ImageFormat,
    quality: Option<u8>,
    region: Option<ScreenshotRegion>,
) -> ScreenshotParams {
    let mut b = ScreenshotParams::builder()
        .format(cdp_format(format))
        .full_page(full_page);
    if let (ImageFormat::Jpeg, Some(q)) = (format, quality) {
        b = b.quality(q.min(100) as i64);
    }
    if let Some(region) = region {
        let clip = Viewport::builder()
            .x(region.x)
            .y(region.y)
            .width(region.w.max(0.0))
            .height(region.h.max(0.0))
            .scale(1.0)
            .build()
            .expect("all viewport fields are set");
        b = b.full_page(false).clip(clip);
    }
    b.build()
}

pub async fn current_page_url(page: &Page) -> anyhow::Result<String> {
    Ok(page
        .url()
        .await?
        .unwrap_or_else(|| "about:blank".to_string()))
}

pub async fn wait_for_document_ready(
    page: &Page,
    wait_until: WaitUntil,
    timeout: Duration,
) -> anyhow::Result<()> {
    let timeout_ms = timeout.as_millis() as u64;
    let ready: bool = page
        .evaluate(wait_for_document_ready_script(wait_until, timeout_ms).as_str())
        .await?
        .into_value()
        .unwrap_or(false);
    if !ready {
        anyhow::bail!(
            "timed out waiting for page lifecycle state {}",
            wait_until.as_str()
        );
    }
    Ok(())
}

pub async fn navigate_history(page: &Page, delta: i64) -> anyhow::Result<String> {
    let history = page
        .execute(GetNavigationHistoryParams::default())
        .await?
        .result;
    let target_index = history_target_index(history.current_index, history.entries.len(), delta)?;
    let target_entry = &history.entries[target_index];
    let target_url = target_entry.url.clone();
    page.execute(NavigateToHistoryEntryParams::new(target_entry.id))
        .await?;
    wait_for_page_url(page, &target_url, DEFAULT_WAIT_TIMEOUT).await
}

fn history_target_index(
    current_index: i64,
    entry_count: usize,
    delta: i64,
) -> anyhow::Result<usize> {
    let target_index = current_index + delta;
    if target_index < 0 || target_index as usize >= entry_count {
        anyhow::bail!("no browser history entry in that direction");
    }
    Ok(target_index as usize)
}

async fn wait_for_page_url(
    page: &Page,
    expected_url: &str,
    timeout: Duration,
) -> anyhow::Result<String> {
    let deadline = Instant::now() + timeout;
    loop {
        let url = current_page_url(page).await?;
        if url == expected_url {
            return Ok(url);
        }
        if Instant::now() >= deadline {
            anyhow::bail!(
                "timed out waiting for browser history navigation to {expected_url}; current URL is {url}"
            );
        }
        sleep(Duration::from_millis(50)).await;
    }
}

pub fn wait_for_document_ready_script(wait_until: WaitUntil, timeout_ms: u64) -> String {
    let ready_states = match wait_until {
        WaitUntil::DomContentLoaded => r#"["interactive", "complete"]"#,
        WaitUntil::Load => r#"["complete"]"#,
    };

    format!(
        r#"
        (async () => {{
            const readyStates = new Set({ready_states});
            if (readyStates.has(document.readyState)) return true;
            return await new Promise(resolve => {{
                const timeout = setTimeout(() => {{
                    cleanup();
                    resolve(false);
                }}, {timeout_ms});
                const check = () => {{
                    if (!readyStates.has(document.readyState)) return;
                    cleanup();
                    resolve(true);
                }};
                const cleanup = () => {{
                    clearTimeout(timeout);
                    document.removeEventListener('readystatechange', check);
                    window.removeEventListener('load', check);
                }};
                document.addEventListener('readystatechange', check);
                window.addEventListener('load', check);
            }});
        }})()
        "#
    )
}

/// JS-side wait_for_selector. Cheaper than round-tripping `find_element` in a
/// Rust-side polling loop because the wait runs inside the page.
pub fn wait_for_selector_script(selector: &str, timeout_ms: u64) -> String {
    // Selector and timeout are inlined as JSON literals to dodge quoting bugs.
    format!(
        r#"
        (async () => {{
            const sel = {sel};
            const deadline = Date.now() + {timeout_ms};
            while (!document.querySelector(sel)) {{
                if (Date.now() > deadline) return false;
                await new Promise(r => setTimeout(r, 50));
            }}
            return true;
        }})()
        "#,
        sel = serde_json::Value::String(selector.to_string()),
        timeout_ms = timeout_ms,
    )
}

/// Default timeout for waits when callers do not specify one.
pub const DEFAULT_WAIT_TIMEOUT: Duration = Duration::from_secs(10);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::ScreenshotRegion;

    #[test]
    fn screenshot_region_sets_cdp_clip_and_disables_full_page() {
        let params = screenshot_params(
            true,
            ImageFormat::Png,
            None,
            Some(ScreenshotRegion {
                x: 10.0,
                y: 20.0,
                w: 300.0,
                h: 200.0,
            }),
        );

        let clip = params
            .cdp_params
            .clip
            .expect("region should become CDP clip");
        assert_eq!(clip.x, 10.0);
        assert_eq!(clip.y, 20.0);
        assert_eq!(clip.width, 300.0);
        assert_eq!(clip.height, 200.0);
        assert_eq!(clip.scale, 1.0);
        assert_ne!(params.cdp_params.capture_beyond_viewport, Some(true));
    }

    #[test]
    fn document_ready_script_matches_requested_lifecycle() {
        let dom_ready = wait_for_document_ready_script(WaitUntil::DomContentLoaded, 250);
        assert!(dom_ready.contains(r#"["interactive", "complete"]"#));

        let load_ready = wait_for_document_ready_script(WaitUntil::Load, 250);
        assert!(load_ready.contains(r#"["complete"]"#));
        assert!(!load_ready.contains("interactive"));
    }

    #[test]
    fn jpeg_quality_is_clamped_to_cdp_range() {
        let params = screenshot_params(false, ImageFormat::Jpeg, Some(250), None);
        assert_eq!(params.cdp_params.quality, Some(100));
    }

    #[test]
    fn history_target_index_moves_within_bounds() {
        assert_eq!(history_target_index(1, 3, -1).unwrap(), 0);
        assert_eq!(history_target_index(1, 3, 1).unwrap(), 2);
        assert!(history_target_index(0, 3, -1).is_err());
        assert!(history_target_index(2, 3, 1).is_err());
    }
}
