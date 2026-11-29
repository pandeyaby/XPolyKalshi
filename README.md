# XPolyKalshi

[![CI](https://github.com/pandeyaby/XPolyKalshi/actions/workflows/ci.yml/badge.svg)](https://github.com/pandeyaby/XPolyKalshi/actions/workflows/ci.yml)

Rust + Docker trading bot that scans **Polymarket** (Gamma) and optionally **Kalshi**, estimates fair value, and paper-simulates or (only when explicitly armed) places trades.

**Default is paper mode.** No wallet private key, Kalshi trading credentials, or Anthropic key are required for the keyless demo (`FAIR_VALUE_MODE=mock`).

> **Not financial advice.** Prediction-market trading can lose real money. This software is experimental. Use at your own risk. See [Disclaimer](#disclaimer--use-at-your-own-risk).

## Paper demo

Keyless paper run (no trading credentials) scanning live Gamma markets with offline **MOCK** fair value and synthetic `paper-*` fills:

![Paper demo terminal output](docs/paper-demo.png)

Static SVG: [`docs/paper-demo.svg`](docs/paper-demo.svg) · transcript: [`docs/paper-demo.txt`](docs/paper-demo.txt)

## What it does today

| Capability | Status |
|---|---|
| Polymarket Gamma market scan (public HTTP) | Working |
| Null/`uncategorized` Gamma categories | Working |
| Offline mock fair value (`FAIR_VALUE_MODE=mock`) | Working |
| Claude ensemble fair value (`FAIR_VALUE_MODE=claude`) | Working (needs `ANTHROPIC_API_KEY`) |
| Paper fills (`paper-<uuid>`, no order APIs) | Working |
| Kalshi market scan / live orders | Requires Kalshi API key + PEM; **trading default OFF** |
| Live Polymarket order signing (EIP-712) | **Not built** (intentionally blocked) |
| Backtest harness | **Not built** |
| Dashboard UI | **Not built** |

Binary: `bot` (`src/main.rs`). Toolchain: Rust **1.100.0** (`rust-toolchain.toml`).

## Architecture

```mermaid
flowchart TD
  subgraph inputs [Inputs]
    Gamma[Polymarket Gamma HTTP]
    KalshiAPI[Kalshi API optional]
    FV[Fair value: mock or Claude]
  end

  subgraph loop [Main loop]
    Scan[MarketScanner]
    Edge[Mispricing filter]
    Risk[RiskManager Kelly / drawdown]
    Exec[TradeExecutor]
  end

  subgraph sinks [Persistence / alerts]
    DB[(SQLite trades.db)]
    TG[Telegram optional]
  end

  Gamma --> Scan
  KalshiAPI -.-> Scan
  Scan --> Edge
  FV --> Edge
  Edge --> Risk
  Risk --> Exec
  Exec -->|paper-* fills by default| DB
  Exec -.->|only if live triple-gate armed| KalshiAPI
  Exec --> TG
  DB --> TG
```

**Cycle:** scan → liquidity filter → fair value → edge threshold → Kelly size → execute (paper or live) → log.

## Quickstart — keyless paper demo

### Prerequisites

- Rust 1.100.0 (auto via `rust-toolchain.toml` + rustup), **or** Docker
- Network access to `https://gamma-api.polymarket.com` (public; no auth)

### Cargo

```bash
# No .env required for paper + mock
export LIVE_TRADING_ENABLED=false
export FAIR_VALUE_MODE=mock
export POLYMARKET_API_URL=https://gamma-api.polymarket.com
export ENABLE_TELEGRAM_NOTIFICATIONS=false
export DATABASE_PATH=./data/trades.db
export SCAN_INTERVAL_SECONDS=30
export MAX_MARKETS_PER_CYCLE=15
mkdir -p data

cargo run --release --locked
```

You should see `XPolyKalshi starting...`, `PAPER MODE ACTIVE`, `Fair value: MOCK`, scanned markets, and readable `PAPER trade: <title> [polymarket/0x…]` lines. Stop with Ctrl-C.

### Docker

```bash
docker build -t xpolykalshi:local .
docker run --rm \
  -e LIVE_TRADING_ENABLED=false \
  -e FAIR_VALUE_MODE=mock \
  -e POLYMARKET_API_URL=https://gamma-api.polymarket.com \
  -e ENABLE_TELEGRAM_NOTIFICATIONS=false \
  -e DATABASE_PATH=/data/trades.db \
  -e SCAN_INTERVAL_SECONDS=30 \
  -v "$(pwd)/data:/data" \
  xpolykalshi:local
```

`Dockerfile` defaults `LIVE_TRADING_ENABLED=false`. Optional Compose (`docker-compose.yml`) expects a local `.env` — copy from `.env.example` and keep live flags off.

### Claude fair value (optional)

```bash
export FAIR_VALUE_MODE=claude
export ANTHROPIC_API_KEY=...   # never commit this
cargo run --release --locked
```

## Configuration

Synced with [`.env.example`](.env.example). Copy only if you need overrides:

```bash
cp .env.example .env   # then edit; never commit .env
```

There is **no** `MODE=production` / CLI `--mode=paper` flag. Mode is controlled by env vars below.

| Variable | Default | Purpose |
|---|---|---|
| `LIVE_TRADING_ENABLED` | `false` | Master live switch |
| `I_ACCEPT_LIVE_TRADING` | `false` | Explicit live acknowledgement (`true`) |
| `LIVE_TRADING_ACK` | _(unset)_ | Alternate ack: must equal `I_ACCEPT_LIVE_TRADING` |
| `ENABLE_POLYMARKET_TRADING` | `false` | Per-venue opt-in (live Polymarket still blocked in code) |
| `ENABLE_KALSHI_TRADING` | `false` | Per-venue opt-in (**default OFF**) |
| `FAIR_VALUE_MODE` | `mock` if no Anthropic key, else `claude` | `mock` \| `claude` |
| `ANTHROPIC_API_KEY` | _(empty)_ | Required only for `claude` mode |
| `POLYMARKET_API_URL` | `https://gamma-api.polymarket.com` | Gamma base URL |
| `KALSHI_API_BASE_URL` | `https://api.kalshi.com` | Kalshi base URL |
| `KALSHI_API_KEY_ID` / `KALSHI_PRIVATE_KEY_PATH` | _(empty)_ | Kalshi auth (live / authenticated scan) |
| `POLYGON_RPC_URL` / `POLYMARKET_WALLET_PRIVATE_KEY` | _(empty)_ | Required only for live Polymarket validation |
| `POLYMARKET_USER_API_*` / `POLYMARKET_FUNDER_ADDRESS` | _(empty)_ | CLOB user creds for live Polymarket |
| `MIN_MARKET_VOLUME` | `10000` | Liquidity filter (USD) |
| `MIN_MISPRICING_THRESHOLD` | `0.08` | Min \|fair − mid\| |
| `MAX_MARKETS_PER_CYCLE` | `25` | Cap markets evaluated per cycle |
| `INCLUDE_UNCATEGORIZED_MARKETS` | `true` | Keep Gamma `category: null` markets |
| `SCAN_INTERVAL_SECONDS` | `300` | Loop interval |
| `INITIAL_BANKROLL` | `50` | Paper / risk baseline (USD) |
| `MAX_DRAWDOWN` | `0.20` | Shutdown threshold |
| `KELLY_CAP` | `0.06` | Max fraction of bankroll |
| `MAX_CONCURRENT_POSITIONS` | `10` | Position count cap |
| `DATABASE_PATH` | `./data/trades.db` | SQLite path |
| `ENABLE_TELEGRAM_NOTIFICATIONS` | `false` | Telegram alerts |
| `TELEGRAM_BOT_TOKEN` / `TELEGRAM_CHAT_ID` | _(empty)_ | Telegram creds |

## Live mode gating (and risks)

Real orders are allowed for a venue only when **all three** are true:

1. `LIVE_TRADING_ENABLED=true`
2. Acknowledgement: `I_ACCEPT_LIVE_TRADING=true` **or** `LIVE_TRADING_ACK=I_ACCEPT_LIVE_TRADING`
3. Per-venue opt-in: `ENABLE_KALSHI_TRADING=true` and/or `ENABLE_POLYMARKET_TRADING=true`

`ENABLE_KALSHI_TRADING` defaults to **`false`**. Missing ack fails config validation when live is on. Execution also re-checks the triple gate before any non-paper path and does not load Kalshi PEM keys unless Kalshi live is fully armed.

**Startup logs (loud):**

- Paper: `PAPER MODE ACTIVE — no live orders will be placed` plus `mode=PAPER fair_value=... LIVE_TRADING_ENABLED=... I_ACCEPT_LIVE_TRADING=... ENABLE_*=...`
- Live armed: banner `LIVE TRADING ARMED` / `Real money orders possible`
- Live without ack: warning that orders stay paper (`BLOCKED_LIVE_NO_ACK`)

**Risks:** live Kalshi can place real orders; live Polymarket signing is not implemented and will error if armed; secrets in env can be leaked via process dumps or misconfigured logs — never commit keys; mock fair value is **not** a trading signal.

## Disclaimer / use at your own risk

This project is **not financial advice**. It does not guarantee profits. Markets can gap, APIs can fail, and models (including Claude) can be wrong. You are solely responsible for compliance with exchange terms, local law (including Kalshi US eligibility), tax reporting, and any capital you choose to risk. The authors and contributors accept **no liability** for losses or damages arising from use of this software. Prefer paper / mock mode unless you fully understand the live path.

## Roadmap

| Item | Status |
|---|---|
| Keyless paper demo + mock FV | Done |
| Build / Docker / CI | Done |
| Stricter live triple-gate | Done |
| Backtest / scenario harness | **Not yet built** |
| Web dashboard | **Not yet built** |
| Live Polymarket EIP-712 execution | **Not yet built** |
| License choice | **TBD (owner deciding)** — see below |

## License

**License TBD** — the repository owner is choosing a license. No `LICENSE` file is included yet. Do not assume open-source rights beyond GitHub’s default terms for viewing this repo until a license is added.

## Development

```bash
cargo fmt --all -- --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
docker build -t xpolykalshi:local .
```

CI (GitHub Actions): `fmt` → `clippy -D warnings` → `test` on every push/PR. No secrets; the bot is never run live in CI.
