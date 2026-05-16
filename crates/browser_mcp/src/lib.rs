//! Bundled MCP server that exposes a headless Chromium browser to Warp's AI
//! agents (and any other MCP-speaking client: Claude Code, Codex CLI, etc.).
//!
//! See `specs/browser-mcp/TECH.md` for the design and rollout plan.

use std::path::PathBuf;
use std::time::Duration;

use rmcp::{
    handler::server::{
        router::tool::ToolRouter,
        wrapper::{Json, Parameters},
    },
    model::{Content, Implementation, IntoContents, ServerCapabilities, ServerInfo},
    tool, tool_handler, tool_router,
    transport::stdio,
    ErrorData as McpError, ServerHandler, ServiceExt,
};
use serde_json::Value;

pub mod cdp;
pub mod tools;

use crate::cdp::{
    current_page_url, encode_screenshot, navigate_history, screenshot_params,
    wait_for_document_ready, wait_for_selector_script, SharedSession, DEFAULT_WAIT_TIMEOUT,
};
use crate::tools::{
    ClickArgs, EvalJsArgs, EvalJsResult, ImageFormat, NavigateArgs, NavigateResult,
    NavigationResult, OkResult, ReadDomArgs, ReadDomResult, ScreenshotArgs, TypeTextArgs,
    WaitForSelectorArgs,
};

/// Multi-content wrapper for tools that need to return both an image and a
/// text summary. The blanket `IntoCallToolResult for T: IntoContents` impl
/// in rmcp picks this up just like the built-in `Json` wrapper.
struct MultiContent(Vec<Content>);

impl IntoContents for MultiContent {
    fn into_contents(self) -> Vec<Content> {
        self.0
    }
}

fn image_format_mime(format: ImageFormat) -> &'static str {
    match format {
        ImageFormat::Png => "image/png",
        ImageFormat::Jpeg => "image/jpeg",
    }
}

/// Configuration for spawning the underlying browser process.
#[derive(Debug, Clone, Default)]
pub struct BrowserConfig {
    /// Optional explicit path to a Chrome/Chromium executable. When `None`,
    /// `chromiumoxide` falls back to its default discovery (the `CHROME`
    /// env var, then standard install locations, then PATH).
    pub chrome_path: Option<PathBuf>,
    /// Persisted user-data dir. `None` = ephemeral profile per session.
    pub profile_dir: Option<PathBuf>,
    /// Run with a visible window (default: headless).
    pub headed: bool,
}

/// MCP server handle. Cloneable because rmcp dispatches each request on a
/// task that holds its own copy.
#[derive(Clone)]
pub struct BrowserMcpServer {
    // Held for rmcp's generated router implementation.
    #[allow(dead_code)]
    tool_router: ToolRouter<Self>,
    state: SharedSession,
    config: BrowserConfig,
}

impl BrowserMcpServer {
    pub fn new(config: BrowserConfig) -> Self {
        Self {
            tool_router: Self::tool_router(),
            state: SharedSession::new(),
            config,
        }
    }
}

#[tool_router]
impl BrowserMcpServer {
    #[tool(description = "Navigate the browser to a URL and wait for load.")]
    async fn navigate(
        &self,
        Parameters(args): Parameters<NavigateArgs>,
    ) -> Result<Json<NavigateResult>, McpError> {
        let result = self
            .state
            .with_page(&self.config, |page| async move {
                let wait_until = args.wait_until.unwrap_or_default();
                page.goto(args.url.as_str()).await?;
                wait_for_document_ready(&page, wait_until, DEFAULT_WAIT_TIMEOUT).await?;
                let title: String = page
                    .evaluate("document.title")
                    .await?
                    .into_value()
                    .unwrap_or_default();
                let url = page.url().await?.unwrap_or(args.url);
                Ok::<_, anyhow::Error>(NavigateResult { url, title })
            })
            .await
            .map_err(internal)?;
        Ok(Json(result))
    }

