# XPolyKalshi Launch Readiness Assessment

**Date:** 2026-11-29  
**Assessor:** Cursor Cloud Agent  
**Repo:** [pandeyaby/XPolyKalshi](https://github.com/pandeyaby/XPolyKalshi)  
**Commit assessed:** `143b9cd` (`Hardened live launch flow for Kalshi and added startup preflight`)  
**Verdict:** **Not launch-ready.** Core loop compiles and can start in paper mode, but docs/CI/Docker/license/demo path and market scanning are incomplete; live Kalshi execution exists and must stay explicitly gated.

**Safety note for this assessment:** No live/authenticated trading endpoints were used. Paper mode was exercised with `LIVE_TRADING_ENABLED=false`, no Kalshi credentials, Telegram disabled, and throwaway placeholder env values only. No secrets are printed in this report.

---

## 1. What it is today

Single Rust package (`prediction-market-bot` v1.0.0, edition 2021) with one binary (`bot` → `src/main.rs`). Not a multi-crate workspace.

| Area | Reality |
|------|---------|
| Platforms | **Polymarket** (Gamma HTTP market scan) + **Kalshi** (authenticated market scan + live order path) |
| Strategy | Claude ensemble fair-value prompts → mispricing threshold → Kelly sizing |
| Persistence | SQLite (`trades`, `balance_history`, `scans`) |
| Alerts | Telegram (optional; falls back to a local log file) |
| Modes | Env flag `LIVE_TRADING_ENABLED` (default **false**). When false, `TradeExecutor` returns simulated `paper-*` fills and does not POST orders. When true, Kalshi can POST `/trade-api/v2/portfolio/orders`; Polymarket live execution is hard-bailed until EIP-712 signing exists. |
| CLI modes | **Not implemented.** README `--mode=paper` / `--mode=backtest` flags do not exist in code. |
| Backtest | Documented only; no implementation |
| Dashboard | Mentioned in README; commented out in `docker-compose.yml`; no dashboard code in repo |

**Architecture (as coded):** interval loop → scan markets → filter by volume → Claude fair value → edge check → risk size → execute (paper or live) → SQLite + Telegram.

**Module status vs README:** README still marks modules as TODO; code exists for `config`, `market`, `strategy`, `execution`, `risk`, `database`, `monitoring`, `kalshi`. `STATUS.md` claims “READY FOR TESTING” while also listing missing tests/backtest/paper verification—treat STATUS as aspirational.

---

## 2. README quality

| Criterion | Finding |
|-----------|---------|
| What it is | Yes (high-level trading bot pitch) |
| Install/run | Partial: Rust/Docker prerequisites; `cargo build --release`; copy `.env.example` |
| Config | Partial: points at `.env.example`, but example is **out of sync** with code (uses `MODE=production`, `KALSHI_EMAIL`/`PASSWORD`, missing `LIVE_TRADING_ENABLED`, `KALSHI_API_KEY_ID`, `KALSHI_PRIVATE_KEY_PATH`, platform enable flags) |
| Safety | Weak: does not clearly document that live trading is gated by `LIVE_TRADING_ENABLED=false` by default, or that Kalshi live orders are real money |
| Screenshots / demo | **None** |
| Accuracy | **Poor:** claims CLI paper/backtest flags, module TODOs contradict code, deploy curl URL is a placeholder (`yourusername/prediction-market-bot`), dashboard on `:3000` does not exist |
| Internal docs | `SKILL.md` (blueprint) and `STATUS.md` (build status) exist; no LICENSE |

---

## 3. Git state

| Item | Evidence |
|------|----------|
| Commits | `2ac6b5c` 2026-02-10 *Initial commit…*; `143b9cd` 2026-02-11 *Hardened live launch flow for Kalshi…* |
| Branches | Only `main` on remote (this assessment branch is local/PR) |
| Open issues | **0** |
| Open/closed PRs | **0** |
| Visibility | **Public** (`private: false`) |
| License field | `null` on GitHub |
| Last push | 2026-02-12 (repo metadata); last commit date 2026-02-11 |

---

## 4. CI

- No `.github/` workflows.
- `list_workflows` → `total_count: 0`.
- **No CI status** to report.

---

## 5. Build results

### Host `cargo build` / `cargo build --release`

**Succeeded** after environment fixes on the assessment machine:

1. Default toolchain was Rust **1.83** → dependency manifests requiring `edition2024` failed until upgraded to **stable 1.100.1**.
2. Missing `pkg-config` / `libssl-dev` → `openssl-sys` build failure (pulled in via unused `ethers` / native-tls stack).

With Rust 1.100.1 + OpenSSL headers:

- `cargo build`: **OK**
- `cargo build --release`: **OK**
- Warnings: **5** dead-code warnings on the binary + **2** unused-dependency warnings (`ethers`, `tokio-tungstenite`) ≈ **7** distinct warning groups (clippy advisory run showed ~10 clippy + rustc warnings on the bin).

There is **no `rust-toolchain.toml`**, and **`Cargo.lock` is gitignored**, so builds are not reproducible and Docker/CI will resolve newer deps unpredictably.

### Docker

- `Dockerfile` pins `rust:1.83-slim`.
- `docker build` **failed** with:

```text
error: failed to parse manifest ... feature `edition2024` is required
... Cargo (1.83.0 ...)
```

- No `.dockerignore` → build context included local `target/` (**~3.7GB** sent to daemon).
- `docker compose config` fails without a local `.env` (`env_file: .env` required).
- Compose `version: '3.8'` is obsolete (warning only).

---

## 6. Tests / clippy / fmt

| Check | Result |
|-------|--------|
| `cargo test` | **Pass** — **1** test (`risk::tests::test_kelly_sizing`) |
| `cargo clippy --all-targets` | Completes with warnings (~10 on bin + unused deps) |
| `cargo clippy --all-targets -- -D warnings` | **Fail** (10 errors: dead code, `get_first`, `manual_clamp`, `needless_bool`, redundant import, etc.) |
| `cargo fmt --check` | **Fail** — 8 files would be reformatted (`config`, `database`, `execution`, `main`, `market`, `monitoring`, `risk`, `strategy`) |

`mockito` is a declared dev-dependency but unused.

---

## 7. Safe no-money mode trial

**Paper mode works at process level** when `LIVE_TRADING_ENABLED=false`:

- Startup log: `Preflight: paper mode (LIVE_TRADING_ENABLED=false)`
- Loop ran multiple cycles with **0 trades executed**
- Kalshi scan skipped without credentials (expected)
- Polymarket Gamma is reachable (HTTP 200), but **0 markets** entered the loop because parsers require `category` ∈ `{weather,sports,crypto,elections,news}` while sampled Gamma markets often have `category: null`
- No Kalshi order path logs (`Executing Kalshi` / `portfolio/orders`) observed

**Caveats for a “demo”:**

- Paper mode still **requires** `ANTHROPIC_API_KEY`, `POLYMARKET_WALLET_PRIVATE_KEY`, and `POLYGON_RPC_URL` at config load even though wallet key / RPC are unused when not live.
- README CLI `--mode=paper` does not work; use env `LIVE_TRADING_ENABLED=false`.
- Without Claude and without markets passing the category filter, the bot idles with empty scans—not a compelling demo.
- Documented backtest mode does not exist.

---

## 8. License

- **No `LICENSE` / `COPYING` file** in the tree.
- GitHub `license: null`.
- Owner decision required before treating the project as redistributable / open-source launchable.

---

## 9. Secrets / credential hygiene

| Finding | Path / location | Type (value not shown) |
|---------|-----------------|------------------------|
| No committed `.env` / `.pem` / `.key` / `auth.json` in tracked files or git history | — | Clean for committed secrets |
| `.env` / `*.pem` / `*.key` gitignored | `.gitignore` | Good |
| `.env.example` contains placeholders only | `.env.example` | Placeholder credential fields (wallet key, API keys, passwords, Telegram token) |
| Runtime `origin` remote URL embeds a GitHub access token | git remote `origin` (agent/runtime config, **not** a committed file) | GitHub token in remote URL |
| GitHub secret scanning / push protection | repo settings | **Disabled** on a **public** repo |
| Paper/live config still demands a wallet private key env var even when live trading is off | `src/config.rs` | Forces users to place a private-key-shaped secret in env for paper runs |

Do not commit real keys. Prefer rotating any token that ever appeared in a remote URL or shell history.

---

## 10. Live-trading path risks

| Risk | Evidence | Severity |
|------|----------|----------|
| Kalshi live market orders implemented | `src/execution.rs` `execute_kalshi_trade` POSTs to `/trade-api/v2/portfolio/orders` with `type: "market"` | **High** if live enabled |
| Master gate defaults off | `LIVE_TRADING_ENABLED` defaults to `false` / parse failure → false | Mitigating |
| Kalshi platform default **on** | `ENABLE_KALSHI_TRADING` defaults to `true` | Medium — one flag flip enables real Kalshi money path |
| Polymarket trading default off; live Poly blocked | `ENABLE_POLYMARKET_TRADING` default false; live Poly bails intentionally | Lower for Poly today |
| `.env.example` `MODE=production` | Unused by code; misleading toward “prod” | Medium (human error) |
| `scripts/local-test.sh` runs `cargo run --release` with **no** explicit `LIVE_TRADING_ENABLED=false` | Relies on default / user `.env` | Medium |
| `scripts/deploy.sh` + compose start the same binary with user `.env` | Easy to ship live if `.env` sets live true | High operationally |
| Preflight on live fetches Kalshi balance via authenticated API | `fetch_live_balances` / `run_startup_preflight` | Expected for live; must never be used in assessment/demo without intent |
| No dual confirmation / dry-run CLI | Live is a single boolean | Medium |
| Market scanners require Kalshi auth even to list markets | Public browse UX blocked without keys | Product gap |

**Bottom line:** Defaults are relatively safe (`LIVE_TRADING_ENABLED=false`), but the Kalshi live path is real and only one env flip away. Docs/scripts do not make that obvious enough for a public launch.

---

## Prioritized plan to become launch-worthy

1. **Pin the toolchain and lockfile** — add `rust-toolchain.toml` (modern stable), stop gitignoring `Cargo.lock`, bump Dockerfile base image past 1.83, add `.dockerignore` (`/target`, `.git`, `.env`). *Owner: engineering.*
2. **Add minimal CI** — `fmt --check`, `clippy -D warnings` (after cleanup), `cargo test`, optional `cargo build --release` on PR. *Owner: engineering.*
3. **Make paper demo actually demo** — env-driven paper mode that does not require a wallet private key; mock or offline fair-value path so Claude is optional; fix Polymarket category/volume parsing so public Gamma markets appear; document exact safe commands. *Owner: engineering.*
4. **Rewrite README for accuracy** — remove fake CLI flags / dashboard claims; document `LIVE_TRADING_ENABLED`, platform toggles, required vs optional env vars; sync `.env.example`; add a short screen recording or terminal demo of paper mode. *Owner: engineering + owner review.*
5. **Harden live trading UX** — require explicit multi-flag confirmation (e.g. live + platform + typed “I_ACCEPT_LIVE_TRADING”); default all platforms off; refuse start if live + missing kill-switch; never default `MODE=production` in examples. *Owner: engineering; **owner decision** on product risk appetite.*
6. **Grow tests beyond one Kelly unit test** — config validation, paper simulate_trade, category parsing, risk survival mode, execution live-gate unit tests (no network). *Owner: engineering.*
7. **Add a LICENSE** — choose SPDX license and add `LICENSE` file; set GitHub license metadata. ***Owner decision required** (license choice).*
8. **Enable GitHub secret scanning + push protection** on this public repo; scrub any tokenized remotes; document secret handling. ***Owner decision** (security settings).*
9. **Decide public launch posture** — repo is already public with real-money Kalshi code paths and no license; confirm whether public is intentional before marketing/launch. ***Owner decision** (visibility / go-public).*
10. **Defer or clearly label incomplete features** — backtest, dashboard, MEV/Flashbots, Polymarket EIP-712 live trading, VPS one-liner deploy. Ship a honest “paper-only MVP” before any live bankroll narrative. *Owner: engineering + owner.*

---

## Summary scorecard

| Area | Status |
|------|--------|
| Compiles (host, modern Rust + OpenSSL) | Pass |
| Docker build as checked in | Fail |
| Tests | 1 passing; coverage thin |
| Clippy `-D warnings` / fmt | Fail |
| CI | Absent |
| Safe paper start | Pass (idle cycles; no money path) |
| Useful paper demo | Fail (no markets through filters; Claude/wallet required) |
| README / config docs | Misleading |
| License | Missing |
| Secret hygiene (committed) | OK; scanning disabled; paper still demands wallet env |
| Live-trading defaults | Live off by default; Kalshi path real and Kalshi enable defaults on |

**Launch readiness:** not ready for a public “install and trade” launch. Closest honest milestone: **paper-only MVP** after lockfile/toolchain/Docker/README/demo/license/CI and stronger live-trading safeguards.
