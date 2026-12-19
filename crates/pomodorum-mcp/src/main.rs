//! Binario `pomodorum-mcp`: soporta modo local (`--stdio`) y servidor remoto (`--http <bind_addr>`).

use std::path::PathBuf;

use pomodorum_mcp::{
    default_data_dir, run_http_server, run_stdio_server, HttpBridgeConfig, McpHttpConfig,
};

struct CliArgs {
    data_dir: PathBuf,
    http_bind: Option<String>,
    auth_token: Option<String>,
    live_bridge_url: Option<String>,
    live_bridge_token: Option<String>,
}

fn non_empty_env(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn parse_cli_args() -> CliArgs {
    let mut data_dir = default_data_dir();
    let mut http_bind = non_empty_env("MCP_HTTP_BIND");
    let mut auth_token = non_empty_env("MCP_AUTH_TOKEN");
    let mut live_bridge_url = non_empty_env("MCP_LIVE_BRIDGE_URL");
    let mut live_bridge_token = non_empty_env("MCP_LIVE_BRIDGE_TOKEN");

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--stdio" => {
                http_bind = None;
            }
            "--data-dir" => {
                if let Some(val) = args.next() {
                    let trimmed = val.trim();
                    if !trimmed.is_empty() {
                        data_dir = PathBuf::from(trimmed);
                    }
                }
            }
            "--http" => {
                if let Some(val) = args.next() {
                    let trimmed = val.trim();
                    if !trimmed.is_empty() {
                        http_bind = Some(trimmed.to_string());
                    }
                }
            }
            "--auth-token" => {
                if let Some(val) = args.next() {
                    let trimmed = val.trim();
                    if !trimmed.is_empty() {
                        auth_token = Some(trimmed.to_string());
                    }
                }
            }
            "--live-bridge-url" => {
                if let Some(val) = args.next() {
                    let trimmed = val.trim();
                    if !trimmed.is_empty() {
                        live_bridge_url = Some(trimmed.to_string());
                    }
                }
            }
            "--live-bridge-token" => {
                if let Some(val) = args.next() {
                    let trimmed = val.trim();
                    if !trimmed.is_empty() {
                        live_bridge_token = Some(trimmed.to_string());
                    }
                }
            }
            _ => {}
        }
    }

    CliArgs {
        data_dir,
        http_bind,
        auth_token,
        live_bridge_url,
        live_bridge_token,
    }
}

#[tokio::main]
async fn main() {
    let cli = parse_cli_args();

    if let Some(bind_addr) = cli.http_bind {
        let token = cli.auth_token.unwrap_or_default();
        let bridge_cfg = cli.live_bridge_url.map(|url| HttpBridgeConfig {
            url,
            token: cli.live_bridge_token.unwrap_or_else(|| token.clone()),
        });
        let http_cfg = McpHttpConfig {
            bind_addr,
            auth_token: token,
        };
        if let Err(err) = run_http_server(cli.data_dir, http_cfg, bridge_cfg).await {
            eprintln!("pomodorum-mcp http error: {err}");
            std::process::exit(1);
        }
        return;
    }

    if let Err(err) = run_stdio_server(cli.data_dir).await {
        eprintln!("pomodorum-mcp error: {err}");
        std::process::exit(1);
    }
}
