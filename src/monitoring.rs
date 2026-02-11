use anyhow::Result;
use reqwest::Client;
use crate::config::TelegramConfig;

pub struct TelegramMonitor {
    config: TelegramConfig,
    client: Client,
}

impl TelegramMonitor {
    pub fn new(config: TelegramConfig) -> Result<Self> {
        Ok(Self {
            config,
            client: Client::new(),
        })
    }

    pub async fn notify(&self, message: &str) -> Result<()> {
        let url = format!(
            "https://api.telegram.org/bot{}/sendMessage",
            self.config.bot_token
        );

        let body = serde_json::json!({
            "chat_id": self.config.chat_id,
            "text": message,
            "parse_mode": "HTML",
        });

        let response = self.client
            .post(&url)
            .json(&body)
            .send()
            .await?;

        if !response.status().is_success() {
            let error = response.text().await?;
            tracing::warn!("Telegram notification failed: {}", error);
        }

        Ok(())
    }

    pub async fn notify_trade(&self, market_title: &str, side: &str, size: f64, price: f64) -> Result<()> {
        let message = format!(
            "✅ <b>Trade Executed</b>\n\
            Market: {}\n\
            Side: {}\n\
            Size: ${:.2}\n\
            Price: {:.1}%",
            market_title,
            side,
            size,
            price * 100.0
        );

        self.notify(&message).await
    }

    pub async fn notify_pnl(&self, pnl: f64, pnl_pct: f64, balance: f64) -> Result<()> {
        let emoji = if pnl > 0.0 { "📈" } else { "📉" };
        
        let message = format!(
            "{} <b>P&L Update</b>\n\
            P&L: ${:.2} ({:+.1}%)\n\
            Balance: ${:.2}",
            emoji,
            pnl,
            pnl_pct,
            balance
        );

        self.notify(&message).await
    }

    pub async fn notify_shutdown(&self, reason: &str) -> Result<()> {
        let message = format!(
            "⛔ <b>Bot Shutting Down</b>\n\
            Reason: {}",
            reason
        );

        self.notify(&message).await
    }

    pub async fn notify_error(&self, error: &str) -> Result<()> {
        let message = format!(
            "⚠️ <b>Error</b>\n\
            {}",
            error
        );

        self.notify(&message).await
    }
}
