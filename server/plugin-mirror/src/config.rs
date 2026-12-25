use clap::{Parser, ValueEnum};
use std::path::PathBuf;

pub const DEFAULT_LISTEN: &str = "127.0.0.1:18780";
pub const DEFAULT_DATA_DIR: &str = "/var/lib/misarin-plugin-mirror";
pub const DEFAULT_REPO_URL: &str = "https://github.com/AimesSoft/misarin2_plugin.git";
pub const DEFAULT_BRANCH: &str = "main";
pub const DEFAULT_SYNC_INTERVAL_SECS: u64 = 60;
pub const DEFAULT_MAX_INLINE_ICON_BYTES: usize = 262_144; // 256 KiB
pub const DEFAULT_MAX_TOTAL_INLINE_ICONS_BYTES: usize = 2_097_152; // 2 MiB

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum SyncMode {
    Upstream,
    Downstream,
}

impl SyncMode {
    pub fn as_str(self) -> &'static str {
        match self {
            SyncMode::Upstream => "upstream",
            SyncMode::Downstream => "downstream",
        }
    }
}

#[derive(Clone, Debug, Parser)]
#[command(
    name = "misarin-plugin-mirror",
    version,
    about = "MisaRin2 plugin store acceleration & sync mirror server"
)]
pub struct Config {
    /// Address and port to bind HTTP server
    #[arg(long, env = "MISARIN_MIRROR_LISTEN", default_value = DEFAULT_LISTEN)]
    pub listen: String,

    /// Sync mode: upstream (pull from GitHub) or downstream (sync from upstream mirror with GitHub fallback)
    #[arg(
        long,
        value_enum,
        env = "MISARIN_MIRROR_MODE",
        default_value = "upstream"
    )]
    pub mode: SyncMode,

    /// Node identifier reported in /v1/status (e.g. jp, cn)
    #[arg(long, env = "MISARIN_MIRROR_NODE", default_value = "default")]
    pub node: String,

    /// Persistent data directory for git cache, releases, and current symlink
    #[arg(long, env = "MISARIN_MIRROR_DATA_DIR", default_value = DEFAULT_DATA_DIR)]
    pub data_dir: PathBuf,

    /// Upstream Git repository URL (used by upstream mode and downstream fallback)
    #[arg(long, env = "MISARIN_MIRROR_REPO_URL", default_value = DEFAULT_REPO_URL)]
    pub repo_url: String,

    /// Git branch to mirror
    #[arg(long, env = "MISARIN_MIRROR_BRANCH", default_value = DEFAULT_BRANCH)]
    pub branch: String,

    /// Upstream mirror base URL (required in downstream mode, e.g. https://plugins.aimes-soft.com)
    #[arg(long, env = "MISARIN_MIRROR_UPSTREAM_URL")]
    pub upstream_url: Option<String>,

    /// Comma-separated blob acceleration URL templates for downstream mode, supporting `{rev}` and `{path}` placeholders
    /// (e.g. https://ghfast.top/https://raw.githubusercontent.com/AimesSoft/misarin2_plugin/{rev}/{path})
    #[arg(long, env = "MISARIN_MIRROR_BLOB_SOURCES", value_delimiter = ',')]
    pub blob_sources: Vec<String>,

    /// Background sync poll interval in seconds
    #[arg(
        long,
        env = "MISARIN_MIRROR_SYNC_INTERVAL_SECS",
        default_value_t = DEFAULT_SYNC_INTERVAL_SECS
    )]
    pub sync_interval_secs: u64,

    /// Optional path to a file containing a 64-hex-char Ed25519 32-byte private key seed
    #[arg(long, env = "MISARIN_MIRROR_SIGNING_KEY_FILE")]
    pub signing_key_file: Option<PathBuf>,

    /// Optional 64-hex-char Ed25519 public key for verifying upstream manifest in downstream mode
    /// (if omitted, automatically derived from --signing-key-file when provided)
    #[arg(long, env = "MISARIN_MIRROR_VERIFY_PUBKEY_HEX")]
    pub verify_pubkey_hex: Option<String>,

    /// Optional GitHub webhook HMAC-SHA256 secret (X-Hub-Signature-256)
    #[arg(long, env = "MISARIN_MIRROR_WEBHOOK_SECRET")]
    pub webhook_secret: Option<String>,

    /// Maximum raw byte size of a single icon to inline in /v1/bootstrap.json
    #[arg(
        long,
        env = "MISARIN_MIRROR_MAX_INLINE_ICON_BYTES",
        default_value_t = DEFAULT_MAX_INLINE_ICON_BYTES
    )]
    pub max_inline_icon_bytes: usize,

    /// Maximum combined raw byte size of all inlined icons in /v1/bootstrap.json
    #[arg(
        long,
        env = "MISARIN_MIRROR_MAX_TOTAL_INLINE_ICONS_BYTES",
        default_value_t = DEFAULT_MAX_TOTAL_INLINE_ICONS_BYTES
    )]
    pub max_total_inline_icons_bytes: usize,

    /// Print the 64-hex-char Ed25519 public key derived from --signing-key-file and exit
    #[arg(long, default_value_t = false)]
    pub print_pubkey: bool,
}

impl Config {
    pub fn validate(&self) -> Result<(), String> {
        if self.print_pubkey {
            if self.signing_key_file.is_none() {
                return Err(
                    "--print-pubkey requires --signing-key-file / MISARIN_MIRROR_SIGNING_KEY_FILE"
                        .to_string(),
                );
            }
            return Ok(());
        }

        if self.mode == SyncMode::Downstream {
            let valid = self
                .upstream_url
                .as_deref()
                .map(str::trim)
                .is_some_and(|u| u.starts_with("http://") || u.starts_with("https://"));
            if !valid {
                return Err(
                    "downstream mode requires a valid --upstream-url / MISARIN_MIRROR_UPSTREAM_URL (http:// or https://)"
                        .to_string(),
                );
            }
        }

        for tpl in self.normalized_blob_sources() {
            if !(tpl.starts_with("http://") || tpl.starts_with("https://")) {
                return Err(format!(
                    "invalid --blob-sources template '{tpl}': must start with http:// or https://"
                ));
            }
        }

        if self.sync_interval_secs == 0 {
            return Err("--sync-interval-secs must be >= 1".to_string());
        }

        if self.branch.trim().is_empty() {
            return Err("--branch must not be empty".to_string());
        }

        Ok(())
    }

    pub fn normalized_upstream_url(&self) -> Option<String> {
        self.upstream_url
            .as_deref()
            .map(|s| s.trim().trim_end_matches('/').to_string())
            .filter(|s| !s.is_empty())
    }

    pub fn normalized_blob_sources(&self) -> Vec<String> {
        self.blob_sources
            .iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blob_sources_parses_comma_delimited_templates() {
        let cfg = Config::try_parse_from([
            "misarin-plugin-mirror",
            "--mode",
            "downstream",
            "--upstream-url",
            "https://plugins.aimes-soft.com",
            "--blob-sources",
            "https://ghfast.top/https://raw.githubusercontent.com/AimesSoft/misarin2_plugin/{rev}/{path}, https://cdn.jsdelivr.net/gh/AimesSoft/misarin2_plugin@{rev}/{path}",
        ])
        .unwrap();
        cfg.validate().unwrap();
        assert_eq!(
            cfg.normalized_blob_sources(),
            vec![
                "https://ghfast.top/https://raw.githubusercontent.com/AimesSoft/misarin2_plugin/{rev}/{path}",
                "https://cdn.jsdelivr.net/gh/AimesSoft/misarin2_plugin@{rev}/{path}",
            ]
        );
    }
}
