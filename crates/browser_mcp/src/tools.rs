//! MCP tool input/output schemas exposed by `warp-browser-mcp`.
//!
//! Each input struct must derive `Deserialize + JsonSchema` for the rmcp
//! `Parameters<T>` extractor; outputs derive `Serialize` for `Json<T>`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Deserialize, Serialize, JsonSchema, Default)]
#[serde(rename_all = "snake_case")]
pub enum WaitUntil {
    #[default]
    Load,
    DomContentLoaded,
}

impl WaitUntil {
    pub fn as_str(self) -> &'static str {
        match self {
            WaitUntil::Load => "load",
            WaitUntil::DomContentLoaded => "dom_content_loaded",
        }
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct NavigateArgs {
    /// Absolute URL to navigate to. http://, https://, file://, about:blank.
    pub url: String,
    /// Lifecycle event to wait for before resolving. Defaults to `load`.
    #[serde(default)]
    pub wait_until: Option<WaitUntil>,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct NavigateResult {
    pub url: String,
    pub title: String,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, JsonSchema, Default)]
#[serde(rename_all = "snake_case")]
pub enum ImageFormat {
    #[default]
    Png,
    Jpeg,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct ScreenshotArgs {
    /// Capture the entire scrollable page rather than the visible viewport.
    #[serde(default)]
    pub full_page: bool,
    /// `png` (default) or `jpeg`.
    #[serde(default)]
    pub format: Option<ImageFormat>,
    /// JPEG quality 0–100. Ignored for PNG.
    #[serde(default)]
    pub quality: Option<u8>,
    /// Viewport-relative region to capture. Mutually exclusive with
    /// `full_page`; if both are provided, the region wins because it is the
    /// more specific request.
    #[serde(default)]
    pub region: Option<ScreenshotRegion>,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
pub struct ScreenshotRegion {
    /// X offset in device-independent pixels.
    pub x: f64,
    /// Y offset in device-independent pixels.
    pub y: f64,
    /// Width in device-independent pixels.
    pub w: f64,
    /// Height in device-independent pixels.
    pub h: f64,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct ClickArgs {
    /// CSS selector to click. Mutually exclusive with `x`/`y`.
    #[serde(default)]
    pub selector: Option<String>,
    /// Viewport-relative X coordinate. Provide both `x` and `y` to click by point.
    #[serde(default)]
    pub x: Option<f64>,
    #[serde(default)]
    pub y: Option<f64>,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct OkResult {
    pub ok: bool,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct TypeTextArgs {
    /// Optional CSS selector to focus before typing. If omitted, types into
    /// the currently focused element.
    #[serde(default)]
    pub selector: Option<String>,
    pub text: String,
    /// Press Enter after typing. Useful for forms.
    #[serde(default)]
    pub submit: bool,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct EvalJsArgs {
    /// JavaScript expression. Async / promise-returning expressions are
    /// supported; the result is awaited automatically.
    pub expression: String,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct EvalJsResult {
    pub result: serde_json::Value,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct ReadDomArgs {
    /// Optional CSS selector. If omitted, returns the full document HTML.
    #[serde(default)]
    pub selector: Option<String>,
    /// Truncate the returned strings at this many characters.
    #[serde(default)]
    pub max_chars: Option<usize>,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct ReadDomResult {
    pub html: String,
    pub text: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct WaitForSelectorArgs {
    pub selector: String,
    /// Timeout in milliseconds. Default 10000.
    #[serde(default)]
    pub timeout_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct NavigationResult {
    pub url: String,
}
