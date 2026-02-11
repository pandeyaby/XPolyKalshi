use anyhow::Result;
use serde::{Deserialize, Serialize};
use reqwest::Client;
use crate::config::MarketConfig;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Market {
    pub id: String,
    pub platform: Platform,
    pub title: String,
    pub category: String,
    pub volume: f64,
    pub current_price: f64, // YES probability (0-1)
    pub liquidity: f64,
    pub end_date: i64,
    pub outcomes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum Platform {
    Polymarket,
    Kalshi,
}

pub struct MarketScanner {
    config: MarketConfig,
    client: Client,
}

impl MarketScanner {
    pub fn new(config: MarketConfig) -> Self {
        Self {
            config,
            client: Client::new(),
        }
    }

    pub async fn scan(&self) -> Result<Vec<Market>> {
        let mut markets = Vec::new();

        // Scan Polymarket
        match self.scan_polymarket().await {
            Ok(mut poly_markets) => markets.append(&mut poly_markets),
            Err(e) => tracing::warn!("Polymarket scan failed: {}", e),
        }

        // Scan Kalshi
        match self.scan_kalshi().await {
            Ok(mut kalshi_markets) => markets.append(&mut kalshi_markets),
            Err(e) => tracing::warn!("Kalshi scan failed: {}", e),
        }

        Ok(markets)
    }

    async fn scan_polymarket(&self) -> Result<Vec<Market>> {
        let url = format!("{}/markets", self.config.polymarket_api_url);
        
        let response = self.client
            .get(&url)
            .header("Authorization", format!("Bearer {}", self.config.polymarket_api_key))
            .send()
            .await?;

        let data: serde_json::Value = response.json().await?;
        let markets = self.parse_polymarket_response(data)?;

        Ok(markets)
    }

    async fn scan_kalshi(&self) -> Result<Vec<Market>> {
        // First, authenticate
        let auth_url = format!("{}/login", self.config.kalshi_api_url);
        let auth_body = serde_json::json!({
            "email": self.config.kalshi_email,
            "password": self.config.kalshi_password,
        });

        let auth_response = self.client
            .post(&auth_url)
            .json(&auth_body)
            .send()
            .await?;

        let auth_data: serde_json::Value = auth_response.json().await?;
        let token = auth_data["token"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("No auth token in response"))?;

        // Fetch markets
        let url = format!("{}/markets", self.config.kalshi_api_url);
        let response = self.client
            .get(&url)
            .header("Authorization", format!("Bearer {}", token))
            .send()
            .await?;

        let data: serde_json::Value = response.json().await?;
        let markets = self.parse_kalshi_response(data)?;

        Ok(markets)
    }

    fn parse_polymarket_response(&self, data: serde_json::Value) -> Result<Vec<Market>> {
        let markets_array = data
            .as_array()
            .ok_or_else(|| anyhow::anyhow!("Expected array"))?;

        let mut markets = Vec::new();

        for market_data in markets_array {
            // Filter by category
            let category = market_data["category"]
                .as_str()
                .unwrap_or("other")
                .to_lowercase();
            
            if !self.config.categories.contains(&category) {
                continue;
            }

            let market = Market {
                id: market_data["condition_id"]
                    .as_str()
                    .unwrap_or("")
                    .to_string(),
                platform: Platform::Polymarket,
                title: market_data["question"]
                    .as_str()
                    .unwrap_or("")
                    .to_string(),
                category,
                volume: market_data["volume"]
                    .as_f64()
                    .unwrap_or(0.0),
                current_price: market_data["outcome_prices"]
                    .as_array()
                    .and_then(|arr| arr.get(0))
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.5),
                liquidity: market_data["liquidity"]
                    .as_f64()
                    .unwrap_or(0.0),
                end_date: market_data["end_date_iso"]
                    .as_str()
                    .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
                    .map(|dt| dt.timestamp())
                    .unwrap_or(0),
                outcomes: vec!["YES".to_string(), "NO".to_string()],
            };

            markets.push(market);
        }

        Ok(markets)
    }

    fn parse_kalshi_response(&self, data: serde_json::Value) -> Result<Vec<Market>> {
        let markets_array = data["markets"]
            .as_array()
            .ok_or_else(|| anyhow::anyhow!("Expected markets array"))?;

        let mut markets = Vec::new();

        for market_data in markets_array {
            let category = market_data["category"]
                .as_str()
                .unwrap_or("other")
                .to_lowercase();
            
            if !self.config.categories.contains(&category) {
                continue;
            }

            let market = Market {
                id: market_data["ticker"]
                    .as_str()
                    .unwrap_or("")
                    .to_string(),
                platform: Platform::Kalshi,
                title: market_data["title"]
                    .as_str()
                    .unwrap_or("")
                    .to_string(),
                category,
                volume: market_data["volume"]
                    .as_f64()
                    .unwrap_or(0.0),
                current_price: market_data["yes_price"]
                    .as_f64()
                    .unwrap_or(0.5) / 100.0, // Kalshi uses cents
                liquidity: market_data["open_interest"]
                    .as_f64()
                    .unwrap_or(0.0),
                end_date: market_data["close_time"]
                    .as_i64()
                    .unwrap_or(0),
                outcomes: vec!["YES".to_string(), "NO".to_string()],
            };

            markets.push(market);
        }

        Ok(markets)
    }
}
