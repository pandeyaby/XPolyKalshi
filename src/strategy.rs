use crate::config::{ClaudeConfig, FairValueMode};
use crate::market::Market;
use anyhow::Result;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FairValueEstimate {
    pub probability: f64, // 0-1
    pub confidence: f64,  // 0-1
    pub reasoning: String,
    pub data_sources: Vec<String>,
}

pub struct FairValueEngine {
    config: ClaudeConfig,
    client: Client,
}

impl FairValueEngine {
    pub fn new(config: ClaudeConfig) -> Result<Self> {
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(config.request_timeout_seconds))
            .build()?;
        Ok(Self { config, client })
    }

    pub async fn estimate(&self, market: &Market) -> Result<FairValueEstimate> {
        match self.config.mode {
            FairValueMode::Mock => Ok(mock_fair_value(market)),
            FairValueMode::Claude => self.estimate_claude(market).await,
        }
    }

    async fn estimate_claude(&self, market: &Market) -> Result<FairValueEstimate> {
        // Ensemble approach: run multiple prompts and average
        let mut probabilities = Vec::new();
        let mut reasonings = Vec::new();

        for i in 0..self.config.ensemble_size {
            let prompt = self.build_prompt(market, i);

            match self.query_claude(&prompt).await {
                Ok(result) => {
                    probabilities.push(result.probability);
                    reasonings.push(result.reasoning);
                }
                Err(e) => {
                    tracing::warn!("Claude query {} failed: {}", i, e);
                }
            }
        }

        if probabilities.is_empty() {
            anyhow::bail!("All Claude queries failed");
        }

        let avg_probability = probabilities.iter().sum::<f64>() / probabilities.len() as f64;

        let variance = probabilities
            .iter()
            .map(|p| (p - avg_probability).powi(2))
            .sum::<f64>()
            / probabilities.len() as f64;
        let std_dev = variance.sqrt();
        let confidence = (1.0 - std_dev).clamp(0.0, 1.0);

        Ok(FairValueEstimate {
            probability: avg_probability,
            confidence,
            reasoning: reasonings.join(" | "),
            data_sources: vec!["Claude AI".to_string(), "Market data".to_string()],
        })
    }

    fn build_prompt(&self, market: &Market, variant: usize) -> String {
        let base_prompt = format!(
            "Analyze this prediction market and estimate the fair probability.\n\n\
            Market: {}\n\
            Category: {}\n\
            Current price: {:.1}%\n\
            End date: {}\n\n",
            market.title,
            market.category,
            market.current_price * 100.0,
            chrono::DateTime::<chrono::Utc>::from_timestamp(market.end_date, 0)
                .map(|dt| dt.format("%Y-%m-%d").to_string())
                .unwrap_or_else(|| "Unknown".to_string())
        );

        let context = match market.category.as_str() {
            "weather" => "Consider weather patterns, historical data, and forecast models (GFS/ECMWF).",
            "sports" => "Consider team stats, injury reports, historical matchups, and betting lines.",
            "crypto" => "Consider on-chain metrics, market sentiment, technical indicators, and macroeconomic factors.",
            "elections" => "Consider polling data, historical trends, demographics, and recent news.",
            "news" => "Consider recent developments, expert analysis, and likelihood of events.",
            _ => "Consider all available data and expert analysis.",
        };

        let instruction = match variant {
            0 => "Provide your best estimate as a percentage probability for YES outcome.",
            1 => "Think step-by-step and estimate the probability this resolves to YES.",
            2 => "What's the fair market probability? Consider biases and recent data.",
            _ => "Estimate YES probability based on current information.",
        };

        format!(
            "{}{}\n\n{}\n\n\
            Respond with JSON:\n\
            {{\n  \
              \"probability\": <0-100>,\n  \
              \"reasoning\": \"<brief explanation>\"\n\
            }}",
            base_prompt, context, instruction
        )
    }

    async fn query_claude(&self, prompt: &str) -> Result<FairValueEstimate> {
        let url = "https://api.anthropic.com/v1/messages";

        let body = serde_json::json!({
            "model": self.config.model,
            "max_tokens": self.config.max_tokens,
            "messages": [{
                "role": "user",
                "content": prompt
            }]
        });

        let response = self
            .client
            .post(url)
            .header("x-api-key", &self.config.api_key)
            .header("anthropic-version", "2023-06-01")
            .header("content-type", "application/json")
            .json(&body)
            .send()
            .await?;

        if !response.status().is_success() {
            let error_text = response.text().await?;
            anyhow::bail!("Claude API error: {}", error_text);
        }

        let data: serde_json::Value = response.json().await?;

        let content = data["content"][0]["text"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("No content in response"))?;

        let json_start = content
            .find('{')
            .ok_or_else(|| anyhow::anyhow!("No JSON found"))?;
        let json_end = content
            .rfind('}')
            .ok_or_else(|| anyhow::anyhow!("No JSON found"))?
            + 1;
        let json_str = &content[json_start..json_end];

        let parsed: serde_json::Value = serde_json::from_str(json_str)?;

        let probability = parsed["probability"]
            .as_f64()
            .ok_or_else(|| anyhow::anyhow!("No probability"))?
            / 100.0;

        let reasoning = parsed["reasoning"]
            .as_str()
            .unwrap_or("No reasoning provided")
            .to_string();

        Ok(FairValueEstimate {
            probability: probability.clamp(0.0, 1.0),
            confidence: 0.8,
            reasoning,
            data_sources: vec!["Claude AI".to_string()],
        })
    }
}

/// Offline deterministic fair value used for paper demos without Anthropic.
/// Clearly labeled as MOCK in reasoning/data_sources. Not for live trading decisions.
pub fn mock_fair_value(market: &Market) -> FairValueEstimate {
    let mut hasher = DefaultHasher::new();
    market.id.hash(&mut hasher);
    market.title.hash(&mut hasher);
    let h = hasher.finish();

    // Stable pseudo-edge in roughly [-0.12, +0.12] so some markets clear an 8% threshold.
    let offset = ((h % 2401) as f64 / 2400.0) * 0.24 - 0.12;
    let probability = (market.current_price + offset).clamp(0.01, 0.99);

    FairValueEstimate {
        probability,
        confidence: 0.35,
        reasoning: format!(
            "[MOCK] Offline fair-value demo estimate for '{}' (not a real model). \
             Offset {:+.1}% from market mid for paper testing only.",
            market.title,
            offset * 100.0
        ),
        data_sources: vec![
            "Mock fair value (offline)".to_string(),
            "Market mid price".to_string(),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::market::Platform;

    #[test]
    fn mock_is_deterministic_and_labeled() {
        let market = Market {
            id: "m1".into(),
            token_id: None,
            platform: Platform::Polymarket,
            title: "Test?".into(),
            category: "uncategorized".into(),
            volume: 20_000.0,
            current_price: 0.40,
            liquidity: 1_000.0,
            end_date: 0,
            outcomes: vec![],
        };
        let a = mock_fair_value(&market);
        let b = mock_fair_value(&market);
        assert!((a.probability - b.probability).abs() < 1e-12);
        assert!(a.reasoning.contains("[MOCK]"));
        assert!(a.data_sources.iter().any(|s| s.contains("Mock fair value")));
    }
}
