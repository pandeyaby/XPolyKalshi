use anyhow::Result;
use tracing::{error, info};

mod config;
mod database;
mod execution;
mod kalshi;
mod market;
mod monitoring;
mod risk;
mod strategy;

use config::BotConfig;
use database::Database;
use execution::TradeExecutor;
use market::MarketScanner;
use monitoring::TelegramMonitor;
use risk::RiskManager;
use strategy::FairValueEngine;

#[tokio::main]
async fn main() -> Result<()> {
    // Initialize logging
    tracing_subscriber::fmt()
        .with_target(false)
        .with_thread_ids(true)
        .init();

    info!("🤖 RAX Prediction Market Bot starting...");

    // Load configuration
    let config = BotConfig::from_env()?;
    config.validate()?;
    info!("✅ Configuration loaded");

    // Initialize components
    let db = Database::new(&config.database_path).await?;
    db.ensure_initial_balance(expected_initial_total(&config))
        .await?;
    let monitor = TelegramMonitor::new(config.telegram.clone())?;
    let scanner = MarketScanner::new(config.markets.clone())?;
    let fair_value = FairValueEngine::new(config.claude.clone())?;
    let executor = TradeExecutor::new(
        config.execution.clone(),
        config.markets.kalshi_api_key_id.clone(),
        &config.markets.kalshi_private_key_path,
        config.live_trading_enabled,
    )?;
    let risk_manager = RiskManager::new(
        config.risk.clone(),
        config.execution.max_concurrent_positions,
    );

    info!("✅ All components initialized");

    // Fail fast before the loop if live credentials/auth are broken.
    run_startup_preflight(&executor, &db, &monitor, &config).await?;

    // Send startup notification
    monitor.notify("🚀 Bot started successfully").await?;

    // Main event loop
    let mut interval =
        tokio::time::interval(std::time::Duration::from_secs(config.scan_interval_seconds));

    loop {
        interval.tick().await;

        match run_cycle(
            &scanner,
            &fair_value,
            &executor,
            &risk_manager,
            &db,
            &monitor,
            &config,
        )
        .await
        {
            Ok(summary) => {
                info!("✅ Cycle complete: {}", summary);
            }
            Err(e) => {
                error!("❌ Cycle error: {}", e);
                monitor.notify(&format!("⚠️ Error: {}", e)).await?;
            }
        }

        // Check shutdown conditions
        if should_shutdown(&db, &config).await? {
            info!("🛑 Shutdown condition met");
            monitor
                .notify("⛔ Bot shutting down (balance exhausted)")
                .await?;
            break;
        }
    }

    Ok(())
}

async fn run_cycle(
    scanner: &MarketScanner,
    fair_value: &FairValueEngine,
    executor: &TradeExecutor,
    risk_manager: &RiskManager,
    db: &Database,
    monitor: &TelegramMonitor,
    config: &BotConfig,
) -> Result<String> {
    // Keep balance history fresh to drive drawdown/shutdown checks.
    update_balances(executor, db, config).await?;

    // 1. Scan markets
    let markets = scanner.scan().await?;
    info!("📊 Scanned {} markets", markets.len());

    // 2. Filter by liquidity
    let liquid_markets: Vec<_> = markets
        .into_iter()
        .filter(|m| m.volume > config.min_market_volume)
        .collect();

    info!(
        "💧 {} liquid markets (>${})",
        liquid_markets.len(),
        config.min_market_volume
    );
    let liquid_market_count = liquid_markets.len();

    let mut opportunities = 0;
    let mut trades_executed = 0;

    let mut open_positions = 0usize;
    for market in liquid_markets {
        // 3. Get fair value estimate
        let fair_value_result = fair_value.estimate(&market).await?;

        // 4. Detect mispricing
        let mispricing = (fair_value_result.probability - market.current_price).abs();

        if mispricing < config.min_mispricing_threshold {
            continue; // Not enough edge
        }

        opportunities += 1;
        info!(
            "🎯 Opportunity: {} | Fair: {:.2}% | Price: {:.2}% | Edge: {:.2}%",
            market.id,
            fair_value_result.probability * 100.0,
            market.current_price * 100.0,
            mispricing * 100.0
        );

        // 5. Risk checks
        let balance = db.get_total_balance().await?;
        let position_size =
            risk_manager.calculate_position_size(balance, &market, &fair_value_result)?;

        if position_size == 0.0 || !risk_manager.check_position_limits(open_positions) {
            info!("⏭️  Skipped (risk checks failed)");
            continue;
        }

        // 6. Execute trade
        match executor
            .execute_trade(&market, &fair_value_result, position_size)
            .await
        {
            Ok(trade) => {
                trades_executed += 1;
                open_positions += 1;
                db.log_trade(&trade).await?;

                let msg = format!(
                    "✅ Trade: {} | Size: ${:.2} | Side: {}",
                    market.id,
                    position_size,
                    if fair_value_result.probability > market.current_price {
                        "YES"
                    } else {
                        "NO"
                    }
                );
                monitor.notify(&msg).await?;
            }
            Err(e) => {
                error!("❌ Trade execution failed: {}", e);
            }
        }
    }

    db.log_scan(liquid_market_count, opportunities, trades_executed)
        .await?;

    Ok(format!(
        "{} opportunities, {} trades executed",
        opportunities, trades_executed
    ))
}

