//! Auto-registration of MCP servers that ship inside the Warp binary.
//!
//! Phase 3 of `specs/browser-mcp/TECH.md`: instead of asking users to register
//! `warp-browser-mcp` by hand in `~/.warp/.mcp.json`, the app injects a synthetic
//! [`TemplatableMCPServerInstallation`] at startup so the bundled binary appears
//! as just another MCP server. The injection is gated by an env var while a
//! settings UI is still pending; the gate moves to a settings.json key once that
//! UI lands (per spec, "default-disabled bundled server").

use std::collections::HashMap;

use uuid::{uuid, Uuid};

use crate::ai::mcp::templatable::{JsonTemplate, TemplatableMCPServer};
use crate::ai::mcp::templatable_installation::TemplatableMCPServerInstallation;

/// Deterministic UUID for the bundled browser MCP server template.
///
/// Stable across runs so the orphan-cleanup pass can recognise it without
/// poking at the cloud-template map.
pub const BUILTIN_BROWSER_TEMPLATE_UUID: Uuid = uuid!("9b500b00-b500-b500-b500-b500b500b500");

/// Deterministic UUID for the bundled browser MCP server installation.
pub const BUILTIN_BROWSER_INSTALLATION_UUID: Uuid = uuid!("9b500b00-b500-b500-b500-b500b5001111");

const BUILTIN_BROWSER_NAME: &str = "warp-browser";
const BUILTIN_BROWSER_DESCRIPTION: &str =
    "Bundled headless Chromium browser tools (navigate, screenshot, click, type_text, eval_js, read_dom, wait_for_selector, back, forward, reload).";

/// Whether the bundled browser MCP server should be auto-registered at startup.
///
/// Default off. Enable for local dev by exporting `WARP_BUILTIN_BROWSER_MCP=1`.
fn is_builtin_browser_mcp_enabled() -> bool {
    #[cfg(target_family = "wasm")]
    {
        false
    }
    #[cfg(not(target_family = "wasm"))]
    {
        matches!(
            std::env::var("WARP_BUILTIN_BROWSER_MCP").as_deref(),
            Ok("1")
        )
    }
}

/// Resolve the path to invoke for `warp-browser-mcp`.
///
/// Priority:
///   1. `WARP_BROWSER_MCP_BIN` env var (absolute path) — escape hatch for dev.
///   2. Sibling of the running Warp executable — the install layout when the
///      binary ships alongside the app.
///   3. Bare `warp-browser-mcp` — relies on PATH; the dev-loop fallback.
fn resolve_browser_mcp_command() -> String {
    #[cfg(not(target_family = "wasm"))]
    {
        if let Ok(path) = std::env::var("WARP_BROWSER_MCP_BIN") {
            if !path.is_empty() {
                return path;
            }
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let candidate = dir.join("warp-browser-mcp");
                if candidate.exists() {
                    if let Some(s) = candidate.to_str() {
                        return s.to_owned();
                    }
                }
            }
        }
    }
    "warp-browser-mcp".to_owned()
}

fn builtin_browser_template_json(command: &str) -> String {
    serde_json::json!({
        BUILTIN_BROWSER_NAME: {
            "command": command,
            "args": [],
        }
    })
    .to_string()
}

/// Construct the synthetic installation that exposes `warp-browser-mcp`.
fn builtin_browser_mcp_installation() -> TemplatableMCPServerInstallation {
    let command = resolve_browser_mcp_command();
    let templatable = TemplatableMCPServer {
        uuid: BUILTIN_BROWSER_TEMPLATE_UUID,
        name: BUILTIN_BROWSER_NAME.to_owned(),
        description: Some(BUILTIN_BROWSER_DESCRIPTION.to_owned()),
        template: JsonTemplate {
            json: builtin_browser_template_json(&command),
            variables: Vec::new(),
        },
        // Bumped manually if we ever change the bundled config shape.
        version: 1,
        gallery_data: None,
    };
    TemplatableMCPServerInstallation::new(
        BUILTIN_BROWSER_INSTALLATION_UUID,
        templatable,
        HashMap::new(),
    )
}

/// Inject builtin MCP server installations into the persisted-installations map.
///
/// Called once at startup before [`TemplatableMCPServerManager::new`] is built.
/// Idempotent: re-running on the same map overwrites any stale builtin entries
/// (e.g. so the resolved `command` path stays current across upgrades).
///
/// `servers_to_restore` is also extended so the bundled server auto-spawns,
/// matching the user expectation that "ships with Warp" means "running by
/// default" — the env-var gate already opts the user in.
pub fn merge_builtin_servers(
    installations: &mut HashMap<Uuid, TemplatableMCPServerInstallation>,
    servers_to_restore: &mut Vec<Uuid>,
) {
    merge_builtin_servers_with_gate(
        installations,
        servers_to_restore,
        is_builtin_browser_mcp_enabled(),
    );
}

/// Test-friendly variant: gate decision is passed in directly so unit tests can
/// avoid racing on the process-wide env var when run in parallel.
fn merge_builtin_servers_with_gate(
    installations: &mut HashMap<Uuid, TemplatableMCPServerInstallation>,
    servers_to_restore: &mut Vec<Uuid>,
    enabled: bool,
) {
    if !enabled {
        return;
    }
    installations.insert(
        BUILTIN_BROWSER_INSTALLATION_UUID,
        builtin_browser_mcp_installation(),
    );
    if !servers_to_restore.contains(&BUILTIN_BROWSER_INSTALLATION_UUID) {
        servers_to_restore.push(BUILTIN_BROWSER_INSTALLATION_UUID);
    }
}

/// Returns true if `installation_uuid` belongs to a bundled (builtin) server.
///
/// `delete_orphaned_installations` consults this so the synthetic installation
/// — which has no matching cloud template by design — survives the cleanup pass.
pub fn is_builtin_installation_uuid(installation_uuid: Uuid) -> bool {
    installation_uuid == BUILTIN_BROWSER_INSTALLATION_UUID
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_is_no_op_when_gate_off() {
        let mut installations = HashMap::new();
        let mut to_restore = Vec::new();
        merge_builtin_servers_with_gate(&mut installations, &mut to_restore, false);
        assert!(installations.is_empty());
        assert!(to_restore.is_empty());
    }

    #[test]
    fn merge_injects_installation_when_gate_on() {
        let mut installations = HashMap::new();
        let mut to_restore = Vec::new();
        merge_builtin_servers_with_gate(&mut installations, &mut to_restore, true);
        assert_eq!(installations.len(), 1);
        assert!(installations.contains_key(&BUILTIN_BROWSER_INSTALLATION_UUID));
        assert_eq!(to_restore, vec![BUILTIN_BROWSER_INSTALLATION_UUID]);
        // Idempotency: a second merge does not duplicate the restore entry.
        merge_builtin_servers_with_gate(&mut installations, &mut to_restore, true);
        assert_eq!(to_restore.len(), 1);
    }

    #[test]
    fn is_builtin_installation_uuid_recognises_bundled() {
        assert!(is_builtin_installation_uuid(
            BUILTIN_BROWSER_INSTALLATION_UUID
        ));
        assert!(!is_builtin_installation_uuid(Uuid::new_v4()));
    }
}
