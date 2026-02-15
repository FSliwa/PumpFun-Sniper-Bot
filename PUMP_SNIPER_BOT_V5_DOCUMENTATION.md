# 🚀 PUMP.FUN SNIPER BOT - KOMPLETNA DOKUMENTACJA TECHNICZNA

> **Wersja**: 5.1.0 (Styczeń 2026)  
> **Język**: Rust + Python (ML Service)  
> **Serwer**: titan-public (ASE-Titan-v3)

---

## 📋 SPIS TREŚCI

1. [Przegląd Systemu](#1-przegląd-systemu)
2. [Architektura](#2-architektura)
3. [Komponenty Rust Bot](#3-komponenty-rust-bot)
4. [ML Service (Python)](#4-ml-service-python)
5. [Baza Danych](#5-baza-danych)
6. [Konfiguracja](#6-konfiguracja)
7. [Deployment](#7-deployment)
8. [API Endpoints](#8-api-endpoints)
9. [Algorytmy Tradingowe](#9-algorytmy-tradingowe)
10. [Monitoring i Logi](#10-monitoring-i-logi)
11. [Troubleshooting](#11-troubleshooting)

---

## 1. PRZEGLĄD SYSTEMU

### 1.1 Cel Bota
Automatyczny trading bot dla tokenów Pump.fun na blockchainie Solana. Bot wykrywa nowe tokeny w ciągu milisekund, analizuje je przez AI/ML i wykonuje transakcje z ultra-niskim opóźnieniem.

### 1.2 Główne Funkcjonalności

| Funkcja | Opis | Latencja |
|---------|------|----------|
| **Helius gRPC Detection** | Ultra-szybka detekcja przez Yellowstone | <30ms |
| **Webhook Detection** | Helius webhooks | 1-3s |
| **WebSocket Detection** | Pump.fun logs | 10-15s |
| **ML Prediction** | AI pump/rug prediction | ~10ms |
| **Multi-Bundle Execution** | Jito + Nozomi + FastLanes | Race to first |
| **Online Learning** | Adaptive weights + Q-Learning | Real-time |

### 1.3 Stack Technologiczny

```
┌─────────────────────────────────────────────────────────────┐
│                     PUMP.FUN SNIPER BOT                     │
├─────────────────────────────────────────────────────────────┤
│  DETECTION LAYER                                            │
│  ├── Helius Yellowstone gRPC (<30ms)                       │
│  ├── Helius Webhooks (1-3s)                                │
│  └── WebSocket Pump.fun Logs (10-15s)                      │
├─────────────────────────────────────────────────────────────┤
│  ANALYSIS LAYER                                             │
│  ├── Token Filter (liquidity, age, rug-check)              │
│  ├── Safety Module (honeypot, freeze authority)            │
│  ├── ML Predictor (pump/rug probability)                   │
│  ├── Social Scanner (Twitter/X KOL detection)              │
│  └── Creator Reputation (historical performance)           │
├─────────────────────────────────────────────────────────────┤
│  EXECUTION LAYER                                            │
│  ├── Jito Block Engine (priority bundles)                  │
│  ├── Nozomi MEV (backup provider)                          │
│  ├── FastLanes (third provider)                            │
│  └── Jupiter Swap (fallback for migrated tokens)           │
├─────────────────────────────────────────────────────────────┤
│  MONITORING LAYER                                           │
│  ├── Price Monitor (trailing stop, multi-TP)               │
│  ├── Dev Dump Detection                                    │
│  └── Position Manager (timeout, P&L tracking)              │
├─────────────────────────────────────────────────────────────┤
│  ML SERVICE (Python)                                        │
│  ├── Semantic Kernel Integration                           │
│  ├── GradientBoosting Classifier                           │
│  ├── Adaptive Weights (online learning)                    │
│  └── Q-Learning Agent                                      │
└─────────────────────────────────────────────────────────────┘
```

---

## 2. ARCHITEKTURA

### 2.1 Diagram Przepływu

```
[Pump.fun Program] 
        │
        ▼
┌───────────────────┐
│   DETECTION       │
│  ├── gRPC        │──> Najszybsza (<30ms)
│  ├── Webhook     │──> Średnia (1-3s)  
│  └── WebSocket   │──> Fallback (10-15s)
└───────────────────┘
        │
        ▼
┌───────────────────┐
│   PRE-FILTER      │
│  ├── Age check   │
│  ├── Duplicates  │
│  └── Blacklist   │
└───────────────────┘
        │
        ▼
┌───────────────────┐
│   ANALYSIS        │
│  ├── Filter      │──> Liquidity, Rug Check
│  ├── Safety      │──> Honeypot Detection
│  ├── ML          │──> Pump/Rug Probability
│  └── Social      │──> Twitter/X KOL
└───────────────────┘
        │
        ▼
┌───────────────────┐
│   DECISION        │
│  Strategy Engine  │
│  └── Score > 50   │──> BUY
└───────────────────┘
        │
        ▼
┌───────────────────┐
│   EXECUTION       │
│  Multi-Bundle     │
│  ├── Jito        │
│  ├── Nozomi      │
│  └── FastLanes   │
└───────────────────┘
        │
        ▼
┌───────────────────┐
│   MONITORING      │
│  ├── Price       │
│  ├── TP/SL       │
│  ├── Trailing    │
│  └── Dev Dump    │
└───────────────────┘
```

### 2.2 Procesy Systemowe

| Proces | Port | Opis |
|--------|------|------|
| `pump-sniper` | - | Główny bot Rust |
| `semantic_kernel_ml_service.py` | 8765 | ML prediction service |
| `online_learning_daemon.py` | - | Daemon uczący się z wyników |

---

## 3. KOMPONENTY RUST BOT

### 3.1 Pliki Źródłowe

```
src/
├── main.rs              # Entry point, CLI, główna pętla
├── lib.rs               # Publiczne eksporty modułów
├── config.rs            # Konfiguracja z .env
├── trader.rs            # Logika handlowa (2611 linii)
├── detector.rs          # WebSocket detection
├── geyser.rs            # Helius gRPC ultra-fast
├── filter.rs            # Filtrowanie tokenów
├── safety.rs            # Honeypot detection
├── monitor.rs           # Monitoring cen, TP/SL
├── database.rs          # SQLite (929 linii)
├── ml_predictor.rs      # AI/ML V5.1 (1248 linii)
├── jito.rs              # Jito bundles
├── multi_bundle.rs      # Multi-provider bundles
├── social.rs            # Twitter/X API
├── strategy.rs          # Strategy engine
├── webhook.rs           # HTTP webhooks
├── dexscreener.rs       # DexScreener API
├── backtest.rs          # Backtesting
├── notifier.rs          # Email alerts
├── jupiter.rs           # Jupiter swap
└── zerocopy.rs          # Zero-copy parsing
```

### 3.2 Kluczowe Struktury Danych

#### Config (config.rs)
```rust
pub struct Config {
    pub wallet: WalletConfig,           // Klucz prywatny, adres
    pub rpc: RpcConfig,                 // RPC URL, WebSocket, gRPC
    pub trading: TradingConfig,         // TP/SL, bet size, max positions
    pub filtering: FilteringConfig,     // Min liquidity, token age
    pub safety: SafetyConfig,           // Daily loss limit
    pub ml: MLBotConfig,                // ML predictor config
    pub multi_bundle: MultiBundleBotConfig, // Multi-provider
}

pub struct TradingConfig {
    pub take_profit_percent: Decimal,   // Default: 100%
    pub stop_loss_percent: Decimal,     // Default: 50%
    pub bet_size_sol: Decimal,          // Default: 0.03 SOL
    pub max_daily_spend_sol: Decimal,   // Default: 1.0 SOL
    pub max_concurrent_positions: usize, // Default: 3
    pub position_timeout_minutes: u64,  // Default: 30 min
}
```

#### Position (trader.rs)
```rust
pub struct Position {
    pub id: Uuid,
    pub mint_address: String,
    pub symbol: Option<String>,
    pub creator: String,
    pub amount_tokens: u64,
    pub amount_sol_lamports: u64,
    pub entry_price: f64,
    pub current_price: f64,
    pub opened_at: DateTime<Utc>,
    pub closed_at: Option<DateTime<Utc>>,
    pub status: PositionStatus,
    pub buy_signature: String,
    pub sell_signature: Option<String>,
    pub realized_pnl_sol: Option<f64>,
}

pub enum PositionStatus {
    Open,
    ClosedProfit,
    ClosedLoss,
    ClosedTimeout,
    ClosedManual,
    Error(String),
}
```

#### MLPrediction (ml_predictor.rs)
```rust
pub struct MLPrediction {
    pub pump_probability: f64,         // 0.0-1.0
    pub rug_probability: f64,          // 0.0-1.0
    pub model_confidence: f64,
    pub predicted_max_gain_pct: f64,
    pub predicted_time_to_peak_sec: f64,
    pub risk_score: f64,
    pub recommendation: String,        // STRONG_BUY, BUY, HOLD, AVOID, RUG_ALERT
    pub feature_scores: FeatureScores,
    pub dev_hold_change: f64,          // V5.1 CRITICAL
}

pub struct FeatureScores {
    pub velocity_pattern: f64,
    pub volume_acceleration: f64,
    pub buyer_diversity: f64,
    pub social_momentum: f64,
    pub creator_history: f64,
    pub price_stability: f64,
    pub time_pattern: f64,
    pub dev_hold_change: f64,
    pub holder_concentration: f64,
}
```

### 3.3 Główne Funkcje Publiczne

#### trader.rs
```rust
impl Trader {
    pub async fn new(config: Arc<Config>) -> Result<Self>;
    pub async fn buy_token(&self, mint: &str, amount_sol: u64) -> Result<String>;
    pub async fn sell_position(&self, position: &Position, reason: &str) -> Result<String>;
    pub async fn get_sol_balance(&self) -> Result<u64>;
    pub async fn check_exit_conditions(&self, position: &Position) -> Option<ExitReason>;
    pub fn calculate_pnl_percent(&self, position: &Position) -> f64;
    pub fn calculate_kelly_bet_size(&self) -> Decimal;
}
```

#### ml_predictor.rs
```rust
impl MLPredictor {
    pub async fn new(config: MLPredictorConfig) -> Self;
    pub async fn predict(&self, mint: &str, ...) -> Result<MLPrediction>;
    pub async fn analyze_velocity_pattern(&self, mint: &str) -> f64;
    pub async fn calculate_volume_acceleration(&self, mint: &str) -> f64;
    pub async fn get_dev_hold_score(&self, mint: &str) -> f64;
    pub fn get_recommendation(&self, prediction: &MLPrediction) -> String;
}
```

#### filter.rs
```rust
impl TokenFilter {
    pub async fn new(config: Arc<Config>) -> Self;
    pub async fn analyze_token(&self, mint: &str) -> Result<TokenAnalysis>;
    pub fn quick_filter(&self, token: &TokenInfo) -> bool;
}
```

---

## 4. ML SERVICE (Python)

### 4.1 Struktura

```
ml_service/
├── semantic_kernel_ml_service.py  # Główny serwis (967 linii)
├── online_learning_daemon.py      # Daemon uczenia
├── generate_massive_dataset_v2.py # Generator datasetów
├── backtest_runner.py             # Backtesting z ML
├── requirements.txt               # Zależności Python
├── models/                        # Zapisane modele
│   ├── pump_classifier.pkl
│   ├── rug_classifier.pkl
│   ├── scaler.pkl
│   ├── adaptive_weights.json
│   └── q_agent.json
└── datasets/                      # Datasety treningowe
    └── massive_dataset_1M_*.parquet
```

### 4.2 Klasy ML Service

#### MLConfig
```python
@dataclass
class MLConfig:
    model_dir: str = "models"
    dataset_dir: str = "datasets"
    online_learning_enabled: bool = True
    online_learning_batch_size: int = 50
    retrain_interval_minutes: int = 60
    min_samples_for_retrain: int = 100
    
    feature_cols: List[str] = [
        "velocity_pattern",
        "volume_acceleration",
        "buyer_diversity",
        "social_momentum",
        "creator_history",
        "price_stability",
        "time_pattern",
        "dev_hold_change",
        "holder_concentration"
    ]
    
    # Thresholds
    rug_hard_skip_threshold: float = 0.4
    rug_soft_skip_threshold: float = 0.6
    pump_strong_buy_threshold: float = 0.8
    pump_buy_threshold: float = 0.6
```

#### AdaptiveWeightsManager
```python
class AdaptiveWeightsManager:
    """
    Online learning z gradient descent.
    Wagi aktualizowane po każdym tradzie.
    """
    def __init__(self, initial_weights: Dict[str, float], learning_rate=0.01):
        self.weights = initial_weights.copy()
        self.learning_rate = learning_rate
        self.momentum = {k: 0.0 for k in weights}
        self.trades_learned = 0
    
    def update(self, features: Dict, outcome: str, pnl_percent: float):
        """Gradient descent update based on trade outcome"""
        if outcome == "profit":
            target = 1.0 + min(pnl_percent / 100.0, 2.0)
        elif outcome == "loss":
            target = max(0.0, 0.5 + pnl_percent / 100.0)
        elif outcome == "rug":
            target = 0.0
        else:  # timeout
            target = 0.5
        
        prediction = sum(self.weights[k] * v/100 for k, v in features.items())
        error = target - prediction
        
        for k, v in features.items():
            gradient = (v / 100.0) * error
            self.momentum[k] = 0.9 * self.momentum[k] + 0.1 * gradient
            self.weights[k] += self.learning_rate * self.momentum[k]
            self.weights[k] = max(0.05, min(0.3, self.weights[k]))
        
        # Normalize
        total = sum(self.weights.values())
        self.weights = {k: v/total for k, v in self.weights.items()}
```

#### QLearningAgent
```python
class QLearningAgent:
    """
    Q-Learning dla decyzji BUY/SKIP.
    State = discretized (pump_prob, rug_prob, volume).
    """
    def __init__(self, alpha=0.1, gamma=0.95, epsilon=0.2):
        self.q_table = {}  # state_hash -> [skip_value, buy_value]
        self.alpha = alpha
        self.gamma = gamma
        self.epsilon = epsilon
    
    def get_action(self, pump_prob, rug_prob, volume) -> str:
        state_hash = self._discretize(pump_prob, rug_prob, volume)
        
        if random.random() < self.epsilon:
            return random.choice(["SKIP", "BUY"])
        
        if state_hash not in self.q_table:
            self.q_table[state_hash] = [0.0, 0.0]
        
        return "BUY" if self.q_table[state_hash][1] > self.q_table[state_hash][0] else "SKIP"
```

### 4.3 API Endpoints

| Endpoint | Method | Opis |
|----------|--------|------|
| `/health` | GET | Health check |
| `/predict` | POST | ML prediction dla tokenu |
| `/trade_outcome` | POST | Zapisz wynik trade'a (online learning) |
| `/status` | GET | Status modeli i wag |
| `/retrain` | POST | Wymuś retraining |

#### Request Format (predict)
```json
{
    "mint_address": "TokenMintAddress",
    "feature_scores": {
        "velocity_pattern": 75.0,
        "volume_acceleration": 60.0,
        "buyer_diversity": 80.0,
        "social_momentum": 0.0,
        "creator_history": 50.0,
        "price_stability": 65.0,
        "time_pattern": 70.0,
        "dev_hold_change": 100.0,
        "holder_concentration": 85.0
    },
    "sol_pumped": 10.5,
    "buyer_count": 50
}
```

#### Response Format
```json
{
    "pump_probability": 0.8143,
    "rug_probability": 0.0,
    "model_confidence": 0.96,
    "predicted_max_gain_pct": 137.15,
    "predicted_time_to_peak_sec": 60.0,
    "risk_score": 0.02,
    "recommendation": "STRONG_BUY",
    "feature_scores": {...},
    "dev_hold_change": 100.0
}
```

---

## 5. BAZA DANYCH

### 5.1 Schemat SQLite

```sql
-- Tabela główna: trades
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
    status TEXT NOT NULL,
    buy_signature TEXT NOT NULL,
    sell_signature TEXT,
    realized_pnl_sol REAL,
    take_profit_percent REAL NOT NULL,
    stop_loss_percent REAL NOT NULL,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- Statystyki dzienne
CREATE TABLE daily_stats (
    date TEXT PRIMARY KEY,
    trade_count INTEGER NOT NULL DEFAULT 0,
    wins INTEGER NOT NULL DEFAULT 0,
    losses INTEGER NOT NULL DEFAULT 0,
    total_pnl_sol REAL NOT NULL DEFAULT 0,
    spent_sol REAL NOT NULL DEFAULT 0,
    consecutive_losses INTEGER NOT NULL DEFAULT 0,
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- Reputacja kreatorów
CREATE TABLE creator_reputation (
    creator_address TEXT PRIMARY KEY,
    total_trades INTEGER NOT NULL DEFAULT 0,
    profitable_trades INTEGER NOT NULL DEFAULT 0,
    losing_trades INTEGER NOT NULL DEFAULT 0,
    total_pnl_sol REAL NOT NULL DEFAULT 0,
    avg_pnl_percent REAL NOT NULL DEFAULT 0,
    last_trade_at TEXT,
    priority_score REAL NOT NULL DEFAULT 50.0
);
```

### 5.2 Lokalizacja
- **Ścieżka**: `/home/filipsliwa/pump-fun-sniper-bot/data/trades.db`
- **Rozmiar**: ~192 KB (129 transakcji)

---

## 6. KONFIGURACJA

### 6.1 Zmienne Środowiskowe (.env)

```bash
# ===== WALLET =====
PRIVATE_KEY=your_base58_private_key
WALLET_ADDRESS=your_wallet_address

# ===== RPC =====
RPC_URL=https://mainnet.helius-rpc.com/?api-key=YOUR_KEY
HELIUS_WS_URL=wss://mainnet.helius-rpc.com/?api-key=YOUR_KEY
HELIUS_API_KEY=your_helius_api_key

# ===== TRADING =====
TAKE_PROFIT_PERCENT=100
STOP_LOSS_PERCENT=50
BET_SIZE_SOL=0.03
MAX_DAILY_SPEND_SOL=1.0
MAX_CONCURRENT_POSITIONS=3
POSITION_TIMEOUT_MINUTES=30

# ===== SAFETY =====
DAILY_LOSS_LIMIT_PERCENT=50
MAX_CONSECUTIVE_LOSSES=5

# ===== ML SERVICE =====
ML_SERVICE_URL=http://localhost:8765
ML_SERVICE_ENABLED=true
ENABLE_ADAPTIVE_WEIGHTS=true
ENABLE_Q_LEARNING=true
```

---

## 7. DEPLOYMENT

### 7.1 Komendy Deployment

```bash
# 1. Kompilacja bota Rust
cd ~/pump-fun-sniper-bot
cargo build --release

# 2. Uruchomienie ML Service
cd ml_service
source venv/bin/activate
nohup python3 semantic_kernel_ml_service.py > ml_sk.log 2>&1 &

# 3. Uruchomienie Online Learning Daemon
nohup python3 online_learning_daemon.py > learning_daemon.log 2>&1 &

# 4. Uruchomienie bota
sudo systemctl start pump-sniper

# Sprawdzenie statusu
sudo systemctl status pump-sniper
curl http://localhost:8765/health
```

---

## 8. ALGORYTMY TRADINGOWE

### 8.1 Kelly Criterion

```rust
fn calculate_kelly_bet_size(&self) -> Decimal {
    let stats = self.daily_stats.read();
    let total = stats.wins + stats.losses;
    
    if total < 5 {
        return self.config.trading.bet_size_sol;
    }
    
    let p = stats.wins as f64 / total as f64;
    let b = stats.total_win_pct / stats.total_loss_pct;
    
    let kelly = ((b * p) - (1.0 - p)) / b;
    let kelly_fraction = kelly.max(0.0).min(0.25);
    
    self.config.trading.max_daily_spend_sol * Decimal::from_f64(kelly_fraction)
}
```

### 8.2 Score Calculation

```rust
fn calculate_final_score(&self, analysis: &TokenAnalysis, ml: &MLPrediction) -> f64 {
    let liquidity_score = analysis.liquidity_score * 0.20;
    let age_score = analysis.age_score * 0.10;
    let rug_score = (1.0 - analysis.rug_risk) * 0.20;
    let creator_score = analysis.creator_reputation * 0.15;
    let social_score = analysis.social_score * 0.10;
    let ml_score = ml.pump_probability * 0.25;
    
    let base_score = liquidity_score + age_score + rug_score + 
                     creator_score + social_score + ml_score;
    
    if ml.rug_probability > 0.4 {
        return 0.0;
    }
    
    if ml.recommendation == "STRONG_BUY" {
        return base_score * 1.2;
    }
    
    base_score * 100.0
}
```

---

## 9. MONITORING I LOGI

### 9.1 Lokalizacje Logów

| Log | Ścieżka |
|-----|---------|
| Bot logs | `journalctl -u pump-sniper` |
| ML Service | `~/pump-fun-sniper-bot/ml_service/ml_sk.log` |
| Learning Daemon | `~/pump-fun-sniper-bot/ml_service/learning_daemon.log` |

### 9.2 Komendy Diagnostyczne

```bash
# Sprawdź status usług
sudo systemctl status pump-sniper
ps aux | grep semantic_kernel

# Test ML endpoint
curl -s http://localhost:8765/health
curl -s http://localhost:8765/status | python3 -m json.tool

# Sprawdź bazę danych
sqlite3 ~/pump-fun-sniper-bot/data/trades.db "SELECT COUNT(*), status FROM trades GROUP BY status;"
```

---

## 10. STATYSTYKI Z PRODUKCJI (31.01.2026)

| Metryka | Wartość |
|---------|---------|
| Łączne transakcje | 129 |
| Profit | 7 (5.4%) |
| Loss | 51 (39.5%) |
| Timeout | 71 (55.0%) |
| Daily loss | 68.28% |
| Balance | 0.0519 SOL |
| ML Samples trained | 1100 |
| Trades learned (online) | 100 |

---

**Dokument wygenerowany automatycznie**  
**Data**: 31 stycznia 2026  
**Wersja dokumentacji**: 1.0
