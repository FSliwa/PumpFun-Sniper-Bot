# 🚀 Pump.fun Sniper Bot V2 - Nowe Moduły

## Podsumowanie Ulepszeń

Bot został rozszerzony o 5 nowych modułów zapewniających znaczące ulepszenia w szybkości i efektywności tradingu.

---

## 📦 Nowe Moduły

### 1. Jito Bundle Manager (`src/jito.rs`)
**~340 linii kodu**

Integracja z Jito Block Engine dla priorytetowego lądowania transakcji.

```rust
pub struct JitoBundleManager {
    keypair: Arc<Keypair>,
    client: Client,
}

pub enum TipPriority {
    Low,      // 50k lamports
    Medium,   // 100k lamports  
    High,     // 200k lamports
    VeryHigh, // 500k lamports
}
```

**Funkcjonalności:**
- 8 rotujących tip accounts (Frankfurt endpoint)
- Dynamiczny tip level na podstawie confidence score
- Bundle sending z confirmation waiting
- Fallback przy błędach

---

### 2. Social Checker (`src/social.rs`)
**~480 linii kodu**

Integracja z Twitter/X API dla wykrywania social hype.

```rust
pub struct SocialChecker {
    api_key: String,
    client: Client,
    cache: Arc<RwLock<HashMap<String, CachedSignal>>>,
}

pub struct TokenScore {
    pub hype_score: f64,        // 0-100
    pub kelly_multiplier: f64,  // 0.5-2.0
    pub confidence: String,     // "low"/"medium"/"high"
}
```

**Funkcjonalności:**
- Wyszukiwanie wzmianek na Twitter (ostatnie 15 min)
- KOL detection (influencerzy >10k followers)
- Viral detection (>1000 engagement w <5 min)
- Cache z 60s TTL
- Hype score obliczany na podstawie engagement

---

### 3. Helius gRPC Detector (`src/geyser.rs`)
**~380 linii kodu**

Ultra-szybka detekcja tokenów przez Yellowstone gRPC.

```rust
pub struct GeyserDetector {
    config: Arc<Config>,
    grpc_url: String,
    api_key: String,
    token_sender: mpsc::Sender<NewToken>,
}
```

**Funkcjonalności:**
- Detekcja <30ms (vs 100-300ms WebSocket)
- Subskrypcja na Pump.fun program transactions
- Automatyczny reconnect przy błędach
- Deduplication seen tokens

---

### 4. Strategy Engine (`src/strategy.rs`)
**~400 linii kodu**

Confidence-based trading z dynamicznym Kelly sizing.

```rust
pub struct StrategyEngine {
    config: Arc<Config>,
    trader: Arc<Trader>,
    filter: Arc<TokenFilter>,
    social_checker: Option<Arc<SocialChecker>>,
    jito_manager: Option<Arc<JitoBundleManager>>,
}

pub enum ConfidenceLevel {
    VeryLow,  // 0-20%  → skip
    Low,      // 20-40% → 0.5x bet
    Medium,   // 40-60% → 1.0x bet
    High,     // 60-80% → 1.5x bet
    VeryHigh, // 80-100% → 2.0x bet
}
```

**Scoring:**
- Filter safety: 30%
- Social hype: 25%
- Creator reputation: 25%
- Velocity (SOL/sec): 20%

**Scaled Exits:**
```rust
pub struct ScaledExitConfig {
    pub first_tp: (f64, f64),       // +100% → sell 30%
    pub second_tp: (f64, f64),      // +200% → sell 30%
    pub trailing_stop_offset: f64,  // 20% od peak
    pub stagnation_seconds: u64,    // 30s bez wzrostu
    pub hard_stop_loss: f64,        // -30% max loss
}
```

---

### 5. Zero-Copy Parser (`src/zerocopy.rs`)
**~260 linii kodu**

Szybkie parsowanie bonding curve bez alokacji.

```rust
#[repr(C, packed)]
#[derive(Pod, Zeroable)]
pub struct BondingCurveRaw {
    pub discriminator: [u8; 8],
    pub virtual_token_reserves: u64,
    pub virtual_sol_reserves: u64,
    pub real_token_reserves: u64,
    pub real_sol_reserves: u64,
    pub total_supply: u64,
    pub complete: u8,
}
```

