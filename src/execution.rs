use crate::config::{live_orders_allowed_for_venue, ExecutionConfig};
use crate::kalshi::KalshiAuth;
use crate::market::{Market, Platform};
use crate::risk::TradeSide;
use crate::strategy::FairValueEstimate;
use anyhow::Result;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::time::Duration;
use uuid::Uuid;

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
    kalshi_auth: Option<KalshiAuth>,
    live_trading_enabled: bool,
    live_trading_ack: bool,
}

impl TradeExecutor {
    pub fn new(
        config: ExecutionConfig,
        kalshi_api_key_id: String,
        kalshi_private_key_path: &str,
        live_trading_enabled: bool,
        live_trading_ack: bool,
    ) -> Result<Self> {
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(config.request_timeout_seconds))
            .build()?;
        // Never load private keys unless live trading is fully armed for Kalshi.
        let kalshi_auth = if live_orders_allowed_for_venue(
            live_trading_enabled,
            live_trading_ack,
            config.enable_kalshi_trading,
        ) && !kalshi_api_key_id.is_empty()
            && !kalshi_private_key_path.is_empty()
        {
            Some(KalshiAuth::from_pem_file(
                kalshi_api_key_id,
                kalshi_private_key_path,
            )?)
        } else {
            None
        };

        Ok(Self {
            config,
            client,
            kalshi_auth,
            live_trading_enabled,
            live_trading_ack,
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

        let venue_enabled = match market.platform {
            Platform::Polymarket => self.config.enable_polymarket_trading,
            Platform::Kalshi => self.config.enable_kalshi_trading,
        };

        // Defense in depth: paper-simulate unless live + ack + venue are all set.
        if !live_orders_allowed_for_venue(
            self.live_trading_enabled,
            self.live_trading_ack,
            venue_enabled,
        ) {
            return Ok(self.simulate_trade(market, side, size_usd));
        }

        let trade = match market.platform {
            Platform::Polymarket => {
                self.execute_polymarket_trade(market, side, size_usd)
                    .await?
            }
            Platform::Kalshi => self.execute_kalshi_trade(market, side, size_usd).await?,
        };

        Ok(trade)
    }

    pub async fn fetch_live_balances(&self) -> Result<(f64, f64)> {
        if !self.live_trading_enabled || !self.live_trading_ack {
            anyhow::bail!("live balance fetch requested while live trading is not fully armed");
        }

        let poly_balance = 0.0;
        let kalshi_balance = if self.config.enable_kalshi_trading {
            self.fetch_kalshi_balance().await?
        } else {
            0.0
        };

        Ok((poly_balance, kalshi_balance))
    }

    fn simulate_trade(&self, market: &Market, side: TradeSide, size_usd: f64) -> Trade {
        Trade {
            id: format!("paper-{}", Uuid::new_v4()),
            market_id: market.id.clone(),
            platform: market.platform.clone(),
            side,
            size_usd,
            price: market.current_price,
            timestamp: chrono::Utc::now().timestamp(),
            status: TradeStatus::Filled,
        }
    }

    async fn execute_polymarket_trade(
        &self,
        market: &Market,
        side: TradeSide,
        size_usd: f64,
    ) -> Result<Trade> {
        let _ = (market, side, size_usd);
        anyhow::bail!(
            "Polymarket live execution is intentionally blocked until audited EIP-712 order signing is implemented end-to-end"
        );
    }

    async fn execute_kalshi_trade(
        &self,
        market: &Market,
        side: TradeSide,
        size_usd: f64,
    ) -> Result<Trade> {
        tracing::info!(
            "Executing Kalshi trade: {} {} contracts @ market",
            if side == TradeSide::Yes {
                "BUY YES"
            } else {
                "BUY NO"
            },
            size_usd
        );

        let path = "/trade-api/v2/portfolio/orders";
        let url = format!("{}{}", self.config.kalshi_api_base_url, path);
        let auth = self
            .kalshi_auth
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Kalshi auth is not configured"))?;
        let headers = auth.signed_headers("POST", path)?;

        // Approximate contracts from notional and side-specific per-contract cost.
        let contract_cost = match side {
            TradeSide::Yes => market.current_price.max(0.01),
            TradeSide::No => (1.0 - market.current_price).max(0.01),
        };
        let contracts = (size_usd / contract_cost).floor() as i64;
        if contracts <= 0 {
            anyhow::bail!("Order too small after contract sizing");
        }

        let order = serde_json::json!({
            "ticker": market.id,
            "action": "buy",
            "side": if side == TradeSide::Yes { "yes" } else { "no" },
            "count": contracts,
            "type": "market",
            "client_order_id": Uuid::new_v4().to_string(),
        });

        let response = self
            .client
            .post(&url)
            .header(&headers[0].0, &headers[0].1)
            .header(&headers[1].0, &headers[1].1)
            .header(&headers[2].0, &headers[2].1)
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
                .or_else(|| result["order_id"].as_str())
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

    async fn fetch_kalshi_balance(&self) -> Result<f64> {
        let path = "/trade-api/v2/portfolio/balance";
        let auth = self
            .kalshi_auth
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Kalshi auth is not configured"))?;
        let headers = auth.signed_headers("GET", path)?;
        let url = format!("{}{}", self.config.kalshi_api_base_url, path);
        let response = self
            .client
            .get(&url)
            .header(&headers[0].0, &headers[0].1)
            .header(&headers[1].0, &headers[1].1)
            .header(&headers[2].0, &headers[2].1)
            .send()
            .await?;

        if !response.status().is_success() {
            let error = response.text().await?;
            anyhow::bail!("Kalshi balance request failed: {}", error);
        }

        let payload: serde_json::Value = response.json().await?;
        let cents = payload["balance"]
            .as_i64()
            .or_else(|| payload["cash_balance"].as_i64())
            .unwrap_or(0);
        Ok(cents as f64 / 100.0)
    }
}
