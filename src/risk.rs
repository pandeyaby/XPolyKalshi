use crate::config::RiskConfig;
use crate::market::Market;
use crate::strategy::FairValueEstimate;
use anyhow::Result;
use serde::{Deserialize, Serialize};

pub struct RiskManager {
    config: RiskConfig,
    max_concurrent_positions: usize,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct PositionSizingResult {
    pub size_usd: f64,
    pub side: TradeSide,
    pub kelly_fraction: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum TradeSide {
    Yes,
    No,
}

impl RiskManager {
    pub fn new(config: RiskConfig, max_concurrent_positions: usize) -> Self {
        Self {
            config,
            max_concurrent_positions,
        }
    }

    pub fn calculate_position_size(
        &self,
        balance: f64,
        market: &Market,
        fair_value: &FairValueEstimate,
    ) -> Result<f64> {
        // Determine side
        let side = if fair_value.probability > market.current_price {
            TradeSide::Yes
        } else {
            TradeSide::No
        };

        // Calculate edge
        let market_prob = match side {
            TradeSide::Yes => market.current_price,
            TradeSide::No => 1.0 - market.current_price,
        };

        let fair_prob = match side {
            TradeSide::Yes => fair_value.probability,
            TradeSide::No => 1.0 - fair_value.probability,
        };

        let edge = fair_prob - market_prob;

        if edge <= 0.0 {
            return Ok(0.0); // No edge
        }

        // Kelly criterion: f = (bp - q) / b
        // Where:
        // - b = odds received on the bet (payout ratio - 1)
        // - p = probability of winning
        // - q = probability of losing (1 - p)

        let payout_ratio = 1.0 / market_prob; // Implied by market price
        let b = payout_ratio - 1.0;
        let p = fair_prob;
        let q = 1.0 - p;

        let kelly = (b * p - q) / b;
        let kelly_capped = kelly.max(0.0).min(self.config.kelly_cap);

        // Check if in survival mode
        let (min_mispricing, max_size) = if balance < self.config.survival_balance_threshold {
            (
                self.config.survival_min_mispricing,
                self.config.survival_max_position_size,
            )
        } else {
            (edge, self.config.kelly_cap)
        };

        if edge < min_mispricing {
            return Ok(0.0); // Not enough edge for survival mode
        }

        let size = balance * kelly_capped.min(max_size);

        // Factor in fees (estimate 0.5% for Polymarket, variable for Kalshi)
        let fee_adjusted_size = size * 0.995;

        Ok(fee_adjusted_size.max(0.0))
    }

    #[allow(dead_code)]
    pub fn check_drawdown(&self, initial_balance: f64, current_balance: f64) -> Result<bool> {
        let drawdown = (initial_balance - current_balance) / initial_balance;

        if drawdown >= self.config.max_drawdown {
            tracing::warn!(
                "Max drawdown reached: {:.1}% (limit: {:.1}%)",
                drawdown * 100.0,
                self.config.max_drawdown * 100.0
            );
            return Ok(false); // Trading should halt
        }

        Ok(true) // Continue trading
    }

    pub fn check_position_limits(&self, current_positions: usize) -> bool {
        current_positions < self.max_concurrent_positions
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_kelly_sizing() {
        let config = RiskConfig {
            initial_bankroll: 50.0,
            max_drawdown: 0.20,
            kelly_cap: 0.06,
            survival_balance_threshold: 10.0,
            survival_min_mispricing: 0.15,
            survival_max_position_size: 0.02,
        };

        let manager = RiskManager::new(config, 10);

        let market = Market {
            id: "test".to_string(),
            token_id: None,
            platform: crate::market::Platform::Polymarket,
            title: "Test Market".to_string(),
            category: "test".to_string(),
            volume: 50000.0,
            current_price: 0.40,
            liquidity: 10000.0,
            end_date: 0,
            outcomes: vec![],
        };

        let fair_value = FairValueEstimate {
            probability: 0.55,
            confidence: 0.8,
            reasoning: "Test".to_string(),
            data_sources: vec![],
        };

        let size = manager
            .calculate_position_size(100.0, &market, &fair_value)
            .unwrap();

        // Should be positive but capped at 6% of balance
        assert!(size > 0.0);
        assert!(size <= 6.0);
    }
}