async fn update_balances(
    executor: &TradeExecutor,
    db: &Database,
    config: &BotConfig,
) -> Result<()> {
    if config.live_trading_enabled {
        let (poly, kalshi) = executor.fetch_live_balances().await?;
        db.log_balance(poly, kalshi).await?;
    } else {
        let total = db.get_total_balance().await?;
        // Keep paper mode balance stable unless an external simulator updates it.
        let poly_enabled: f64 = if config.execution.enable_polymarket_trading {
            1.0
        } else {
            0.0
        };
        let kalshi_enabled: f64 = if config.execution.enable_kalshi_trading {
            1.0
        } else {
            0.0
        };
        let denom = (poly_enabled + kalshi_enabled).max(1.0);
        db.log_balance(
            if poly_enabled > 0.0 {
                total / denom
            } else {
                0.0
            },
            if kalshi_enabled > 0.0 {
                total / denom
            } else {
                0.0
            },
        )
        .await?;
    }
    Ok(())
}

async fn should_shutdown(db: &Database, config: &BotConfig) -> Result<bool> {
    let balance = db.get_total_balance().await?;

    if balance <= 0.0 {
        return Ok(true);
    }

    // Check max drawdown using persisted initial balance baseline.
    let initial_balance = db
        .get_initial_balance()
        .await?
        .max(expected_initial_total(config));
    let drawdown = (initial_balance - balance) / initial_balance;

    Ok(drawdown >= config.risk.max_drawdown)
}

fn expected_initial_total(config: &BotConfig) -> f64 {
    let mut total = 0.0;
    if config.execution.enable_kalshi_trading {
        total += config.risk.initial_bankroll;
    }
    if config.execution.enable_polymarket_trading {
        total += config.risk.initial_bankroll;
    }
    if total <= 0.0 {
        config.risk.initial_bankroll
    } else {
        total
    }
}

async fn run_startup_preflight(
    executor: &TradeExecutor,
    db: &Database,
    monitor: &TelegramMonitor,
    config: &BotConfig,
) -> Result<()> {
    if !config.live_trading_enabled {
        info!("🧪 Preflight: paper mode (LIVE_TRADING_ENABLED=false)");
        return Ok(());
    }

    info!("🔐 Preflight: validating live exchange connectivity");
    let (poly_balance, kalshi_balance) = executor.fetch_live_balances().await?;
    db.log_balance(poly_balance, kalshi_balance).await?;

    let total = poly_balance + kalshi_balance;
    let msg = format!(
        "✅ Live preflight passed | Polymarket: ${:.2} | Kalshi: ${:.2} | Total: ${:.2}",
        poly_balance, kalshi_balance, total
    );
    monitor.notify(&msg).await?;
    info!("{}", msg);
    Ok(())
}
