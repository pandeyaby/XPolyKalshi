# Prediction Market Trading Bot - RAX Agent Skill

**Version:** 1.0  
**Created:** 2026-02-10  
**Author:** RAX (from Groot's blueprint + Grok 4)

## Overview

Autonomous AI trading agent for Polymarket and Kalshi prediction markets. Built in Rust for speed, starts with $50/platform, aims for self-sustainability, auto-shuts down at $0.

## Core Strategy

### Markets
- **Polymarket**: USDC on Polygon (blockchain-based, gasless orders)
- **Kalshi**: Fiat-based, CFTC-regulated, US-only

### Categories
- Weather (NOAA data)
- Sports (ESPN stats/injuries)
- Crypto (Dune on-chain + sentiment)
- Elections (Google News/RSS)
- News events

### Fair Value Engine

Uses Claude API (Sonnet/Opus) with ensemble approach:
- Run 3-5 varied prompts per market
- Average probabilities
- Integrate real-time data from multiple sources
- Check staleness (<30s threshold)

### Position Sizing

**Kelly Criterion:** `f = (bp - q)/b`, capped at 6% bankroll
- Factor in fees (Polymarket ~0.5%, Kalshi variable)
- Simulate slippage (1-5%)
- Diversify across 5-10 positions

### Execution

**Polymarket:**
- EIP-712 gasless orders
- Flashbots for MEV protection
- Gamma/Clob API integration

**Kalshi:**
- Create Order endpoint
- REST + WebSocket APIs
- Conditional orders for multi-leg

### Risk Management

| Control | Threshold | Action |
|---------|-----------|--------|
| Max Drawdown | 20% | Halt trading |
| Liquidity Filter | <$10k volume | Skip market |
| Mispricing | >8% | Flag opportunity |
| Survival Mode | <$10 balance | >15% mispricing, <2% size |
| Shutdown | $0 balance | Liquidate & terminate |

## Edge Cases Covered

### Latency & Front-Running
- Event-driven WebSockets (not 10min polls)
- <7ms latency checks
- Colocate VPS near exchanges (AWS us-east-1)
- Skip if delayed

### Multi-Leg Legging
- Atomic bundles on Polymarket (via builders)
- Conditional orders on Kalshi
- Simulate before execution

### Data Lags
- Premium/low-latency feeds (paid NOAA, Dune Pro)
- Staleness checks (>30s = skip)
- On-chain node validation

### Insider Activity
- Monitor volume spikes (>50% jump)
- Pause trading on detection
- Log anomalies

### Resolution Mismatches
- Cross-check event definitions
- Avoid unaligned arbitrage
- Query oracles pre-trade

### Backtesting Gaps
- Simulate slippage/MEV (random 1-5%)
- 1000+ historical scenarios
- Test all edge cases

### Regulatory & Outages
- Health checks (pause on >5 API errors)
- Auto-withdrawal scripts
- Compliance with ToS/CFTC

### Overfitting
- Ensemble multiple prompts/models
- Calibrate on historical resolutions
- Cross-validate predictions

## Architecture

```
┌─────────────────────────────────────────┐
│  Event Loop (WebSocket + 1-5min poll)  │
└─────────────────────────────────────────┘
               │
               ▼
┌─────────────────────────────────────────┐
│   Market Scanner (500-1000 markets)    │
│   Filter: >$10k volume, target cats    │
└─────────────────────────────────────────┘
               │
               ▼
┌─────────────────────────────────────────┐
│     Fair Value Engine (Claude API)     │
│  - Ensemble 3-5 prompts                │
│  - Integrate NOAA/ESPN/Dune/News       │
│  - Staleness check (<30s)              │
└─────────────────────────────────────────┘
               │
               ▼
┌─────────────────────────────────────────┐
│   Mispricing Detection (>8% diff)      │
│   - Anomaly detection (volume spikes)  │
│   - Resolution alignment check         │
└─────────────────────────────────────────┘
               │
               ▼
┌─────────────────────────────────────────┐
│    Position Sizing (Kelly, 6% cap)     │
│   - Factor fees + simulated slippage   │
│   - Risk checks (drawdown, diversity)  │
└─────────────────────────────────────────┘
               │
               ▼
┌─────────────────────────────────────────┐
│       Execution (Atomic, MEV-safe)      │
│  Polymarket: EIP-712 + Flashbots       │
│  Kalshi: Create Order + conditionals    │
└─────────────────────────────────────────┘
               │
               ▼
┌─────────────────────────────────────────┐
│    Logging & Monitoring (SQLite + TG)   │
│  - Track P&L, costs, trades            │
│  - Dashboard (React/Vite)              │
│  - Alerts for events/anomalies          │
└─────────────────────────────────────────┘
```

## Tech Stack

**Core:**
- Rust (speed + reliability)
- tokio (async runtime)
- reqwest (HTTP)
- serde (serialization)

**Blockchain:**
- web3 (Polygon integration)
- ethers-rs (EIP-712 signing)

**Data:**
- rusqlite (SQLite)
- redis (optional caching)

**APIs:**
- Polymarket: Gamma/Clob API
- Kalshi: REST + WebSocket
- Claude: Anthropic API
- NOAA, ESPN, Dune, Google News

**Deployment:**
- Docker + docker-compose
- VPS: $5/month (DigitalOcean/Linode)
- Cron or systemd for event loop

## Costs & Sustainability

### Fixed Costs
- VPS: $5/month ($0.17/day)
- Claude API: ~$2-5/day (Sonnet, optimized prompts)

**Daily burn: ~$2-7**

### Revenue Target
- Need >10% ROI on $100 bankroll to break even
- Target: $10-20/day profit = sustainable
- Shutdown if unprofitable >7 days

### Quarterly Deduction
- Track profits
- Deduct accumulated costs
- If insufficient, liquidate positions or shut down

## Deployment Steps

### 1. Prerequisites
```bash
# Install Rust
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

# Install Docker
# (platform-specific)
```

### 2. Setup .env
```env
# Polymarket
POLYGON_RPC_URL=https://polygon-rpc.com
POLYMARKET_WALLET_PRIVATE_KEY=0x...
POLYMARKET_API_KEY=...

# Kalshi
KALSHI_EMAIL=...
KALSHI_PASSWORD=...

# Claude
ANTHROPIC_API_KEY=sk-ant-...

# Data Sources
NOAA_API_KEY=...
ESPN_API_KEY=...
DUNE_API_KEY=...

# Monitoring
TELEGRAM_BOT_TOKEN=...
TELEGRAM_CHAT_ID=...

# Config
INITIAL_BANKROLL=50
MAX_DRAWDOWN=0.20
KELLY_CAP=0.06
MIN_MISPRICING=0.08
```

### 3. Build & Test
```bash
git clone <repo>
cd prediction-market-bot

# Build
cargo build --release

# Paper trade (48h simulation)
cargo run --release -- --mode=paper --duration=48h

# Backtest
cargo run --release -- --mode=backtest --scenarios=1000
```

### 4. Deploy to VPS
```bash
# SSH to VPS
ssh user@vps-ip

# Run setup
curl -sSL https://raw.githubusercontent.com/repo/deploy.sh | bash

# Start bot
docker-compose up -d

# Monitor
docker logs -f prediction-bot
```

### 5. Monitoring
- Dashboard: http://vps-ip:3000
- Telegram alerts: trades, anomalies, P&L
- SQLite logs: `/data/trades.db`

## Testing Strategy

### Unit Tests
- Kelly sizing calculations
- Fee/slippage simulations
- Data staleness checks
- Anomaly detection

### Integration Tests
- Polymarket order placement (testnet)
- Kalshi API calls (paper mode)
- Claude fair value ensemble
- Multi-leg atomic execution

### Edge Case Simulations
- Front-running (delayed execution)
- Legging (one side fills, other slips)
- Stale data (>30s lag)
- Volume spikes (insider detection)
- Resolution mismatches

### Backtesting
- 1000+ historical markets
- Realistic fees/slippage
- Calibrate on actual resolutions

## Ethical & Legal

### Compliance
- ✅ Platform ToS (no automation violations)
- ✅ CFTC regulations (Kalshi US-only)
- ✅ No front-running/manipulation
- ✅ Transparent logging

### Restrictions
- US-based operations only for Kalshi
- No insider trading
- No market manipulation
- Respect API rate limits

## Roadmap

### Phase 1: MVP (Current)
- Basic loop, fair value, execution
- Polymarket + Kalshi
- $50 bankroll per platform

### Phase 2: Optimization (If profitable >$500)
- HFT features (sub-second)
- ML model training on historical data
- Multi-platform (PredictIt if legal)

### Phase 3: Scale (If profitable >$5000)
- FPGA acceleration (if VPS allows)
- Sophisticated arbitrage strategies
- Automated capital allocation

### Phase 4: Audit & Trust
- Third-party audits
- Public dashboard
- Open-source components

## Known Limitations

1. **Capital Constraint**: $100 starting bankroll limits opportunities
2. **Latency**: VPS latency vs colocated pros
3. **Data Access**: Free APIs have lags vs premium feeds
4. **Regulatory**: US-only for Kalshi limits markets
5. **Competition**: Market efficiency reduces edge over time

## Support & Debugging

### Common Issues

**Bot won't start:**
- Check .env keys
- Verify API connectivity
- Review logs: `docker logs prediction-bot`

**No trades executing:**
- Check mispricing threshold
- Verify liquidity filters
- Ensure balance > min size

**High API costs:**
- Reduce scan frequency
- Optimize Claude prompts
- Cache fair values (5min TTL)

**Regulatory concerns:**
- US-only for Kalshi
- Check platform ToS updates
- Consult legal if uncertain

### Self-Debug with Claude

If issues persist, query Claude with:
```
Context: Prediction market bot error
Environment: [VPS specs, Rust version]
Error: [full error message + stack trace]
Logs: [relevant log snippets]
```

---

**Status:** Blueprint ready. Implementation in progress.

**Next:** Generate Rust codebase, test locally, deploy to VPS.
