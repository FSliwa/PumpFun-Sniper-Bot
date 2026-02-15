# 🚀 Pump.fun Sniper Bot - Pełna Dokumentacja Techniczna

**Wersja:** V4.2 (Styczeń 2026)
**Język:** Rust
**Platforma:** Solana (Pump.fun)
**Autor:** Filip Śliwa / ASE Fund

---

## 📋 Spis Treści

1. [Przegląd Architektury](#1-przegląd-architektury)
2. [Struktura Plików Źródłowych](#2-struktura-plików-źródłowych)
3. [Przepływ Danych](#3-przepływ-danych)
4. [Moduły Szczegółowo](#4-moduły-szczegółowo)
5. [System ML/AI](#5-system-mlai)
6. [Konfiguracja](#6-konfiguracja)
7. [Baza Danych](#7-baza-danych)
8. [Deployment](#8-deployment)
9. [Statystyki i Analiza](#9-statystyki-i-analiza)
10. [Znane Problemy](#10-znane-problemy)

---

## 1. Przegląd Architektury

```
┌─────────────────────────────────────────────────────────────────────────────┐
│                           PUMP.FUN SNIPER BOT                               │
├─────────────────────────────────────────────────────────────────────────────┤
│                                                                             │
│  ┌──────────────┐    ┌──────────────┐    ┌──────────────┐                   │
│  │   DETECTOR   │    │   FILTER     │    │   TRADER     │                   │
│  │  (WebSocket) │───▶│  (Analyzer)  │───▶│  (Executor)  │                   │
│  │  (gRPC)      │    │  (ML/AI)     │    │  (Jito/Nozomi│                   │
│  │  (Webhook)   │    │  (Social)    │    │              │                   │
│  └──────────────┘    └──────────────┘    └──────────────┘                   │
│          │                  │                   │                           │
│          ▼                  ▼                   ▼                           │
│  ┌──────────────────────────────────────────────────────┐                   │
│  │                     DATABASE                          │                   │
│  │  (SQLite: trades, creator_reputation, daily_stats)   │                   │
│  └──────────────────────────────────────────────────────┘                   │
│          │                                                                  │
│          ▼                                                                  │
│  ┌──────────────┐    ┌──────────────┐    ┌──────────────┐                   │
│  │   MONITOR    │    │   NOTIFIER   │    │   STRATEGY   │                   │
│  │  (TP/SL/Exit)│    │  (Email)     │    │  (ML Score)  │                   │
│  └──────────────┘    └──────────────┘    └──────────────┘                   │
│                                                                             │
└─────────────────────────────────────────────────────────────────────────────┘
```

### Główny Flow

1. **DETECTION** - Wykrycie nowego tokena (<2s od utworzenia)
2. **FILTERING** - Analiza bezpieczeństwa i scoringu
3. **ML PREDICTION** - Predykcja pump/rug probability
4. **DECISION** - Decyzja buy/skip na podstawie score
5. **EXECUTION** - Kupno przez Jito Bundle (MEV protection)
6. **MONITORING** - Śledzenie ceny, TP/SL, partial exits
7. **EXIT** - Sprzedaż przez bonding curve lub Jupiter

---

## 2. Struktura Plików Źródłowych

```
src/
├── main.rs           (797 linii)  - Entry point, main loop
├── lib.rs            (61 linii)   - Module exports
├── config.rs         (565 linii)  - Konfiguracja z .env
├── database.rs       (928 linii)  - SQLite, trades, creator reputation
├── detector.rs       (707 linii)  - WebSocket detection, bonding curve parsing
├── geyser.rs         (463 linii)  - Helius gRPC ultra-fast detection
├── webhook.rs        (428 linii)  - HTTP webhook receiver
├── filter.rs         (985 linii)  - Token safety analysis
├── trader.rs         (2610 linii) - Core trading logic, buy/sell
├── monitor.rs        (1132 linii) - Price monitoring, TP/SL, exits
├── strategy.rs       (652 linii)  - Strategy engine, confidence scoring
├── ml_predictor.rs   (766 linii)  - AI/ML pump/rug prediction
├── social.rs         (520 linii)  - Twitter/X social signals
├── jito.rs           (414 linii)  - Jito Bundle Manager
├── multi_bundle.rs   (712 linii)  - Multi-provider bundles (Jito+Nozomi+FastLanes)
├── jupiter.rs        (243 linii)  - Jupiter DEX fallback
├── dexscreener.rs    (447 linii)  - DexScreener API integration
├── safety.rs         (353 linii)  - Honeypot detection, authority checks
├── notifier.rs       (537 linii)  - Email notifications (Resend)
├── backtest.rs       (451 linii)  - Historical backtesting
└── zerocopy.rs       (328 linii)  - Zero-copy bonding curve parsing

TOTAL: ~12,500 linii kodu Rust
```

---

## 3. Przepływ Danych

### 3.1 Detection Flow

```rust
// main.rs - Główna pętla
1. WebSocket/gRPC subscription do Pump.fun program (6EF8rrecthR5Dkzon8Nwu78hRvfCKubJ14M5uBEwF6P)
2. Parsowanie logsSubscribe: szukamy "Program log: Instruction: InitializeMint"
3. Ekstrakcja mint_address z transaction accounts
4. Obliczenie bonding_curve PDA: seeds = ["bonding-curve", mint.as_ref()]
5. Pobranie danych z bonding curve (real_sol_reserves, virtual_sol, creator)
6. Utworzenie NewToken struct i wysłanie do analizy
```

### 3.2 Analysis Flow

```rust
// filter.rs + strategy.rs + ml_predictor.rs
1. TokenFilter::analyze() - podstawowa analiza bezpieczeństwa
2. SocialChecker::check_token() - Twitter mentions/engagement
3. MLPredictor::predict() - AI pump/rug probability
4. StrategyEngine::analyze() - końcowy scoring

// Scoring weights (ml_predictor.rs):
velocity_pattern:    20%
volume_acceleration: 10%
buyer_diversity:     10%
social_momentum:     20%
creator_history:     25%  // Najważniejsze - ochrona przed dev dump
price_stability:      5%
time_pattern:        10%
```

### 3.3 Buy Flow

```rust
// trader.rs + main.rs
1. should_buy = final_score >= MIN_SCORE_TO_BUY (35.0)
2. Daily loss limit check (30%)
3. Balance check (BET_SIZE + reserve)
4. 5s DELAY (anti-dev-dump) - NEW V4.2
5. check_bonding_curve_health() - sprawdzenie czy SOL nie spadło
6. Jeśli SOL spadło >30% → SKIP (dev dump detected)
7. Recalkulacja velocity po delay
8. fast_buy() przez MultiBundleManager
```

### 3.4 Exit Flow

```rust
// monitor.rs - Multi-level partial exits
LEVEL 1: +25% → sell 40% (lock profit early)
LEVEL 2: +50% → sell 35% (secure gains)
LEVEL 3: +80% → sell 25% remaining (MOON!)

// Stagnation exit: 60s bez wzrostu ceny
// Dev dump detection: SOL drops >30%
// Stop Loss: -25% (configurable)
// Take Profit: +100% (configurable)
```

---

## 4. Moduły Szczegółowo

### 4.1 detector.rs - Token Detection

**Funkcje kluczowe:**
- `calculate_bonding_curve_pda(mint)` - oblicza PDA bonding curve
- `TokenDetector::start()` - uruchamia WebSocket subscription
- `parse_token_creation()` - parsuje transakcję tworzenia tokena

**Struktura BondingCurveData:**
```rust
pub struct BondingCurveData {
    pub virtual_sol_reserves: u64,    // offset 16-24
    pub virtual_token_reserves: u64,  // offset 8-16
    pub real_sol_reserves: u64,       // offset 32-40  ← ważne!
    pub real_token_reserves: u64,     // offset 24-32
    pub token_total_supply: u64,      // offset 40-48
    pub complete: bool,               // offset 48
    pub creator: Option<String>,      // offset 49-81
}
```

### 4.2 trader.rs - Core Trading

**Główne funkcje:**
- `fast_buy(&new_token)` - szybki zakup tokena
- `sell_position(&position)` - sprzedaż pozycji
- `check_bonding_curve_health(mint)` - sprawdzenie stanu bonding curve
- `is_creator_blacklisted(creator)` - sprawdzenie blacklisty

**BondingCurveHealth struct (NEW V4.2):**
```rust
pub struct BondingCurveHealth {
    pub current_sol_pumped: f64,    // Aktualny SOL w bonding curve
    pub sol_dropped_percent: f64,   // % spadku vs initial
    pub growth_percent: f64,        // % wzrostu
    pub is_healthy: bool,           // czy >= 0.5 SOL
}
```

### 4.3 monitor.rs - Price Monitoring

**Exit strategie:**
1. **Partial TP** - 3 poziomy (+25%, +50%, +80%)
2. **Trailing Stop** - dynamiczny SL
3. **Stagnation Exit** - 60s bez wzrostu
4. **Dev Dump Detection** - nagły spadek SOL

### 4.4 ml_predictor.rs - AI/ML System

**Features (7 cech):**
| Feature | Waga | Opis |
|---------|------|------|
| velocity_pattern | 20% | LSTM-style velocity analysis |
| volume_acceleration | 10% | Druga pochodna velocity |
| buyer_diversity | 10% | Unikalni kupujący vs wieloryby |
| social_momentum | 20% | Twitter/X engagement |
| creator_history | 25% | Win rate twórcy |
| price_stability | 5% | Wariancja cen |
| time_pattern | 10% | Optymalna godzina |

**Rug Indicators:**
```rust
(sol > 10 && buyers < 5,     0.25),  // Few buyers
(velocity < 20,              0.15),  // Low velocity
(creator_history < 30,       0.30),  // Bad creator
(creator_history < 10,       0.25),  // Very bad creator
(age > 300s && sol < 1,      0.10),  // Dead token
(sol > 5 && age < 3s,        0.20),  // Suspicious early pump
```

**Recommendation logic:**
```rust
if rug_prob > 0.6       → "RUG_ALERT"
if pump > 0.75 && risk < 0.3 → "STRONG_BUY"
if pump > 0.55 && risk < 0.5 → "BUY"
if pump > 0.4           → "HOLD"
else                    → "AVOID"
```

---

## 5. System ML/AI

### 5.1 Architektura

```
┌─────────────────────────────────────────────────────┐
│                  ML PREDICTOR                        │
├─────────────────────────────────────────────────────┤
│  1. External Service (opcjonalnie)                  │
│     URL: http://localhost:5000/predict              │
│     (Python FastAPI z XGBoost/LSTM)                 │
│                                                     │
│  2. Wbudowane Heurystyki (fallback)                │
│     - XGBoost-like weighted scoring                │
│     - LSTM-style velocity analysis                 │
│     - Rug indicator detection                      │
└─────────────────────────────────────────────────────┘
```

### 5.2 Formuly

```rust
// Weighted Score (0-100)
weighted_score = Σ(feature[i] × weight[i])

// Pump Probability (sigmoid)
pump_prob = 1 / (1 + exp(-0.05 × (weighted_score - 50)))

// Risk Score
risk = rug_prob×0.4 + (1-stability)×0.3 + (1-diversity)×0.2 + late_entry×0.1
```

---

## 6. Konfiguracja

### 6.1 .env File

```bash
# === RPC ===
RPC_URL=https://api.mainnet-beta.solana.com
WS_URL=wss://api.mainnet-beta.solana.com
HELIUS_API_KEY=<key>  # Optional, for faster detection

# === TRADING ===
BET_SIZE_SOL=0.03
MAX_DAILY_SPEND_SOL=20
MAX_CONCURRENT_POSITIONS=5
TAKE_PROFIT_PERCENT=100
STOP_LOSS_PERCENT=25
POSITION_TIMEOUT_MINUTES=2

# === FILTERS ===
MIN_LIQUIDITY_SOL=20
MIN_TRANSACTIONS=80
MIN_TOKEN_AGE_SECONDS=2
MAX_TOKEN_AGE_SECONDS=6
MIN_RUG_CHECK_SCORE=0.6

# === RISK MANAGEMENT ===
DAILY_LOSS_LIMIT_PERCENT=30
MAX_CONSECUTIVE_LOSSES=15
SLIPPAGE_PERCENT=15

# === MEV PROTECTION ===
USE_JITO_BUNDLES=true
JITO_TIP_LAMPORTS=20000
ENABLE_NOZOMI=true
ENABLE_FASTLANES=true

# === ML ===
ENABLE_ML_PREDICTOR=true
ML_SERVICE_URL=http://localhost:5000
ML_WEIGHT=0.25
ML_MIN_CONFIDENCE=0.6

# === SOCIAL ===
TWITTER_API_KEY=<key>

# === NOTIFICATIONS ===
ENABLE_EMAIL=true
RESEND_API_KEY=<key>
EMAIL_TO=email@example.com
```

---

## 7. Baza Danych

### 7.1 Schemat SQLite

```sql
-- Trades table
CREATE TABLE trades (
    id TEXT PRIMARY KEY,
    mint_address TEXT NOT NULL,
    symbol TEXT,
    creator TEXT,
    amount_tokens INTEGER NOT NULL,
    amount_sol_lamports INTEGER NOT NULL,
    entry_price REAL NOT NULL,
    exit_price REAL,
    opened_at TEXT NOT NULL,
    closed_at TEXT,
    status TEXT NOT NULL,  -- 'Open', 'ClosedProfit', 'ClosedLoss', 'ClosedTimeout'
    buy_signature TEXT NOT NULL,
    sell_signature TEXT,
    realized_pnl_sol REAL,
    take_profit_percent REAL NOT NULL,
    stop_loss_percent REAL NOT NULL,
    created_at TEXT NOT NULL
);

-- Creator reputation table
CREATE TABLE creator_reputation (
    creator_address TEXT PRIMARY KEY,
    total_trades INTEGER NOT NULL DEFAULT 0,
    profitable_trades INTEGER NOT NULL DEFAULT 0,
    losing_trades INTEGER NOT NULL DEFAULT 0,
    total_pnl_sol REAL NOT NULL DEFAULT 0,
    avg_pnl_percent REAL NOT NULL DEFAULT 0,
    is_blacklisted INTEGER NOT NULL DEFAULT 0,
    blacklist_reason TEXT,
    first_seen_at TEXT,
    last_seen_at TEXT,
    updated_at TEXT
);

-- Daily stats table
CREATE TABLE daily_stats (
    date TEXT PRIMARY KEY,
    trade_count INTEGER NOT NULL DEFAULT 0,
    wins INTEGER NOT NULL DEFAULT 0,
    losses INTEGER NOT NULL DEFAULT 0,
    total_pnl_sol REAL NOT NULL DEFAULT 0,
    spent_sol REAL NOT NULL DEFAULT 0,
    consecutive_losses INTEGER NOT NULL DEFAULT 0,
    updated_at TEXT
);

-- Blacklist table
CREATE TABLE blacklist (
    address TEXT PRIMARY KEY,
    type TEXT NOT NULL,  -- 'creator' or 'token'
    reason TEXT,
    added_at TEXT
);
```

### 7.2 Funkcje Bazy Danych - Status Użycia

| Funkcja | Używana | Gdzie |
|---------|---------|-------|
| `new()` | ✅ | main.rs |
| `save_trade()` | ✅ | trader.rs, monitor.rs, main.rs |
| `get_trade()` | ⚠️ NIE | Nie znaleziono użycia |
| `get_open_trades()` | ✅ | trader.rs |
| `get_trades_in_range()` | ⚠️ NIE | Nie znaleziono użycia |
| `get_today_stats()` | ✅ | trader.rs |
| `update_daily_stats()` | ✅ | trader.rs, main.rs |
| `add_to_blacklist()` | ⚠️ NIE | Tylko w testach |
| `is_blacklisted()` | ⚠️ NIE | Lokalna metoda w filter.rs |
| `log()` | ⚠️ NIE | Nie używana (tracing instead) |
| `get_overall_stats()` | ✅ | main.rs |
| `export_to_csv()` | ✅ | main.rs |
| `get_creator_reputation()` | ✅ | monitor.rs, filter.rs |
| `save_creator_reputation()` | ✅ | trader.rs, monitor.rs, main.rs |
| `get_blacklisted_creators()` | ⚠️ NIE | Nie znaleziono użycia |
| `get_all_creator_reputations()` | ⚠️ NIE | Nie znaleziono użycia |
| `is_creator_blacklisted()` | ✅ | trader.rs |
| `get_creator_reputation_stats()` | ⚠️ NIE | Nie znaleziono użycia |

**⚠️ 7 funkcji niezaimplementowanych w głównej logice bota!**

### 7.3 Aktualne Statystyki (31.01.2026)

```
Total Trades: 127
- ClosedProfit: 7 (5.5%)
- ClosedLoss: 50 (39.4%)
- ClosedTimeout: 70 (55.1%)

Total PnL: -0.3035 SOL
Win Rate: 8.66%

Creator Reputations: 123
Blacklisted Creators: 1
```

---

## 8. Deployment

### 8.1 Wymagania

- Rust 1.75+
- Linux (Ubuntu 22.04+)
- 2GB RAM, 2 CPU cores
- Solana CLI

### 8.2 Build & Run

```bash
# Build
cd pump-fun-sniper-bot
cargo build --release

# Run
./target/release/pump-sniper

# Jako systemd service
sudo systemctl start pump-sniper
sudo journalctl -u pump-sniper -f
```

### 8.3 Systemd Service

```ini
[Unit]
Description=Pump.fun Sniper Bot
After=network.target

[Service]
Type=simple
User=filipsliwa
WorkingDirectory=/home/filipsliwa/pump-fun-sniper-bot
ExecStart=/home/filipsliwa/pump-fun-sniper-bot/target/release/pump-sniper
Restart=always
RestartSec=5
Environment=RUST_BACKTRACE=1

[Install]
WantedBy=multi-user.target
```

---

## 9. Statystyki i Analiza

### 9.1 Logi do Monitorowania

```bash
# ML Predictions
🧠 ML: {token} | Pump: {pump}% | Rug: {rug}% | {recommendation} | Conf: {conf}% | Risk: {risk}%

# Analysis Summary
📊 ANALYSIS: {token} | Score: {score} | Conf: {level} | ML: {rec} | Social: {s} | Creator: {c}% | Velocity: {v}

# Buy Signal
🎯 BUY SIGNAL: {token} | Score: {score} | Confidence: {level} | Size: {size} SOL

# Sniped
✅ SNIPED: {token} at {price}

# Dev Dump Detection
🚨 DEV DUMP DETECTED: {token} - SOL dropped {percent}%

# Partial Exits
🎯 TP LEVEL 1 [EARLY]: Selling 40% of {token} at +{pnl}%
🎯 TP LEVEL 2 [GOOD]: Selling 35% of {token} at +{pnl}%
🚀 TP LEVEL 3 [MOON]: Selling remaining 25% at +{pnl}%

# Daily Limit
⛔ Daily loss limit reached: {current}% >= {limit}%
```

### 9.2 Komendy Diagnostyczne

```bash
# Status bota
sudo systemctl status pump-sniper

# Logi na żywo
sudo journalctl -u pump-sniper -f

# Ostatnie 100 linii
sudo journalctl -u pump-sniper -n 100 --no-pager

# Statystyki z bazy
sqlite3 ~/pump-fun-sniper-bot/data/trades.db 'SELECT COUNT(*), status FROM trades GROUP BY status'

# Win rate
sqlite3 ~/pump-fun-sniper-bot/data/trades.db 'SELECT ROUND(100.0 * SUM(CASE WHEN realized_pnl_sol > 0 THEN 1 ELSE 0 END) / COUNT(*), 2) as win_rate FROM trades'
```

---

## 10. Znane Problemy

### 10.1 Aktualne Issues

| Problem | Status | Opis |
|---------|--------|------|
| Daily Loss Limit | ⚠️ Active | Bot zablokowany przy 31.24% straty (limit 30%) |
| Helius Rate Limit | ⚠️ Active | 429 Too Many Requests - używamy publicznego RPC |
| Win Rate niski | 🔄 Working | 8.66% - nowe funkcje nie przetestowane |
| 5s Delay | ✅ Implemented | Czeka 5s przed kupnem (anti-dev-dump) |
| Bonding Curve Offset | ✅ Fixed | Naprawiono offset 24→32 dla real_sol_reserves |
| Auto-blacklist | ✅ Implemented | Twórcy są blacklistowani po dev-dump |
| Creator Stats | ✅ Implemented | Statystyki przy starcie bota |
| Blacklist Loading | ✅ Implemented | Ładowanie blacklisty przy starcie |

### 10.2 Rekomendowane Zmiany

1. **Zwiększyć DAILY_LOSS_LIMIT_PERCENT** do 50-60%
2. **Dodać HOURLY_LOSS_LIMIT_PERCENT** jako bezpieczniejszą alternatywę
3. **Przywrócić Helius API** po cooldown (24h)
4. **Obniżyć MIN_SCORE_TO_BUY** dla testów do 25

---

## 📞 Kontakt

- **Autor:** Filip Śliwa
- **Email:** filipsliwa.business.contact@gmail.com
- **Projekt:** ASE Fund Trading System

---

*Dokumentacja wygenerowana automatycznie: 31.01.2026*
