use anyhow::{Context, Result};
use serde::Deserialize;
use std::env;

/// Exact acknowledgement string required before live orders can be placed.
pub const LIVE_TRADING_ACK_VALUE: &str = "I_ACCEPT_LIVE_TRADING";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FairValueMode {
    /// Deterministic offline estimate. Labeled clearly in outputs. No API key.
    Mock,
    /// Real Anthropic Claude ensemble path.
    Claude,
}

impl FairValueMode {
    pub fn as_str(self) -> &'static str {
        match self {
            FairValueMode::Mock => "mock",
            FairValueMode::Claude => "claude",
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct BotConfig {
    pub database_path: String,
    pub scan_interval_seconds: u64,
    pub min_market_volume: f64,
    pub min_mispricing_threshold: f64,
    pub max_markets_per_cycle: usize,
    pub live_trading_enabled: bool,
    /// Must be true (via `I_ACCEPT_LIVE_TRADING=true`) together with live + venue flags.
    pub live_trading_ack: bool,
    pub fair_value_mode: FairValueMode,

    pub markets: MarketConfig,
    pub claude: ClaudeConfig,
    pub execution: ExecutionConfig,
    pub risk: RiskConfig,
    pub telegram: TelegramConfig,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MarketConfig {
    pub polymarket_api_url: String,
    pub kalshi_api_base_url: String,
    pub kalshi_api_key_id: String,
    pub kalshi_private_key_path: String,
    pub request_timeout_seconds: u64,
    pub categories: Vec<String>,
    /// Include Gamma/Kalshi markets with null/empty/uncategorized category.
    pub include_uncategorized: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ClaudeConfig {
    pub api_key: String,
    pub model: String,
    pub max_tokens: u32,
    pub ensemble_size: usize,
    pub request_timeout_seconds: u64,
    pub mode: FairValueMode,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ExecutionConfig {
    pub kalshi_api_base_url: String,
    // Retained for upcoming Polymarket/MEV wiring; loaded from env when present.
    #[allow(dead_code)]
    pub polygon_rpc_url: String,
    #[allow(dead_code)]
    pub wallet_private_key: String,
    #[allow(dead_code)]
    pub enable_mev_protection: bool,
    pub max_concurrent_positions: usize,
    pub enable_polymarket_trading: bool,
    pub enable_kalshi_trading: bool,
    pub polymarket_user_api_key: Option<String>,
    pub polymarket_user_api_secret: Option<String>,
    pub polymarket_user_passphrase: Option<String>,
    pub polymarket_funder_address: Option<String>,
    #[allow(dead_code)]
    pub polymarket_signature_type: u8,
    pub request_timeout_seconds: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RiskConfig {
    pub initial_bankroll: f64,
    pub max_drawdown: f64,
    pub kelly_cap: f64,
    pub survival_balance_threshold: f64,
    pub survival_min_mispricing: f64,
    pub survival_max_position_size: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TelegramConfig {
    pub enabled: bool,
    pub strict_errors: bool,
    pub max_consecutive_failures: usize,
    pub fallback_log_path: String,
    pub bot_token: String,
    pub chat_id: String,
    pub request_timeout_seconds: u64,
}

fn env_bool(key: &str, default: bool) -> bool {
    env::var(key)
        .ok()
        .map(|v| matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on"))
        .unwrap_or(default)
}

fn env_opt(key: &str) -> String {
    env::var(key).unwrap_or_default()
}

/// Live acknowledgement is accepted only for an explicit true flag or exact token.
pub fn parse_live_trading_ack_from_env() -> bool {
    if env_bool("I_ACCEPT_LIVE_TRADING", false) {
        return true;
    }
    env::var("LIVE_TRADING_ACK")
        .map(|v| v.trim() == LIVE_TRADING_ACK_VALUE)
        .unwrap_or(false)
}

pub fn parse_fair_value_mode(raw: &str) -> Result<FairValueMode> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "mock" | "offline" | "paper" => Ok(FairValueMode::Mock),
        "claude" | "anthropic" | "live-llm" => Ok(FairValueMode::Claude),
        other => anyhow::bail!("invalid FAIR_VALUE_MODE '{other}' (expected 'mock' or 'claude')"),
    }
}

/// Whether a market category should be kept given configured allow-list.
pub fn category_allowed(
    configured: &[String],
    category: &str,
    include_uncategorized: bool,
) -> bool {
    let normalized = category.trim().to_ascii_lowercase();
    let uncategorized = normalized.is_empty()
        || normalized == "other"
        || normalized == "uncategorized"
        || normalized == "null"
        || normalized == "none";

    if uncategorized {
        return include_uncategorized;
    }

    configured
        .iter()
        .any(|c| c.to_ascii_lowercase() == normalized)
}

/// True only when live master switch, acknowledgement, and the venue flag are all set.
pub fn live_orders_allowed_for_venue(
    live_trading_enabled: bool,
    live_trading_ack: bool,
    venue_enabled: bool,
) -> bool {
    live_trading_enabled && live_trading_ack && venue_enabled
}

impl BotConfig {
    pub fn from_env() -> Result<Self> {
        dotenv::dotenv().ok();

        let live_trading_enabled = env_bool("LIVE_TRADING_ENABLED", false);
        let live_trading_ack = parse_live_trading_ack_from_env();

        let fair_value_mode = match env::var("FAIR_VALUE_MODE") {
            Ok(raw) => parse_fair_value_mode(&raw)?,
            Err(_) => {
                // Default: mock when no Anthropic key (safe paper demo); otherwise Claude.
                if env_opt("ANTHROPIC_API_KEY").is_empty() {
                    FairValueMode::Mock
                } else {
                    FairValueMode::Claude
                }
            }
        };

        Ok(BotConfig {
            database_path: env::var("DATABASE_PATH")
                .unwrap_or_else(|_| "./data/trades.db".to_string()),

            scan_interval_seconds: env::var("SCAN_INTERVAL_SECONDS")
                .unwrap_or_else(|_| "300".to_string())
                .parse()
                .context("Invalid SCAN_INTERVAL_SECONDS")?,

            min_market_volume: env::var("MIN_MARKET_VOLUME")
                .unwrap_or_else(|_| "10000".to_string())
                .parse()
                .context("Invalid MIN_MARKET_VOLUME")?,

            min_mispricing_threshold: env::var("MIN_MISPRICING_THRESHOLD")
                .unwrap_or_else(|_| "0.08".to_string())
                .parse()
                .context("Invalid MIN_MISPRICING_THRESHOLD")?,

            max_markets_per_cycle: env::var("MAX_MARKETS_PER_CYCLE")
                .unwrap_or_else(|_| "25".to_string())
                .parse()
                .context("Invalid MAX_MARKETS_PER_CYCLE")?,

            live_trading_enabled,
            live_trading_ack,
            fair_value_mode,

            markets: MarketConfig {
                polymarket_api_url: env::var("POLYMARKET_API_URL")
                    .unwrap_or_else(|_| "https://gamma-api.polymarket.com".to_string()),
                kalshi_api_base_url: env::var("KALSHI_API_BASE_URL")
                    .unwrap_or_else(|_| "https://api.kalshi.com".to_string()),
                kalshi_api_key_id: env_opt("KALSHI_API_KEY_ID"),
                kalshi_private_key_path: env_opt("KALSHI_PRIVATE_KEY_PATH"),
                request_timeout_seconds: env::var("MARKET_REQUEST_TIMEOUT_SECONDS")
                    .unwrap_or_else(|_| "30".to_string())
                    .parse()
                    .context("Invalid MARKET_REQUEST_TIMEOUT_SECONDS")?,
                categories: vec![
                    "weather".to_string(),
                    "sports".to_string(),
                    "crypto".to_string(),
                    "elections".to_string(),
                    "news".to_string(),
                ],
                include_uncategorized: env_bool("INCLUDE_UNCATEGORIZED_MARKETS", true),
            },

            claude: ClaudeConfig {
                api_key: env_opt("ANTHROPIC_API_KEY"),
                model: env::var("CLAUDE_MODEL").unwrap_or_else(|_| "claude-sonnet-4-5".to_string()),
                max_tokens: env::var("CLAUDE_MAX_TOKENS")
                    .unwrap_or_else(|_| "4096".to_string())
                    .parse()
                    .context("Invalid CLAUDE_MAX_TOKENS")?,
                ensemble_size: env::var("CLAUDE_ENSEMBLE_SIZE")
                    .unwrap_or_else(|_| "3".to_string())
                    .parse()
                    .context("Invalid CLAUDE_ENSEMBLE_SIZE")?,
                request_timeout_seconds: env::var("CLAUDE_REQUEST_TIMEOUT_SECONDS")
                    .unwrap_or_else(|_| "45".to_string())
                    .parse()
                    .context("Invalid CLAUDE_REQUEST_TIMEOUT_SECONDS")?,
                mode: fair_value_mode,
            },

            execution: ExecutionConfig {
                kalshi_api_base_url: env::var("KALSHI_API_BASE_URL")
                    .unwrap_or_else(|_| "https://api.kalshi.com".to_string()),
                // Optional in paper mode — never required unless live Polymarket is enabled.
                polygon_rpc_url: env_opt("POLYGON_RPC_URL"),
                wallet_private_key: env_opt("POLYMARKET_WALLET_PRIVATE_KEY"),
                enable_mev_protection: env_bool("ENABLE_MEV_PROTECTION", true),
                max_concurrent_positions: env::var("MAX_CONCURRENT_POSITIONS")
                    .unwrap_or_else(|_| "10".to_string())
                    .parse()
                    .context("Invalid MAX_CONCURRENT_POSITIONS")?,
                enable_polymarket_trading: env_bool("ENABLE_POLYMARKET_TRADING", false),
                // Default OFF — live Kalshi requires explicit opt-in.
                enable_kalshi_trading: env_bool("ENABLE_KALSHI_TRADING", false),
                polymarket_user_api_key: env::var("POLYMARKET_USER_API_KEY").ok(),
                polymarket_user_api_secret: env::var("POLYMARKET_USER_API_SECRET").ok(),
                polymarket_user_passphrase: env::var("POLYMARKET_USER_PASSPHRASE").ok(),
                polymarket_funder_address: env::var("POLYMARKET_FUNDER_ADDRESS").ok(),
                polymarket_signature_type: env::var("POLYMARKET_SIGNATURE_TYPE")
                    .unwrap_or_else(|_| "0".to_string())
                    .parse()
                    .context("Invalid POLYMARKET_SIGNATURE_TYPE")?,
                request_timeout_seconds: env::var("EXECUTION_REQUEST_TIMEOUT_SECONDS")
                    .unwrap_or_else(|_| "30".to_string())
                    .parse()
                    .context("Invalid EXECUTION_REQUEST_TIMEOUT_SECONDS")?,
            },

            risk: RiskConfig {
                initial_bankroll: env::var("INITIAL_BANKROLL")
                    .unwrap_or_else(|_| "50".to_string())
                    .parse()
                    .context("Invalid INITIAL_BANKROLL")?,
                max_drawdown: env::var("MAX_DRAWDOWN")
                    .unwrap_or_else(|_| "0.20".to_string())
                    .parse()
                    .context("Invalid MAX_DRAWDOWN")?,
                kelly_cap: env::var("KELLY_CAP")
                    .unwrap_or_else(|_| "0.06".to_string())
                    .parse()
                    .context("Invalid KELLY_CAP")?,
                survival_balance_threshold: env::var("SURVIVAL_BALANCE_THRESHOLD")
                    .unwrap_or_else(|_| "10".to_string())
                    .parse()
                    .context("Invalid SURVIVAL_BALANCE_THRESHOLD")?,
                survival_min_mispricing: env::var("SURVIVAL_MIN_MISPRICING")
                    .unwrap_or_else(|_| "0.15".to_string())
                    .parse()
                    .context("Invalid SURVIVAL_MIN_MISPRICING")?,
                survival_max_position_size: env::var("SURVIVAL_MAX_POSITION_SIZE")
                    .unwrap_or_else(|_| "0.02".to_string())
                    .parse()
                    .context("Invalid SURVIVAL_MAX_POSITION_SIZE")?,
            },

            telegram: TelegramConfig {
                enabled: env_bool("ENABLE_TELEGRAM_NOTIFICATIONS", false),
                strict_errors: env_bool("STRICT_TELEGRAM_NOTIFICATIONS", false),
                max_consecutive_failures: env::var("TELEGRAM_MAX_CONSECUTIVE_FAILURES")
                    .unwrap_or_else(|_| "3".to_string())
                    .parse()
                    .context("Invalid TELEGRAM_MAX_CONSECUTIVE_FAILURES")?,
                fallback_log_path: env::var("TELEGRAM_FALLBACK_LOG_PATH")
                    .unwrap_or_else(|_| "./logs/telegram-fallback.log".to_string()),
                bot_token: env_opt("TELEGRAM_BOT_TOKEN"),
                chat_id: env_opt("TELEGRAM_CHAT_ID"),
                request_timeout_seconds: env::var("TELEGRAM_REQUEST_TIMEOUT_SECONDS")
                    .unwrap_or_else(|_| "15".to_string())
                    .parse()
                    .context("Invalid TELEGRAM_REQUEST_TIMEOUT_SECONDS")?,
            },
        })
    }

    pub fn validate(&self) -> Result<()> {
        if self.risk.max_drawdown <= 0.0 || self.risk.max_drawdown >= 1.0 {
            anyhow::bail!("max_drawdown must be between 0 and 1");
        }

        if self.risk.kelly_cap <= 0.0 || self.risk.kelly_cap >= 1.0 {
            anyhow::bail!("kelly_cap must be between 0 and 1");
        }

        if self.min_mispricing_threshold <= 0.0 {
            anyhow::bail!("min_mispricing_threshold must be positive");
        }

        if self.fair_value_mode == FairValueMode::Claude && self.claude.api_key.is_empty() {
            anyhow::bail!(
                "FAIR_VALUE_MODE=claude requires ANTHROPIC_API_KEY (or set FAIR_VALUE_MODE=mock)"
            );
        }

        if self.live_trading_enabled {
            if !self.live_trading_ack {
                anyhow::bail!(
                    "LIVE_TRADING_ENABLED=true requires I_ACCEPT_LIVE_TRADING=true \
                     (or LIVE_TRADING_ACK={LIVE_TRADING_ACK_VALUE})"
                );
            }

            if !self.execution.enable_kalshi_trading && !self.execution.enable_polymarket_trading {
                anyhow::bail!(
                    "live trading requires ENABLE_KALSHI_TRADING=true and/or ENABLE_POLYMARKET_TRADING=true"
                );
            }

            if self.execution.enable_kalshi_trading
                && (self.markets.kalshi_api_key_id.is_empty()
                    || self.markets.kalshi_private_key_path.is_empty())
            {
                anyhow::bail!(
                    "live Kalshi trading enabled, but Kalshi API credentials are missing"
                );
            }

            if self.execution.enable_polymarket_trading {
                if self.execution.wallet_private_key.is_empty()
                    || self.execution.polygon_rpc_url.is_empty()
                {
                    anyhow::bail!(
                        "live Polymarket trading requires POLYMARKET_WALLET_PRIVATE_KEY and POLYGON_RPC_URL"
                    );
                }
                let has_poly_creds = self.execution.polymarket_user_api_key.is_some()
                    && self.execution.polymarket_user_api_secret.is_some()
                    && self.execution.polymarket_user_passphrase.is_some()
                    && self.execution.polymarket_funder_address.is_some();
                if !has_poly_creds {
                    anyhow::bail!(
                        "live Polymarket trading requires POLYMARKET_USER_API_KEY/SECRET/PASSPHRASE and POLYMARKET_FUNDER_ADDRESS"
                    );
                }
            }

            if self.telegram.enabled
                && self.telegram.strict_errors
                && (self.telegram.bot_token.is_empty() || self.telegram.chat_id.is_empty())
            {
                anyhow::bail!("strict Telegram mode requires TELEGRAM_BOT_TOKEN/TELEGRAM_CHAT_ID");
            }
        }

        Ok(())
    }

    pub fn mode_summary(&self) -> String {
        let mode = if self.live_trading_enabled && self.live_trading_ack {
            "LIVE"
        } else if self.live_trading_enabled && !self.live_trading_ack {
            "BLOCKED_LIVE_NO_ACK"
        } else {
            "PAPER"
        };

        format!(
            "mode={mode} fair_value={} LIVE_TRADING_ENABLED={} I_ACCEPT_LIVE_TRADING={} \
             ENABLE_POLYMARKET_TRADING={} ENABLE_KALSHI_TRADING={}",
            self.fair_value_mode.as_str(),
            self.live_trading_enabled,
            self.live_trading_ack,
            self.execution.enable_polymarket_trading,
            self.execution.enable_kalshi_trading,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn category_null_included_when_uncategorized_allowed() {
        let cats = vec!["sports".to_string()];
        assert!(category_allowed(&cats, "", true));
        assert!(category_allowed(&cats, "other", true));
        assert!(category_allowed(&cats, "uncategorized", true));
        assert!(!category_allowed(&cats, "", false));
    }

    #[test]
    fn category_named_must_match_allow_list() {
        let cats = vec!["sports".to_string(), "crypto".to_string()];
        assert!(category_allowed(&cats, "Sports", true));
        assert!(!category_allowed(&cats, "politics", true));
    }

    #[test]
    fn live_gating_requires_all_three_flags() {
        assert!(!live_orders_allowed_for_venue(false, true, true));
        assert!(!live_orders_allowed_for_venue(true, false, true));
        assert!(!live_orders_allowed_for_venue(true, true, false));
        assert!(live_orders_allowed_for_venue(true, true, true));
    }

    #[test]
    fn fair_value_mode_parsing() {
        assert_eq!(parse_fair_value_mode("mock").unwrap(), FairValueMode::Mock);
        assert_eq!(
            parse_fair_value_mode("CLAUDE").unwrap(),
            FairValueMode::Claude
        );
        assert!(parse_fair_value_mode("nope").is_err());
    }

    #[test]
    fn validate_rejects_live_without_ack() {
        let mut cfg = sample_config();
        cfg.live_trading_enabled = true;
        cfg.live_trading_ack = false;
        cfg.execution.enable_kalshi_trading = true;
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn validate_paper_without_secrets_ok() {
        let cfg = sample_config();
        assert!(cfg.validate().is_ok());
        assert!(cfg.execution.wallet_private_key.is_empty());
        assert!(cfg.claude.api_key.is_empty());
    }

    fn sample_config() -> BotConfig {
        BotConfig {
            database_path: "./data/test.db".into(),
            scan_interval_seconds: 5,
            min_market_volume: 1000.0,
            min_mispricing_threshold: 0.08,
            max_markets_per_cycle: 10,
            live_trading_enabled: false,
            live_trading_ack: false,
            fair_value_mode: FairValueMode::Mock,
            markets: MarketConfig {
                polymarket_api_url: "https://gamma-api.polymarket.com".into(),
                kalshi_api_base_url: "https://api.kalshi.com".into(),
                kalshi_api_key_id: String::new(),
                kalshi_private_key_path: String::new(),
                request_timeout_seconds: 30,
                categories: vec!["sports".into()],
                include_uncategorized: true,
            },
            claude: ClaudeConfig {
                api_key: String::new(),
                model: "claude-sonnet-4-5".into(),
                max_tokens: 1024,
                ensemble_size: 1,
                request_timeout_seconds: 30,
                mode: FairValueMode::Mock,
            },
            execution: ExecutionConfig {
                kalshi_api_base_url: "https://api.kalshi.com".into(),
                polygon_rpc_url: String::new(),
                wallet_private_key: String::new(),
                enable_mev_protection: true,
                max_concurrent_positions: 5,
                enable_polymarket_trading: false,
                enable_kalshi_trading: false,
                polymarket_user_api_key: None,
                polymarket_user_api_secret: None,
                polymarket_user_passphrase: None,
                polymarket_funder_address: None,
                polymarket_signature_type: 0,
                request_timeout_seconds: 30,
            },
            risk: RiskConfig {
                initial_bankroll: 50.0,
                max_drawdown: 0.2,
                kelly_cap: 0.06,
                survival_balance_threshold: 10.0,
                survival_min_mispricing: 0.15,
                survival_max_position_size: 0.02,
            },
            telegram: TelegramConfig {
                enabled: false,
                strict_errors: false,
                max_consecutive_failures: 3,
                fallback_log_path: "./logs/tg.log".into(),
                bot_token: String::new(),
                chat_id: String::new(),
                request_timeout_seconds: 15,
            },
        }
    }
}
