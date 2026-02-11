use anyhow::{Result, Context};
use serde::Deserialize;
use std::env;

#[derive(Debug, Clone, Deserialize)]
pub struct BotConfig {
    pub database_path: String,
    pub scan_interval_seconds: u64,
    pub min_market_volume: f64,
    pub min_mispricing_threshold: f64,
    
    pub markets: MarketConfig,
    pub claude: ClaudeConfig,
    pub execution: ExecutionConfig,
    pub risk: RiskConfig,
    pub telegram: TelegramConfig,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MarketConfig {
    pub polymarket_api_url: String,
    pub polymarket_api_key: String,
    pub kalshi_api_url: String,
    pub kalshi_email: String,
    pub kalshi_password: String,
    pub categories: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ClaudeConfig {
    pub api_key: String,
    pub model: String,
    pub max_tokens: u32,
    pub ensemble_size: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ExecutionConfig {
    pub polygon_rpc_url: String,
    pub wallet_private_key: String,
    pub enable_mev_protection: bool,
    pub max_concurrent_positions: usize,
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
    pub bot_token: String,
    pub chat_id: String,
}

impl BotConfig {
    pub fn from_env() -> Result<Self> {
        dotenv::dotenv().ok();

        Ok(BotConfig {
            database_path: env::var("DATABASE_PATH")
                .unwrap_or_else(|_| "/data/trades.db".to_string()),
            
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
            
            markets: MarketConfig {
                polymarket_api_url: env::var("POLYMARKET_API_URL")
                    .context("POLYMARKET_API_URL not set")?,
                polymarket_api_key: env::var("POLYMARKET_API_KEY")
                    .context("POLYMARKET_API_KEY not set")?,
                kalshi_api_url: env::var("KALSHI_API_URL")
                    .context("KALSHI_API_URL not set")?,
                kalshi_email: env::var("KALSHI_EMAIL")
                    .context("KALSHI_EMAIL not set")?,
                kalshi_password: env::var("KALSHI_PASSWORD")
                    .context("KALSHI_PASSWORD not set")?,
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
                ensemble_size: 3,
            },
            
            execution: ExecutionConfig {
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
                bot_token: env::var("TELEGRAM_BOT_TOKEN")
                    .context("TELEGRAM_BOT_TOKEN not set")?,
                chat_id: env::var("TELEGRAM_CHAT_ID")
                    .context("TELEGRAM_CHAT_ID not set")?,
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
        
        Ok(())
    }
}
