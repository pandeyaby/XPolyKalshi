use anyhow::Result;
use serde::{Deserialize, Serialize};
use reqwest::Client;
use crate::config::MarketConfig;
use crate::kalshi::KalshiAuth;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Market {
    pub id: String,
    pub token_id: Option<String>,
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
    kalshi_auth: Option<KalshiAuth>,
}

impl MarketScanner {
    pub fn new(config: MarketConfig) -> Result<Self> {
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(config.request_timeout_seconds))
            .build()?;
        let kalshi_auth = if config.kalshi_api_key_id.is_empty() || config.kalshi_private_key_path.is_empty() {
            None
        } else {
            Some(KalshiAuth::from_pem_file(
                config.kalshi_api_key_id.clone(),
                &config.kalshi_private_key_path,
            )?)
        };

        Ok(Self {
            config,
            client,
            kalshi_auth,
        })
    }

    pub async fn scan(&self) -> Result<Vec<Market>> {
        let mut markets = Vec::new();

        // Scan Polymarket
        match self.scan_polymarket().await {
            Ok(mut poly_markets) => markets.append(&mut poly_markets),
            Err(e) => tracing::warn!("Polymarket scan failed: {}", e),
        }

        // Scan Kalshi
        if self.kalshi_auth.is_some() {
            match self.scan_kalshi().await {
                Ok(mut kalshi_markets) => markets.append(&mut kalshi_markets),
                Err(e) => tracing::warn!("Kalshi scan failed: {}", e),
            }
        } else {
            tracing::warn!("Kalshi scan skipped (no API credentials configured)");
        }

        Ok(markets)
    }

    async fn scan_polymarket(&self) -> Result<Vec<Market>> {
        let url = format!("{}/markets", self.config.polymarket_api_url);
        
        let response = self.client
            .get(&url)
            .send()
            .await?;

        let data: serde_json::Value = response.json().await?;
        let markets = self.parse_polymarket_response(data)?;

        Ok(markets)
    }

    async fn scan_kalshi(&self) -> Result<Vec<Market>> {
        let path = "/trade-api/v2/markets?limit=200";
        let auth = self.kalshi_auth.as_ref()
            .ok_or_else(|| anyhow::anyhow!("Kalshi auth is not configured"))?;
        let headers = auth.signed_headers("GET", path)?;
        let url = format!("{}{}", self.config.kalshi_api_base_url, path);
        let response = self.client
            .get(&url)
            .header(&headers[0].0, &headers[0].1)
            .header(&headers[1].0, &headers[1].1)
            .header(&headers[2].0, &headers[2].1)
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
                token_id: extract_polymarket_token_id(market_data),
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
                token_id: None,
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

fn extract_polymarket_token_id(market_data: &serde_json::Value) -> Option<String> {
    // Gamma has evolved over time; tolerate either array or JSON-string payloads.
    if let Some(arr) = market_data["clobTokenIds"].as_array() {
        return arr.first().and_then(|v| v.as_str()).map(|s| s.to_string());
    }
    if let Some(raw) = market_data["clobTokenIds"].as_str() {
        if raw.starts_with('[') {
            if let Ok(parsed) = serde_json::from_str::<Vec<String>>(raw) {
                return parsed.first().cloned();
            }
        }
        if !raw.is_empty() {
            return Some(raw.to_string());
        }
    }
    None
}