    #[tool(
        description = "Capture a screenshot of the current page. Returns a native MCP image \
        (base64 PNG or JPEG) so MCP-aware UIs can render it inline; clients without image rendering \
        still see the base64 in the content list."
    )]
    async fn screenshot(
        &self,
        Parameters(args): Parameters<ScreenshotArgs>,
    ) -> Result<MultiContent, McpError> {
        let format = args.format.unwrap_or_default();
        let bytes = self
            .state
            .with_page(&self.config, |page| async move {
                let bytes = page
                    .screenshot(screenshot_params(
                        args.full_page,
                        format,
                        args.quality,
                        args.region,
                    ))
                    .await?;
                Ok::<_, anyhow::Error>(bytes)
            })
            .await
            .map_err(internal)?;
        let byte_count = bytes.len();
        let (image_base64, format) = encode_screenshot(bytes, format);
        let mime = image_format_mime(format);
        let summary = format!(
            "Captured {} screenshot ({} bytes).",
            match format {
                ImageFormat::Png => "PNG",
                ImageFormat::Jpeg => "JPEG",
            },
            byte_count
        );
        Ok(MultiContent(vec![
            Content::image(image_base64, mime),
            Content::text(summary),
        ]))
    }

    #[tool(
        description = "Click an element by CSS selector or by viewport coordinates. Provide either `selector`, or both `x` and `y`."
    )]
    async fn click(
        &self,
        Parameters(args): Parameters<ClickArgs>,
    ) -> Result<Json<OkResult>, McpError> {
        self.state
            .with_page(&self.config, |page| async move {
                if let Some(selector) = args.selector {
                    let element = page.find_element(&selector).await?;
                    element.click().await?;
                } else if let (Some(x), Some(y)) = (args.x, args.y) {
                    page.click(chromiumoxide::layout::Point { x, y }).await?;
                } else {
                    anyhow::bail!("click requires either `selector` or both `x` and `y`");
                }
                Ok::<_, anyhow::Error>(())
            })
            .await
            .map_err(invalid)?;
        Ok(Json(OkResult { ok: true }))
    }

    #[tool(
        description = "Type text into the focused element, optionally focusing a selector first and submitting with Enter."
    )]
    async fn type_text(
        &self,
        Parameters(args): Parameters<TypeTextArgs>,
    ) -> Result<Json<OkResult>, McpError> {
        self.state
            .with_page(&self.config, |page| async move {
                let element = if let Some(selector) = args.selector.as_deref() {
                    let el = page.find_element(selector).await?;
                    el.click().await?;
                    Some(el)
                } else {
                    None
                };
                if let Some(el) = element.as_ref() {
                    el.type_str(&args.text).await?;
                    if args.submit {
                        el.press_key("Enter").await?;
                    }
                } else {
                    // No selector: dispatch keys to the page's currently
                    // focused element via JS-level synthetic input.
                    let escaped = serde_json::to_string(&args.text)
                        .unwrap_or_else(|_| "\"\"".to_string());
                    page.evaluate(format!(
                        "document.execCommand('insertText', false, {escaped})"
                    ))
                    .await?;
                    if args.submit {
                        page.evaluate(
                            "document.activeElement?.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', code: 'Enter', bubbles: true }))",
                        )
                        .await?;
                    }
                }
                Ok::<_, anyhow::Error>(())
            })
            .await
            .map_err(invalid)?;
        Ok(Json(OkResult { ok: true }))
    }

    #[tool(
        description = "Evaluate a JavaScript expression in the page and return its JSON-serializable result. Async / promise-returning expressions are awaited."
    )]
    async fn eval_js(
        &self,
        Parameters(args): Parameters<EvalJsArgs>,
    ) -> Result<Json<EvalJsResult>, McpError> {
        let result: Value = self
            .state
            .with_page(&self.config, |page| async move {
                let result: Value = page
                    .evaluate(args.expression.as_str())
                    .await?
                    .into_value()
                    .unwrap_or(Value::Null);
                Ok::<_, anyhow::Error>(result)
            })
            .await
            .map_err(internal)?;
        Ok(Json(EvalJsResult { result }))
    }

    #[tool(
        description = "Read DOM HTML and inner text. Without a selector, returns the full document HTML."
    )]
    async fn read_dom(
        &self,
        Parameters(args): Parameters<ReadDomArgs>,
    ) -> Result<Json<ReadDomResult>, McpError> {
        let (mut html, mut text) = self
            .state
            .with_page(&self.config, |page| async move {
                if let Some(selector) = args.selector.as_deref() {
                    let el = page.find_element(selector).await?;
                    let html = el.outer_html().await?.unwrap_or_default();
                    let text = el.inner_text().await?.unwrap_or_default();
                    Ok::<_, anyhow::Error>((html, text))
                } else {
                    let html = page.content().await?;
                    let text: String = page
                        .evaluate("document.body ? document.body.innerText : ''")
                        .await?
                        .into_value()
                        .unwrap_or_default();
                    Ok::<_, anyhow::Error>((html, text))
                }
            })
            .await
            .map_err(invalid)?;

        if let Some(max) = args.max_chars {
            html = truncate(&html, max);
            text = truncate(&text, max);
        }
        Ok(Json(ReadDomResult { html, text }))
    }

    #[tool(
        description = "Wait for an element matching a CSS selector to appear. Returns whether it was found before the timeout."
    )]
    async fn wait_for_selector(
        &self,
        Parameters(args): Parameters<WaitForSelectorArgs>,
    ) -> Result<Json<OkResult>, McpError> {
        let timeout = args
            .timeout_ms
            .map(Duration::from_millis)
            .unwrap_or(DEFAULT_WAIT_TIMEOUT);
        let timeout_ms = timeout.as_millis() as u64;
        let found: bool = self
            .state
            .with_page(&self.config, |page| async move {
                let script = wait_for_selector_script(&args.selector, timeout_ms);
                let found: bool = page
                    .evaluate(script.as_str())
                    .await?
                    .into_value()
                    .unwrap_or(false);
                Ok::<_, anyhow::Error>(found)
            })
            .await
            .map_err(internal)?;
        Ok(Json(OkResult { ok: found }))
    }

    #[tool(description = "Navigate back one entry in the current tab history.")]
    async fn back(&self) -> Result<Json<NavigationResult>, McpError> {
        let url = self
            .state
            .with_page(&self.config, |page| async move {
                navigate_history(&page, -1).await
            })
            .await
            .map_err(invalid)?;
        Ok(Json(NavigationResult { url }))
    }

    #[tool(description = "Navigate forward one entry in the current tab history.")]
    async fn forward(&self) -> Result<Json<NavigationResult>, McpError> {
        let url = self
            .state
            .with_page(&self.config, |page| async move {
                navigate_history(&page, 1).await
            })
            .await
            .map_err(invalid)?;
        Ok(Json(NavigationResult { url }))
    }

    #[tool(description = "Reload the current page.")]
    async fn reload(&self) -> Result<Json<NavigationResult>, McpError> {
        let url = self
            .state
            .with_page(&self.config, |page| async move {
                page.reload().await?;
                current_page_url(&page).await
            })
            .await
            .map_err(internal)?;
        Ok(Json(NavigationResult { url }))
    }
}

#[tool_handler]
impl ServerHandler for BrowserMcpServer {
    fn get_info(&self) -> ServerInfo {
        ServerInfo::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new(
                env!("CARGO_PKG_NAME"),
                env!("CARGO_PKG_VERSION"),
            ))
            .with_instructions(
                "Headless Chromium browser exposed as MCP tools: navigate, screenshot, click, \
                 type_text, eval_js, read_dom, wait_for_selector, back, forward, reload.",
            )
    }
}

/// Run the browser MCP server bound to stdio. Blocks until stdin closes.
pub async fn run_stdio_server(config: BrowserConfig) -> anyhow::Result<()> {
    let service = BrowserMcpServer::new(config).serve(stdio()).await?;
    service.waiting().await?;
    Ok(())
}

fn internal(err: anyhow::Error) -> McpError {
    McpError::internal_error(format!("{err:#}"), None)
}

fn invalid(err: anyhow::Error) -> McpError {
    McpError::invalid_params(format!("{err:#}"), None)
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max).collect();
        out.push_str("...");
        out
    }
}
