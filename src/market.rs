use crate::config::{category_allowed, MarketConfig};
use crate::kalshi::KalshiAuth;
use anyhow::Result;
use reqwest::Client;
use serde::{Deserialize, Serialize};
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

impl Platform {
    pub fn as_str(&self) -> &'static str {
        match self {
            Platform::Polymarket => "polymarket",
            Platform::Kalshi => "kalshi",
        }
    }
}

/// Shorten a market id for logs (e.g. `0xa467…e743`).
pub fn short_market_id(id: &str) -> String {
    let id = id.trim();
    if id.len() <= 12 {
        return id.to_string();
    }
    if id.starts_with("0x") && id.len() >= 10 {
        return format!("{}…{}", &id[..6], &id[id.len() - 4..]);
    }
    format!("{}…{}", &id[..4], &id[id.len() - 4..])
}

/// Truncate on Unicode char boundaries; append ellipsis when shortened.
pub fn truncate_title(title: &str, max_chars: usize) -> String {
    let trimmed = title.trim();
    if max_chars == 0 {
        return String::new();
    }
    let count = trimmed.chars().count();
    if count <= max_chars {
        return trimmed.to_string();
    }
    let take = max_chars.saturating_sub(1);
    let mut out: String = trimmed.chars().take(take).collect();
    out.push('…');
    out
}

/// Human-readable log label: truncated title + venue + short id.
pub fn format_market_label(market: &Market) -> String {
    let title = truncate_title(&market.title, 48);
    let title = if title.is_empty() {
        "(untitled)".to_string()
    } else {
        title
    };
    format!(
        "{title} [{}/{}]",
        market.platform.as_str(),
        short_market_id(&market.id)
    )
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
        let kalshi_auth =
            if config.kalshi_api_key_id.is_empty() || config.kalshi_private_key_path.is_empty() {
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

        match self.scan_polymarket().await {
            Ok(mut poly_markets) => markets.append(&mut poly_markets),
            Err(e) => tracing::warn!("Polymarket scan failed: {}", e),
        }

        if self.kalshi_auth.is_some() {
            match self.scan_kalshi().await {
                Ok(mut kalshi_markets) => markets.append(&mut kalshi_markets),
                Err(e) => tracing::warn!("Kalshi scan failed: {}", e),
            }
        } else {
            tracing::info!("Kalshi scan skipped (no API credentials configured — OK for paper)");
        }

        Ok(markets)
    }

    async fn scan_polymarket(&self) -> Result<Vec<Market>> {
        // Prefer active markets with a bounded page for demos / rate limits.
        let url = format!(
            "{}/markets?limit=100&active=true",
            self.config.polymarket_api_url.trim_end_matches('/')
        );

        let response = self.client.get(&url).send().await?;
        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            anyhow::bail!("Polymarket Gamma HTTP {status}: {body}");
        }

        let data: serde_json::Value = response.json().await?;
        parse_polymarket_response(
            &data,
            &self.config.categories,
            self.config.include_uncategorized,
        )
    }

    async fn scan_kalshi(&self) -> Result<Vec<Market>> {
        let path = "/trade-api/v2/markets?limit=200";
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

        let data: serde_json::Value = response.json().await?;
        parse_kalshi_response(
            &data,
            &self.config.categories,
            self.config.include_uncategorized,
        )
    }
}

