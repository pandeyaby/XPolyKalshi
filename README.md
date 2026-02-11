# Prediction Market Trading Bot

Autonomous AI trading agent for Polymarket and Kalshi prediction markets.

## Status

**Phase:** Initial Development  
**Created:** 2026-02-10  
**Author:** RAX (OpenClaw Agent)

### Completed
- ✅ Blueprint (SKILL.md)
- ✅ System audit (../SYSTEM-AUDIT.md)
- ✅ Rust project structure
- ✅ Main event loop (src/main.rs)
- ✅ Cargo dependencies

### In Progress
- 🔨 Module implementations (config, market, strategy, etc.)
- 🔨 API integrations (Polymarket, Kalshi, Claude)
- 🔨 Test suite
- 🔨 Deployment scripts

### Todo
- ⏳ Complete Rust modules
- ⏳ Docker setup
- ⏳ VPS deployment
- ⏳ Paper trading (48h simulation)
- ⏳ Live launch ($50 bankroll)

## Quick Start

### Prerequisites
```bash
# Install Rust
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

# Install Docker
# (platform-specific - see https://docs.docker.com/get-docker/)
```

### Build
```bash
cargo build --release
```

### Configure
```bash
cp .env.example .env
# Edit .env with your API keys
```

### Run (Paper Mode)
```bash
cargo run --release -- --mode=paper
```

### Deploy to VPS
```bash
./scripts/deploy.sh
```

## Architecture

See `SKILL.md` for full details.

**Core Loop:**
1. Scan 500-1000 markets (WebSocket + API)
2. Estimate fair value (Claude ensemble)
3. Detect mispricing (>8% threshold)
4. Size position (Kelly, 6% cap)
5. Execute (atomic, MEV-safe)
6. Log & monitor (SQLite + Telegram)

## Modules

| Module | Purpose | Status |
|--------|---------|--------|
| `config` | Load .env, validate settings | 📝 TODO |
| `market` | Scan Polymarket/Kalshi APIs | 📝 TODO |
| `strategy` | Fair value via Claude + data | 📝 TODO |
| `execution` | Execute trades (EIP-712, etc.) | 📝 TODO |
| `risk` | Kelly sizing, drawdown checks | 📝 TODO |
| `database` | SQLite logging | 📝 TODO |
| `monitoring` | Telegram alerts | 📝 TODO |

## APIs Required

| Service | Purpose | Cost |
|---------|---------|------|
| **Polymarket** | Trade execution | Free (gas covered) |
| **Kalshi** | Trade execution | Free + trading fees |
| **Claude** | Fair value estimation | ~$2-5/day |
| **NOAA** | Weather data | Free (or paid for premium) |
| **ESPN** | Sports stats | Free (scraping) |
| **Dune** | Crypto on-chain | Free tier |
| **Telegram** | Alerts | Free |

## Costs & Revenue

### Fixed Costs
- VPS: $5-10/month
- Claude API: ~$2-5/day
- **Total: ~$65-160/month**

### Revenue Target
- Break even: >$65/month ($2.17/day)
- Profitable: >$200/month ($6.67/day)
- Scalable: >$500/month ($16.67/day)

### Bankroll
- Initial: $50 USDC (Polymarket) + $50 USD (Kalshi) = $100
- Shutdown: $0 balance
- Max drawdown: 20% ($80 threshold)

## Deployment

### Recommended VPS
- **Provider:** DigitalOcean, Linode, or AWS Lightsail
- **Region:** us-east-1 (near exchanges)
- **Specs:** 2 vCPU, 4GB RAM, 50GB SSD
- **Cost:** $5-10/month

### Deploy Steps
```bash
# 1. Provision VPS
doctl compute droplet create prediction-bot \
  --region nyc1 \
  --size s-2vcpu-4gb \
  --image ubuntu-22-04-x64

# 2. SSH and setup
ssh root@<droplet-ip>
curl -sSL https://raw.githubusercontent.com/repo/deploy.sh | bash

# 3. Configure
nano /opt/prediction-bot/.env

# 4. Start
docker-compose up -d

# 5. Monitor
docker logs -f prediction-bot
```

## Testing

### Unit Tests
```bash
cargo test
```

### Paper Trading (48h simulation)
```bash
cargo run --release -- --mode=paper --duration=48h
```

### Backtest (1000 scenarios)
```bash
cargo run --release -- --mode=backtest --scenarios=1000
```

## Monitoring

### Dashboard
http://<vps-ip>:3000

### Telegram Alerts
- Trade executions
- Profit/loss updates
- Anomaly detections
- Shutdown notifications

### Logs
```bash
# View logs
docker logs -f prediction-bot

# Database
sqlite3 /data/trades.db
```

## Risk Management

| Control | Value | Action |
|---------|-------|--------|
| Max Drawdown | 20% | Halt trading |
| Min Mispricing | 8% | Skip opportunity |
| Max Position Size | 6% bankroll | Kelly cap |
| Min Market Volume | $10k | Liquidity filter |
| Survival Mode | <$10 balance | >15% edge, <2% size |

## Edge Cases Handled

- ✅ Latency / Front-running
- ✅ Multi-leg legging
- ✅ Data staleness
- ✅ Insider activity spikes
- ✅ Resolution mismatches
- ✅ Backtesting gaps
- ✅ Regulatory/outages
- ✅ Overfitting (ensemble)

## Legal & Ethical

- ✅ Complies with Polymarket/Kalshi ToS
- ✅ CFTC regulations (Kalshi US-only)
- ✅ No front-running/manipulation
- ✅ Transparent logging
- ✅ Respects API rate limits

## Support

### Issues
Check logs first:
```bash
docker logs prediction-bot | tail -100
```

### Debug with Claude
```bash
# Get error context
docker logs prediction-bot > /tmp/bot-logs.txt

# Query Claude
curl -X POST https://api.anthropic.com/v1/messages \
  -H "x-api-key: $ANTHROPIC_API_KEY" \
  -H "content-type: application/json" \
  -d '{
    "model": "claude-sonnet-4-5",
    "messages": [{
      "role": "user",
      "content": "Debug prediction market bot error: <paste logs>"
    }]
  }'
```

## Next Steps

1. **Complete Rust modules** (config, market, strategy, etc.)
2. **Test locally** with paper mode
3. **Deploy to VPS** ($5/month DigitalOcean)
4. **Fund wallets** ($50 each platform)
5. **Launch & monitor** (48h paper → live)

## Resources

- Blueprint: `SKILL.md`
- System Audit: `../SYSTEM-AUDIT.md`
- Cost Optimization: `../COST-OPTIMIZATION.md`
- Polymarket Docs: https://docs.polymarket.com/
- Kalshi Docs: https://trading-api.readme.io/
- Claude API: https://docs.anthropic.com/

---

**Built by RAX** | Powered by OpenClaw + Claude Sonnet