**Funkcjonalności:**
- Zero-copy parsing z bytemuck
- `parse_price_only()` - tylko cena, brak alokacji
- `is_complete()` - szybkie sprawdzenie migracji
- Obliczenia buy/sell z constant product formula
- Price impact calculation

---

## ⚙️ Zmiany w Istniejących Plikach

### `src/lib.rs`
```rust
// Nowe eksporty
pub mod geyser;
pub mod jito;
pub mod social;
pub mod strategy;
pub mod zerocopy;

pub use geyser::{GeyserDetector, GeyserMonitor};
pub use jito::{JitoBundleManager, TipPriority};
pub use social::{SocialChecker, SocialSignal, TokenScore};
pub use strategy::{ConfidenceLevel, CompleteTokenAnalysis, ScaledExitConfig, StrategyEngine};
pub use zerocopy::{BondingCurveRaw, ParsedBondingCurve, parse_price_only};
```

### `src/config.rs`
```rust
pub struct Config {
    // ... existing fields ...
    
    // NEW V2 fields
    pub twitter_api_key: Option<String>,
    pub jito_tip_multiplier: Option<f64>,
}
```

### `src/trader.rs`
```rust
impl Trader {
    // NEW V2 methods
    pub fn get_keypair(&self) -> Arc<Keypair>;
    pub async fn get_creator_win_rate(&self, creator: &str) -> Option<f64>;
}
```

### `src/main.rs`
- Integracja gRPC detector (triple detection: gRPC + WebSocket + Webhook)
- Inicjalizacja JitoBundleManager
- Inicjalizacja SocialChecker (jeśli TWITTER_API_KEY)
- Inicjalizacja StrategyEngine
- Strategy-based trading zamiast aggressive mode

### `Cargo.toml`
```toml
# NEW dependencies
bincode = "1.3"
urlencoding = "2.1"
bytemuck = { version = "1.14", features = ["derive"] }
```

### `.env.example`
```env
# V2 FEATURES
TWITTER_API_KEY=your_twitter_api_key_here
JITO_TIP_MULTIPLIER=1.0
```

---

## 📊 Porównanie V1 vs V2

| Funkcja | V1 | V2 |
|---------|----|----|
| Detekcja | WebSocket (100-300ms) | gRPC (<30ms) + WebSocket |
| Transakcje | Standard RPC | Jito Bundles (priorytet) |
| Analiza | Quick filter only | Multi-signal scoring |
| Sizing | Fixed bet size | Dynamic Kelly * confidence |
| Social | Brak | Twitter hype detection |
| Exits | Fixed TP/SL | Partial + Scaled + Trailing |
| Parsing | Borsh (allocations) | Zero-copy (bytemuck) |

---

## 🚀 Uruchomienie V2

1. Zaktualizuj `.env`:
```env
HELIUS_API_KEY=your_helius_key
TWITTER_API_KEY=your_twitter_key
JITO_TIP_MULTIPLIER=1.0
```

2. Rebuild:
```bash
cargo build --release
```

3. Run:
```bash
./target/release/pump-sniper
```

Logi powinny pokazać:
```
✅ Jito Bundle Manager initialized (Frankfurt endpoint)
✅ Social Checker initialized (Twitter API)
✅ Strategy Engine initialized (confidence scoring enabled)
📊 Exit Strategy: Partial TP at +100% (sell 30%), Trailing Stop: -20%
🚀 Detection mode: gRPC + WebSocket + Webhook (triple detection)
⚡ Helius gRPC detector enabled (<30ms latency)
```

---

## 📁 Struktura Plików V2

```
src/
├── main.rs          (zaktualizowany - V2 integracja)
├── lib.rs           (zaktualizowany - nowe eksporty)
├── config.rs        (zaktualizowany - nowe pola)
├── trader.rs        (zaktualizowany - nowe metody)
├── detector.rs      (bez zmian)
├── filter.rs        (bez zmian)
├── monitor.rs       (bez zmian - już ma partial TP)
├── database.rs      (bez zmian)
├── notifier.rs      (bez zmian)
├── backtest.rs      (bez zmian)
├── webhook.rs       (bez zmian)
├── geyser.rs        (NOWY - gRPC detection)
├── jito.rs          (NOWY - bundle manager)
├── social.rs        (NOWY - Twitter API)
├── strategy.rs      (NOWY - confidence engine)
└── zerocopy.rs      (NOWY - fast parsing)
```