/// Parse Gamma `/markets` payloads. Tolerates camelCase fields, string numerics,
/// and JSON-encoded arrays used by the current public API.
pub fn parse_polymarket_response(
    data: &serde_json::Value,
    categories: &[String],
    include_uncategorized: bool,
) -> Result<Vec<Market>> {
    let markets_array = data
        .as_array()
        .ok_or_else(|| anyhow::anyhow!("Expected array from Polymarket Gamma"))?;

    let mut markets = Vec::new();

    for market_data in markets_array {
        let category = normalize_category(market_data);
        if !category_allowed(categories, &category, include_uncategorized) {
            continue;
        }

        let id = first_str(market_data, &["conditionId", "condition_id", "id"])
            .unwrap_or_default()
            .to_string();
        if id.is_empty() {
            continue;
        }

        let title = first_str(market_data, &["question", "title"])
            .unwrap_or_default()
            .to_string();

        let volume = parse_number_field(market_data, &["volume", "volumeNum"]).unwrap_or(0.0);
        let liquidity =
            parse_number_field(market_data, &["liquidity", "liquidityNum"]).unwrap_or(0.0);
        let current_price = parse_yes_price(market_data).unwrap_or(0.5);
        let end_date = parse_end_date(market_data);

        markets.push(Market {
            id,
            token_id: extract_polymarket_token_id(market_data),
            platform: Platform::Polymarket,
            title,
            category,
            volume,
            current_price,
            liquidity,
            end_date,
            outcomes: vec!["YES".to_string(), "NO".to_string()],
        });
    }

    Ok(markets)
}

pub fn parse_kalshi_response(
    data: &serde_json::Value,
    categories: &[String],
    include_uncategorized: bool,
) -> Result<Vec<Market>> {
    let markets_array = data["markets"]
        .as_array()
        .ok_or_else(|| anyhow::anyhow!("Expected markets array"))?;

    let mut markets = Vec::new();

    for market_data in markets_array {
        let category = normalize_category(market_data);
        if !category_allowed(categories, &category, include_uncategorized) {
            continue;
        }

        let id = market_data["ticker"].as_str().unwrap_or("").to_string();
        if id.is_empty() {
            continue;
        }

        markets.push(Market {
            id,
            token_id: None,
            platform: Platform::Kalshi,
            title: market_data["title"].as_str().unwrap_or("").to_string(),
            category,
            volume: parse_number_field(market_data, &["volume"]).unwrap_or(0.0),
            current_price: parse_number_field(market_data, &["yes_price", "yes_bid"])
                .map(|cents| cents / 100.0)
                .unwrap_or(0.5),
            liquidity: parse_number_field(market_data, &["open_interest", "liquidity"])
                .unwrap_or(0.0),
            end_date: market_data["close_time"].as_i64().unwrap_or(0),
            outcomes: vec!["YES".to_string(), "NO".to_string()],
        });
    }

    Ok(markets)
}

fn normalize_category(market_data: &serde_json::Value) -> String {
    // Only the explicit `category` field counts for allow-list matching.
    // Do NOT fall back to groupItemTitle — Gamma often leaves category null while
    // groupItemTitle holds an unrelated label, which would drop every market.
    first_str(market_data, &["category"])
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty() && s != "null" && s != "none")
        .unwrap_or_else(|| "uncategorized".to_string())
}

fn first_str<'a>(obj: &'a serde_json::Value, keys: &[&str]) -> Option<&'a str> {
    for key in keys {
        if let Some(s) = obj.get(*key).and_then(|v| v.as_str()) {
            return Some(s);
        }
    }
    None
}

fn parse_number_field(obj: &serde_json::Value, keys: &[&str]) -> Option<f64> {
    for key in keys {
        if let Some(v) = obj.get(*key) {
            if let Some(n) = v.as_f64() {
                return Some(n);
            }
            if let Some(s) = v.as_str() {
                if let Ok(n) = s.parse::<f64>() {
                    return Some(n);
                }
            }
            if let Some(n) = v.as_i64() {
                return Some(n as f64);
            }
        }
    }
    None
}

fn parse_yes_price(market_data: &serde_json::Value) -> Option<f64> {
    // Prefer outcomePrices / outcome_prices (YES first).
    for key in ["outcomePrices", "outcome_prices"] {
        if let Some(v) = market_data.get(key) {
            if let Some(arr) = v.as_array() {
                if let Some(p) = arr.first().and_then(json_to_f64) {
                    return Some(p.clamp(0.0, 1.0));
                }
            }
            if let Some(raw) = v.as_str() {
                if let Ok(parsed) = serde_json::from_str::<Vec<serde_json::Value>>(raw) {
                    if let Some(p) = parsed.first().and_then(json_to_f64) {
                        return Some(p.clamp(0.0, 1.0));
                    }
                }
            }
        }
    }
    parse_number_field(market_data, &["lastTradePrice", "bestBid"]).map(|p| {
        if p > 1.0 {
            (p / 100.0).clamp(0.0, 1.0)
        } else {
            p.clamp(0.0, 1.0)
        }
    })
}

