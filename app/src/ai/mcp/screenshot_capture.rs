//! Persist image content returned by MCP tools (e.g. `warp-browser-mcp`'s
//! `screenshot` tool) to disk and produce a compact display string for the
//! conversation UI.
//!
//! Why: by default Warp renders an `MCP CallTool` success result by pretty-
//! printing the entire `rmcp::model::CallToolResult` as JSON. For tools that
//! return native image content that means dumping multi-megabyte base64 blobs
//! into the inline panel — unreadable for the user and pointless visually.
//!
//! This module is the user-facing "browser viewer" surface: image content is
//! decoded once, cached on disk under the user's Warp cache dir keyed by
//! content hash, and the inline render shows just the path. The agent's
//! transcript view (driver/output.rs) is unchanged — it walks content per-type
//! and already collapses image content to a one-liner.

#[cfg(not(target_family = "wasm"))]
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

#[cfg(not(target_family = "wasm"))]
use base64::Engine as _;
use rmcp::model::CallToolResult;

const SCREENSHOT_SUBDIR: &str = "warp-browser-screenshots";

#[cfg(not(target_family = "wasm"))]
fn screenshots_dir() -> PathBuf {
    warp_core::paths::cache_dir().join(SCREENSHOT_SUBDIR)
}

#[cfg(all(not(target_family = "wasm"), unix))]
fn ensure_private_dir(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};

    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
}

#[cfg(all(not(target_family = "wasm"), not(unix)))]
fn ensure_private_dir(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)
}

#[cfg(all(not(target_family = "wasm"), unix))]
fn write_private_file(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write as _;
    use std::os::unix::fs::OpenOptionsExt;

    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    file.write_all(bytes)
}

#[cfg(all(not(target_family = "wasm"), not(unix)))]
fn write_private_file(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::write(path, bytes)
}

fn extension_for_mime(mime: &str) -> &'static str {
    if mime.contains("png") {
        "png"
    } else if mime.contains("jpeg") || mime.contains("jpg") {
        "jpg"
    } else if mime.contains("webp") {
        "webp"
    } else if mime.contains("gif") {
        "gif"
    } else {
        "bin"
    }
}

#[cfg(not(target_family = "wasm"))]
fn auto_open_enabled() -> bool {
    matches!(
        std::env::var("WARP_BROWSER_MCP_AUTO_OPEN_SCREENSHOTS").as_deref(),
        Ok("1")
    )
}

/// Decode all image content in `result` to disk. Returns the saved paths in
/// the same order the image content appears in `result.content`. Files are
/// keyed by a stable hash of their bytes so duplicate renders are no-ops.
#[cfg(not(target_family = "wasm"))]
fn capture_images(result: &CallToolResult) -> Vec<Option<PathBuf>> {
    use rmcp::model::RawContent;
    use std::hash::{Hash as _, Hasher as _};

    let mut saved = Vec::new();
    let dir = screenshots_dir();
    let dir_ready = ensure_private_dir(&dir).is_ok();

    for content in &result.content {
        let RawContent::Image(image) = &content.raw else {
            continue;
        };
        if !dir_ready {
            saved.push(None);
            continue;
        }
        let bytes = match base64::engine::general_purpose::STANDARD.decode(image.data.as_bytes()) {
            Ok(b) => b,
            Err(err) => {
                log::warn!("MCP image content base64 decode failed: {err}");
                saved.push(None);
                continue;
            }
        };
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        bytes.hash(&mut hasher);
        let hash = hasher.finish();
        let ext = extension_for_mime(&image.mime_type);
        let path = dir.join(format!("screenshot-{hash:016x}.{ext}"));
        if !path.exists() {
            if let Err(err) = write_private_file(&path, &bytes) {
                if err.kind() == std::io::ErrorKind::AlreadyExists {
                    saved.push(Some(path));
                    continue;
                }
                log::warn!("MCP screenshot write to {} failed: {err}", path.display());
                saved.push(None);
                continue;
            }
            log::info!("MCP screenshot saved to {}", path.display());
            if auto_open_enabled() {
                let _ = command::blocking::Command::new("open").arg(&path).spawn();
            }
        }
        saved.push(Some(path));
    }
    saved
}

#[cfg(target_family = "wasm")]
fn capture_images(_result: &CallToolResult) -> Vec<Option<PathBuf>> {
    Vec::new()
}

/// Build the inline-display string for an MCP `CallToolResult::Success`
/// payload. Replaces the old `serde_json::to_string_pretty` path so image
/// content does not balloon the panel with base64.
pub fn render_mcp_tool_result_for_display(result: &CallToolResult) -> String {
    #[cfg(target_family = "wasm")]
    {
        return serde_json::to_string_pretty(result)
            .unwrap_or_else(|_| "Error formatting JSON".to_string());
    }
    #[cfg(not(target_family = "wasm"))]
    {
        use rmcp::model::RawContent;

        let saved_paths = capture_images(result);
        let mut paths_iter = saved_paths.into_iter();
        let mut out = String::new();
        for content in &result.content {
            match &content.raw {
                RawContent::Text(t) => {
                    out.push_str(&t.text);
                    if !t.text.ends_with('\n') {
                        out.push('\n');
                    }
                }
                RawContent::Image(img) => match paths_iter.next().flatten() {
                    Some(path) => {
                        let _ = writeln!(
                            out,
                            "[image: {}, saved to {}]",
                            img.mime_type,
                            path.display()
                        );
                    }
                    None => {
                        let _ = writeln!(out, "[image: {}, save failed]", img.mime_type);
                    }
                },
                RawContent::Resource(r) => {
                    let _ = writeln!(out, "[resource: {:?}]", r.resource);
                }
                RawContent::Audio(a) => {
                    let _ = writeln!(out, "[audio: {}]", a.mime_type);
                }
                RawContent::ResourceLink(rl) => {
                    let _ = writeln!(out, "[resource link: {} ({})]", rl.name, rl.uri);
                }
            }
        }
        if let Some(value) = result.structured_content.as_ref() {
            // Tools that emit structured content (e.g. `Json<T>` wrappers) still
            // benefit from a JSON dump, but smaller because it isn't carrying
            // any base64.
            let _ = writeln!(out, "\nstructured_content:");
            let _ = writeln!(
                out,
                "{}",
                serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string())
            );
        }
        if out.is_empty() {
            return serde_json::to_string_pretty(result)
                .unwrap_or_else(|_| "Error formatting JSON".to_string());
        }
        out.trim_end().to_string()
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use rmcp::model::Content;

    #[test]
    fn text_content_passes_through() {
        let result = CallToolResult::success(vec![Content::text("hello world")]);
        let s = render_mcp_tool_result_for_display(&result);
        assert!(s.contains("hello world"));
        assert!(!s.contains("base64"));
    }

    #[test]
    fn image_content_is_collapsed_to_path_marker() {
        // 1x1 transparent PNG, base64.
        let png_b64 = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=";
        let result =
            CallToolResult::success(vec![Content::image(png_b64.to_string(), "image/png")]);
        let s = render_mcp_tool_result_for_display(&result);
        assert!(s.contains("[image: image/png"));
        assert!(s.contains("saved to "));
        // Crucially, the giant base64 must not appear in the inline render.
        assert!(!s.contains(png_b64));
    }

    #[test]
    fn structured_content_is_included_without_base64_blowup() {
        let result = CallToolResult::structured(serde_json::json!({"ok": true, "n": 42}));
        let s = render_mcp_tool_result_for_display(&result);
        assert!(s.contains("structured_content"));
        assert!(s.contains("\"ok\""));
    }
}
