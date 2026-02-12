use anyhow::Result;
use reqwest::Client;
use crate::config::TelegramConfig;
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

pub struct TelegramMonitor {
    config: TelegramConfig,
    client: Client,
    consecutive_failures: AtomicUsize,
    circuit_open: AtomicBool,
}

impl TelegramMonitor {
    pub fn new(config: TelegramConfig) -> Result<Self> {
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(config.request_timeout_seconds))
            .build()?;
        Ok(Self {
            config,
            client,
            consecutive_failures: AtomicUsize::new(0),
            circuit_open: AtomicBool::new(false),
        })
    }

    pub async fn notify(&self, message: &str) -> Result<()> {
        if !self.config.enabled {
            self.write_fallback("telegram_disabled", message)?;
            return Ok(());
        }
        if self.circuit_open.load(Ordering::Relaxed) {
            self.write_fallback("telegram_circuit_open", message)?;
            return Ok(());
        }
        if self.config.bot_token.is_empty() || self.config.chat_id.is_empty() {
            return self.handle_failure(
                "telegram_missing_credentials",
                "missing bot token/chat id",
                message,
            );
        }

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
            .await;

        let response = match response {
            Ok(resp) => resp,
            Err(e) => {
                return self.handle_failure(
                    "telegram_request_error",
                    &format!("{}", e),
                    message,
                );
            }
        };

        if !response.status().is_success() {
            let error = response.text().await?;
            return self.handle_failure(
                "telegram_http_error",
                &error,
                message,
            );
        }

        self.consecutive_failures.store(0, Ordering::Relaxed);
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

    fn handle_failure(&self, reason: &str, detail: &str, message: &str) -> Result<()> {
        let failures = self.consecutive_failures.fetch_add(1, Ordering::Relaxed) + 1;
        let fallback_reason = format!("{} (failure #{})", reason, failures);
        self.write_fallback(&fallback_reason, message)?;
        tracing::warn!("Telegram notify failure: {}: {}", reason, detail);

        if failures >= self.config.max_consecutive_failures {
            self.circuit_open.store(true, Ordering::Relaxed);
            tracing::error!(
                "Telegram circuit opened after {} consecutive failures; using fallback log {}",
                failures,
                self.config.fallback_log_path
            );
        }

        if self.config.strict_errors {
            anyhow::bail!("Telegram notification failed: {}: {}", reason, detail);
        }
        Ok(())
    }

    fn write_fallback(&self, reason: &str, message: &str) -> Result<()> {
        let path = Path::new(&self.config.fallback_log_path);
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?;
        writeln!(
            file,
            "{} | {} | {}",
            chrono::Utc::now().to_rfc3339(),
            reason,
            message.replace('\n', " ")
        )?;
        Ok(())
    }
}