fn json_to_f64(v: &serde_json::Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
}

fn parse_end_date(market_data: &serde_json::Value) -> i64 {
    for key in ["endDate", "end_date_iso", "endDateIso"] {
        if let Some(s) = market_data.get(key).and_then(|v| v.as_str()) {
            if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(s) {
                return dt.timestamp();
            }
        }
    }
    0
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_gamma_null_category_and_string_fields() {
        let payload = json!([
            {
                "conditionId": "0xabc",
                "question": "Example market?",
                "category": null,
                "groupItemTitle": "Some Group Label That Is Not A Category",
                "volume": "15000.5",
                "liquidity": "1000",
                "outcomePrices": "[\"0.42\", \"0.58\"]",
                "endDate": "2027-01-01T00:00:00Z",
                "clobTokenIds": "[\"tok1\", \"tok2\"]"
            },
            {
                "conditionId": "0xdrop",
                "question": "Filtered named category",
                "category": "politics",
                "volume": "999999",
                "outcomePrices": "[\"0.5\", \"0.5\"]"
            }
        ]);

        let cats = vec!["sports".to_string()];
        let markets = parse_polymarket_response(&payload, &cats, true).unwrap();
        assert_eq!(markets.len(), 1);
        assert_eq!(markets[0].id, "0xabc");
        assert_eq!(markets[0].category, "uncategorized");
        assert!((markets[0].volume - 15000.5).abs() < 1e-6);
        assert!((markets[0].current_price - 0.42).abs() < 1e-6);
        assert_eq!(markets[0].token_id.as_deref(), Some("tok1"));
    }

    #[test]
    fn market_label_is_readable() {
        let market = Market {
            id: "0xa467b14d51f01b957109d9cbb1d6c124fab2a089d52ed8f471d23c2812e743b7".into(),
            token_id: None,
            platform: Platform::Polymarket,
            title: "Xi Jinping out before 2027?".into(),
            category: "uncategorized".into(),
            volume: 1.0,
            current_price: 0.02,
            liquidity: 1.0,
            end_date: 0,
            outcomes: vec![],
        };
        let label = format_market_label(&market);
        assert_eq!(
            label,
            "Xi Jinping out before 2027? [polymarket/0xa467…43b7]"
        );
    }

    #[test]
    fn truncate_title_respects_char_boundary() {
        assert_eq!(truncate_title("abcdef", 10), "abcdef");
        assert_eq!(truncate_title("abcdefghij", 5), "abcd…");
    }

    #[test]
    fn parses_real_gamma_fixture_sample() {
        let raw = include_str!("../tests/fixtures/gamma_sample.json");
        let payload: serde_json::Value = serde_json::from_str(raw).unwrap();
        let cats = vec![
            "weather".into(),
            "sports".into(),
            "crypto".into(),
            "elections".into(),
            "news".into(),
        ];
        let markets = parse_polymarket_response(&payload, &cats, true).unwrap();
        assert!(
            markets.len() >= 3,
            "expected multiple Gamma markets with null category, got {}",
            markets.len()
        );
        assert!(markets.iter().all(|m| m.category == "uncategorized"));
        assert!(markets.iter().all(|m| m.volume > 10_000.0));
    }

    #[test]
    fn drops_uncategorized_when_disabled() {
        let payload = json!([{
            "conditionId": "0xabc",
            "question": "Example",
            "category": null,
            "volume": "20000",
            "outcomePrices": "[\"0.5\", \"0.5\"]"
        }]);
        let markets = parse_polymarket_response(&payload, &[], false).unwrap();
        assert!(markets.is_empty());
    }
}
