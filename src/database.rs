use crate::execution::{Trade, TradeStatus};
use anyhow::Result;
use rusqlite::{params, Connection};
use std::path::Path;

pub struct Database {
    conn: Connection,
}

impl Database {
    pub async fn new(path: &str) -> Result<Self> {
        if let Some(parent) = Path::new(path).parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let conn = Connection::open(path)?;

        // Create tables
        conn.execute(
            "CREATE TABLE IF NOT EXISTS trades (
                id TEXT PRIMARY KEY,
                market_id TEXT NOT NULL,
                platform TEXT NOT NULL,
                side TEXT NOT NULL,
                size_usd REAL NOT NULL,
                price REAL NOT NULL,
                timestamp INTEGER NOT NULL,
                status TEXT NOT NULL
            )",
            [],
        )?;

        conn.execute(
            "CREATE TABLE IF NOT EXISTS balance_history (
                timestamp INTEGER PRIMARY KEY,
                polymarket_balance REAL NOT NULL,
                kalshi_balance REAL NOT NULL,
                total_balance REAL NOT NULL
            )",
            [],
        )?;

        conn.execute(
            "CREATE TABLE IF NOT EXISTS scans (
                timestamp INTEGER PRIMARY KEY,
                markets_scanned INTEGER NOT NULL,
                opportunities_found INTEGER NOT NULL,
                trades_executed INTEGER NOT NULL
            )",
            [],
        )?;

        Ok(Self { conn })
    }

    pub async fn log_trade(&self, trade: &Trade) -> Result<()> {
        self.conn.execute(
            "INSERT INTO trades (id, market_id, platform, side, size_usd, price, timestamp, status)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                trade.id,
                trade.market_id,
                format!("{:?}", trade.platform),
                format!("{:?}", trade.side),
                trade.size_usd,
                trade.price,
                trade.timestamp,
                format!("{:?}", trade.status),
            ],
        )?;

        Ok(())
    }

    #[allow(dead_code)]
    pub async fn update_trade_status(&self, trade_id: &str, status: TradeStatus) -> Result<()> {
        self.conn.execute(
            "UPDATE trades SET status = ?1 WHERE id = ?2",
            params![format!("{:?}", status), trade_id],
        )?;

        Ok(())
    }

    pub async fn log_balance(&self, poly_balance: f64, kalshi_balance: f64) -> Result<()> {
        let timestamp = chrono::Utc::now().timestamp_millis();
        let total = poly_balance + kalshi_balance;

        self.conn.execute(
            "INSERT OR REPLACE INTO balance_history (timestamp, polymarket_balance, kalshi_balance, total_balance)
             VALUES (?1, ?2, ?3, ?4)",
            params![timestamp, poly_balance, kalshi_balance, total],
        )?;

        Ok(())
    }

    pub async fn get_total_balance(&self) -> Result<f64> {
        let mut stmt = self
            .conn
            .prepare("SELECT total_balance FROM balance_history ORDER BY timestamp DESC LIMIT 1")?;

        match stmt.query_row([], |row| row.get(0)) {
            Ok(balance) => Ok(balance),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(0.0),
            Err(e) => Err(e.into()),
        }
    }

    pub async fn get_initial_balance(&self) -> Result<f64> {
        let mut stmt = self
            .conn
            .prepare("SELECT total_balance FROM balance_history ORDER BY timestamp ASC LIMIT 1")?;

        match stmt.query_row([], |row| row.get(0)) {
            Ok(balance) => Ok(balance),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(100.0), // Default: $50 per platform
            Err(e) => Err(e.into()),
        }
    }

    pub async fn log_scan(
        &self,
        markets: usize,
        opportunities: usize,
        trades: usize,
    ) -> Result<()> {
        let timestamp = chrono::Utc::now().timestamp_millis();

        self.conn.execute(
            "INSERT OR REPLACE INTO scans (timestamp, markets_scanned, opportunities_found, trades_executed)
             VALUES (?1, ?2, ?3, ?4)",
            params![timestamp, markets, opportunities, trades],
        )?;

        Ok(())
    }

    #[allow(dead_code)]
    pub async fn get_pnl_summary(&self) -> Result<String> {
        let initial = self.get_initial_balance().await?;
        let current = self.get_total_balance().await?;
        let pnl = current - initial;
        let pnl_pct = (pnl / initial) * 100.0;

        let mut stmt = self.conn.prepare("SELECT COUNT(*) FROM trades")?;
        let trade_count: i64 = stmt.query_row([], |row| row.get(0))?;

        Ok(format!(
            "P&L: ${:.2} ({:+.1}%) | Trades: {} | Balance: ${:.2}",
            pnl, pnl_pct, trade_count, current
        ))
    }

    pub async fn ensure_initial_balance(&self, total_balance: f64) -> Result<()> {
        let current = self.get_total_balance().await?;
        if current <= 0.0 {
            let half = total_balance / 2.0;
            self.log_balance(half, half).await?;
        }
        Ok(())
    }
}
