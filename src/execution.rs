use anyhow::Result;
use serde::{Deserialize, Serialize};
use reqwest::Client;
use crate::config::ExecutionConfig;
use crate::market::{Market, Platform};
use crate::strategy::FairValueEstimate;
use crate::risk::TradeSide;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Trade {
    pub id: String,
    pub market_id: String,
    pub platform: Platform,
    pub side: TradeSide,
    pub size_usd: f64,
    pub price: f64,
    pub timestamp: i64,
    pub status: TradeStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum TradeStatus {
    Pending,
    Filled,
    PartiallyFilled,
    Failed,
    Cancelled,
}

pub struct TradeExecutor {
    config: ExecutionConfig,
    client: Client,
}

impl TradeExecutor {
    pub fn new(config: ExecutionConfig) -> Result<Self> {
        Ok(Self {
            config,
            client: Client::new(),
        })
    }

    pub async fn execute_trade(
        &self,
        market: &Market,
        fair_value: &FairValueEstimate,
        size_usd: f64,
    ) -> Result<Trade> {
        let side = if fair_value.probability > market.current_price {
            TradeSide::Yes
        } else {
            TradeSide::No
        };

        let trade = match market.platform {
            Platform::Polymarket => {
                self.execute_polymarket_trade(market, side, size_usd).await?
            }
            Platform::Kalshi => {
                self.execute_kalshi_trade(market, side, size_usd).await?
            }
        };

        Ok(trade)
    }

    async fn execute_polymarket_trade(
        &self,
        market: &Market,
        side: TradeSide,
        size_usd: f64,
    ) -> Result<Trade> {
        tracing::info!(
            "Executing Polymarket trade: {} {} shares @ market",
            if side == TradeSide::Yes { "BUY YES" } else { "BUY NO" },
            size_usd
        );

        // For Polymarket, we need to:
        // 1. Sign an EIP-712 order
        // 2. Submit to CLOB
        // 3. Optionally use Flashbots for MEV protection

        // Simplified implementation (production would use ethers-rs properly)
        let order = self.create_polymarket_order(market, side, size_usd)?;
        
        // Submit order
        let url = "https://clob.polymarket.com/order";
        let response = self.client
            .post(url)
            .json(&order)
            .send()
            .await?;

        if !response.status().is_success() {
            let error = response.text().await?;
            anyhow::bail!("Polymarket order failed: {}", error);
        }

        let result: serde_json::Value = response.json().await?;
        
        Ok(Trade {
            id: result["orderId"]
                .as_str()
                .unwrap_or("unknown")
                .to_string(),
            market_id: market.id.clone(),
            platform: Platform::Polymarket,
            side,
            size_usd,
            price: market.current_price,
            timestamp: chrono::Utc::now().timestamp(),
            status: TradeStatus::Pending,
        })
    }

    async fn execute_kalshi_trade(
        &self,
        market: &Market,
        side: TradeSide,
        size_usd: f64,
    ) -> Result<Trade> {
        tracing::info!(
            "Executing Kalshi trade: {} {} contracts @ market",
            if side == TradeSide::Yes { "BUY YES" } else { "BUY NO" },
            size_usd
        );

        // Kalshi uses REST API for orders
        let url = "https://trading-api.kalshi.com/trade-api/v2/portfolio/orders";
        
        // Convert USD to number of contracts (Kalshi uses cents)
        let contracts = (size_usd * 100.0) as i64;
        
        let order = serde_json::json!({
            "ticker": market.id,
            "action": "buy",
            "side": if side == TradeSide::Yes { "yes" } else { "no" },
            "count": contracts,
            "type": "market",
        });

        let response = self.client
            .post(&url)
            .json(&order)
            .send()
            .await?;

        if !response.status().is_success() {
            let error = response.text().await?;
            anyhow::bail!("Kalshi order failed: {}", error);
        }

        let result: serde_json::Value = response.json().await?;
        
        Ok(Trade {
            id: result["order"]["order_id"]
                .as_str()
                .unwrap_or("unknown")
                .to_string(),
            market_id: market.id.clone(),
            platform: Platform::Kalshi,
            side,
            size_usd,
            price: market.current_price,
            timestamp: chrono::Utc::now().timestamp(),
            status: TradeStatus::Pending,
        })
    }

    fn create_polymarket_order(
        &self,
        market: &Market,
        side: TradeSide,
        size_usd: f64,
    ) -> Result<serde_json::Value> {
        // Simplified EIP-712 order structure
        // Production would use proper signing with ethers-rs
        
        let order = serde_json::json!({
            "market": market.id,
            "side": if side == TradeSide::Yes { 0 } else { 1 },
            "size": size_usd.to_string(),
            "price": market.current_price.to_string(),
            "taker": "wallet_address", // Would use actual wallet
            "maker": "clob_address",
            "timestamp": chrono::Utc::now().timestamp(),
        });

        Ok(order)
    }
}
