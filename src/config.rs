use anyhow::{Result, Context};
use serde::Deserialize;
use std::env;

#[derive(Debug, Clone, Deserialize)]
pub struct BotConfig {
    pub database_path: String,
    pub scan_interval_seconds: u64,
    pub min_market_volume: f64,
    pub min_mispricing_threshold: f64,
    pub live_trading_enabled: bool,
    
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
}

#[derive(Debug, Clone, Deserialize)]
pub struct ClaudeConfig {
    pub api_key: String,
    pub model: String,
    pub max_tokens: u32,
    pub ensemble_size: usize,
    pub request_timeout_seconds: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ExecutionConfig {
    pub kalshi_api_base_url: String,
    pub polygon_rpc_url: String,
    pub wallet_private_key: String,
    pub enable_mev_protection: bool,
    pub max_concurrent_positions: usize,
    pub enable_polymarket_trading: bool,
    pub enable_kalshi_trading: bool,
    pub polymarket_user_api_key: Option<String>,
    pub polymarket_user_api_secret: Option<String>,
    pub polymarket_user_passphrase: Option<String>,
    pub polymarket_funder_address: Option<String>,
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

impl BotConfig {
    pub fn from_env() -> Result<Self> {
        dotenv::dotenv().ok();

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
            live_trading_enabled: env::var("LIVE_TRADING_ENABLED")
                .unwrap_or_else(|_| "false".to_string())
                .parse()
                .unwrap_or(false),
            
            markets: MarketConfig {
                polymarket_api_url: env::var("POLYMARKET_API_URL")
                    .context("POLYMARKET_API_URL not set")?,
                kalshi_api_base_url: env::var("KALSHI_API_BASE_URL")
                    .unwrap_or_else(|_| "https://api.kalshi.com".to_string()),
                kalshi_api_key_id: env::var("KALSHI_API_KEY_ID")
                    .unwrap_or_default(),
                kalshi_private_key_path: env::var("KALSHI_PRIVATE_KEY_PATH")
                    .unwrap_or_default(),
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
            },
            
            claude: ClaudeConfig {
                api_key: env::var("ANTHROPIC_API_KEY")
                    .context("ANTHROPIC_API_KEY not set")?,
                model: env::var("CLAUDE_MODEL")
                    .unwrap_or_else(|_| "claude-sonnet-4-5".to_string()),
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
            },
            
            execution: ExecutionConfig {
                kalshi_api_base_url: env::var("KALSHI_API_BASE_URL")
                    .unwrap_or_else(|_| "https://api.kalshi.com".to_string()),
                polygon_rpc_url: env::var("POLYGON_RPC_URL")
                    .context("POLYGON_RPC_URL not set")?,
                wallet_private_key: env::var("POLYMARKET_WALLET_PRIVATE_KEY")
                    .context("POLYMARKET_WALLET_PRIVATE_KEY not set")?,
                enable_mev_protection: env::var("ENABLE_MEV_PROTECTION")
                    .unwrap_or_else(|_| "true".to_string())
                    .parse()
                    .unwrap_or(true),
                max_concurrent_positions: env::var("MAX_CONCURRENT_POSITIONS")
                    .unwrap_or_else(|_| "10".to_string())
                    .parse()
                    .context("Invalid MAX_CONCURRENT_POSITIONS")?,
                enable_polymarket_trading: env::var("ENABLE_POLYMARKET_TRADING")
                    .unwrap_or_else(|_| "false".to_string())
                    .parse()
                    .unwrap_or(false),
                enable_kalshi_trading: env::var("ENABLE_KALSHI_TRADING")
                    .unwrap_or_else(|_| "true".to_string())
                    .parse()
                    .unwrap_or(true),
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
                enabled: env::var("ENABLE_TELEGRAM_NOTIFICATIONS")
                    .unwrap_or_else(|_| "true".to_string())
                    .parse()
                    .unwrap_or(true),
                strict_errors: env::var("STRICT_TELEGRAM_NOTIFICATIONS")
                    .unwrap_or_else(|_| "false".to_string())
                    .parse()
                    .unwrap_or(false),
                max_consecutive_failures: env::var("TELEGRAM_MAX_CONSECUTIVE_FAILURES")
                    .unwrap_or_else(|_| "3".to_string())
                    .parse()
                    .context("Invalid TELEGRAM_MAX_CONSECUTIVE_FAILURES")?,
                fallback_log_path: env::var("TELEGRAM_FALLBACK_LOG_PATH")
                    .unwrap_or_else(|_| "./logs/telegram-fallback.log".to_string()),
                bot_token: env::var("TELEGRAM_BOT_TOKEN")
                    .unwrap_or_default(),
                chat_id: env::var("TELEGRAM_CHAT_ID")
                    .unwrap_or_default(),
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

        if !self.execution.enable_kalshi_trading && !self.execution.enable_polymarket_trading {
            anyhow::bail!("at least one trading platform must be enabled");
        }

        if self.live_trading_enabled {
            if self.execution.enable_kalshi_trading
                && (self.markets.kalshi_api_key_id.is_empty() || self.markets.kalshi_private_key_path.is_empty())
            {
                anyhow::bail!("live trading enabled, but Kalshi API credentials are missing");
            }

            if self.execution.enable_polymarket_trading {
                let has_poly_creds = self.execution.polymarket_user_api_key.is_some()
                    && self.execution.polymarket_user_api_secret.is_some()
                    && self.execution.polymarket_user_passphrase.is_some()
                    && self.execution.polymarket_funder_address.is_some();
                if !has_poly_creds {
                    anyhow::bail!("live Polymarket trading requires POLYMARKET_USER_API_KEY/SECRET/PASSPHRASE and POLYMARKET_FUNDER_ADDRESS");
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
}
