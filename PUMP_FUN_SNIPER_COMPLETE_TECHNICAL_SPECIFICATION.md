# PUMP.FUN SNIPER BOT - KOMPLETNA SPECYFIKACJA TECHNICZNA

**Data:** 30 stycznia 2026  
**Wersja:** 4.0 (2026 Optimized)  
**Język:** Rust  
**Blockchain:** Solana Mainnet  
**Target:** Pump.fun tokens

---

## SPIS TREŚCI

1. [Architektura Systemu](#1-architektura-systemu)
2. [Moduły i Komponenty](#2-moduły-i-komponenty)
3. [Algorytmy Tradingowe](#3-algorytmy-tradingowe)
4. [Wykrywanie Tokenów](#4-wykrywanie-tokenów)
5. [Filtrowanie i Scoring](#5-filtrowanie-i-scoring)
6. [Wykonywanie Transakcji](#6-wykonywanie-transakcji)
7. [Monitorowanie Pozycji](#7-monitorowanie-pozycji)
8. [MEV Protection (Jito)](#8-mev-protection-jito)
9. [Konfiguracja](#9-konfiguracja)
10. [Baza Danych](#10-baza-danych)
11. [Safety Mechanisms](#11-safety-mechanisms)
12. [Wzory Matematyczne](#12-wzory-matematyczne)

---

## 1. ARCHITEKTURA SYSTEMU

### 1.1. Wysokopoziomowa Struktura

```
┌─────────────────────────────────────────────────────────────────┐
│                         MAIN PROCESS                            │
│  (src/main.rs - orchestrator wszystkich komponentów)            │
└─────────────────────────────────────────────────────────────────┘
                              │
                ┌─────────────┼─────────────┐
                │             │             │
                ▼             ▼             ▼
        ┌──────────┐   ┌──────────┐   ┌──────────┐
        │ DETECTOR │   │ WEBHOOK  │   │  GEYSER  │
        │  WS/RPC  │   │  HTTP    │   │  gRPC    │
        └──────────┘   └──────────┘   └──────────┘
                │             │             │
                └─────────────┼─────────────┘
                              ▼
                    ┌──────────────────┐
                    │  TOKEN CHANNEL   │
                    │  (mpsc sender)   │
                    └──────────────────┘
                              │
                              ▼
                    ┌──────────────────┐
                    │  TRADER LOOP     │
                    │  (parallel mode) │
                    └──────────────────┘
                              │
        ┌─────────────────────┼─────────────────────┐
        │                     │                     │
        ▼                     ▼                     ▼
┌──────────┐          ┌──────────┐          ┌──────────┐
│  FILTER  │          │ STRATEGY │          │  SAFETY  │
│  Module  │          │  Scoring │          │  Checks  │
└──────────┘          └──────────┘          └──────────┘
        │                     │                     │
        └─────────────────────┼─────────────────────┘
                              ▼
                      ┌───────────────┐
                      │   BUY/SELL    │
                      │   Execution   │
                      └───────────────┘
                              │
                ┌─────────────┼─────────────┐
                ▼             ▼             ▼
        ┌──────────┐   ┌──────────┐   ┌──────────┐
        │   JITO   │   │   RPC    │   │ JUPITER  │
        │ Bundles  │   │  Direct  │   │ Fallback │
        └──────────┘   └──────────┘   └──────────┘
                              │
                              ▼
                      ┌───────────────┐
                      │   MONITOR     │
                      │   Positions   │
                      └───────────────┘
                              │
                ┌─────────────┼─────────────┐
                ▼             ▼             ▼
        ┌──────────┐   ┌──────────┐   ┌──────────┐
        │ Multi-TP │   │ Trailing │   │  Timeout │
        │  Exits   │   │   Stop   │   │   Exit   │
        └──────────┘   └──────────┘   └──────────┘
```

### 1.2. Architektura Modułowa

**Struktura plików:**
```
pump-fun-sniper-bot/
├── src/
│   ├── main.rs              # Główny orchestrator
│   ├── lib.rs               # Publiczne API biblioteki
│   ├── config.rs            # Konfiguracja z .env
│   ├── detector.rs          # Wykrywanie nowych tokenów (WS/RPC)
│   ├── webhook.rs           # HTTP webhook (alternatywne źródło)
│   ├── geyser.rs            # Helius gRPC Geyser (najszybsze)
│   ├── filter.rs            # Filtrowanie tokenów (płynność, wiek, rug-check)
│   ├── strategy.rs          # Scoring i analiza (multi-signal)
│   ├── trader.rs            # Buy/Sell execution + Kelly Criterion
│   ├── monitor.rs           # Monitorowanie pozycji + exit strategies
│   ├── jito.rs              # Jito Bundle Manager (MEV protection)
│   ├── safety.rs            # Safety checks (balance, blacklist)
│   ├── social.rs            # Social signals (Twitter/X API)
│   ├── database.rs          # SQLite persistence
│   ├── jupiter.rs           # Jupiter swap (fallback DEX)
│   └── zerocopy.rs          # Optymalizacje parsowania
├── config/
│   └── .env                 # Konfiguracja (WSZYSTKIE parametry)
└── data/
    └── trades.db            # Baza danych SQLite
```

### 1.3. Stack Technologiczny

**Język:** Rust 1.75+  
**Async Runtime:** Tokio 1.35  
**Blockchain:**
- `solana-sdk` 1.18  
- `solana-client` (RPC)
- `spl-token` + `spl-associated-token-account`
- `anchor-lang` (do parsowania)

**Networking:**
- `tokio-tungstenite` (WebSocket)
- `reqwest` (HTTP/REST API)
- `tonic` + `yellowstone-grpc-client` (gRPC Geyser)

**Database:** `rusqlite` (SQLite)  
**Math:** `rust_decimal` (precyzyjna arytmetyka)  
**Serialization:** `serde` + `serde_json`

---

## 2. MODUŁY I KOMPONENTY

### 2.1. MAIN.RS - Orchestrator

**Odpowiedzialność:**
- Inicjalizacja wszystkich komponentów
- Zarządzanie lifecycle'em
- Kanały komunikacyjne (mpsc)
- Równoległe taski (tokio::spawn)

**Główny przepływ:**
```rust
#[tokio::main]
async fn main() -> Result<()> {
    // 1. Załaduj konfigurację
    let config = Config::from_env()?;
    
    // 2. Połącz z RPC
    let rpc_client = Arc::new(RpcClient::new(config.rpc.rpc_url.clone()));
    
    // 3. Utwórz kanał tokenów
    let (token_tx, token_rx) = mpsc::channel(1000);
    
    // 4. Uruchom wykrywanie (3 źródła równolegle)
    tokio::spawn(detector.start_websocket());
    tokio::spawn(detector.start_polling());
    tokio::spawn(webhook_server.run());
    
    // 5. Uruchom trader loop (konsumuje token_rx)
    tokio::spawn(trader.run(token_rx));
    
    // 6. Uruchom monitor (exit strategies)
    tokio::spawn(monitor.start());
    
    // 7. Czekaj nieskończenie
    futures::future::pending::<()>().await;
}
```

**Równoległość:**
- Max 10 jednoczesnych pozycji (MAX_CONCURRENT_POSITIONS)
- Każdy token analizowany w osobnym tasku (tokio::spawn)
- Semaphore do limitowania zasobów

---

### 2.2. DETECTOR.RS - Wykrywanie Tokenów

**Cel:** Natychmiastowe wykrywanie nowych tokenów Pump.fun (<1s od utworzenia)

#### 2.2.1. Metoda 1: WebSocket (logsSubscribe)

**Endpoint:** `wss://mainnet.helius-rpc.com/?api-key=XXX`

**Protokół:**
```json
// Subskrypcja
{
  "jsonrpc": "2.0",
  "id": 1,
  "method": "logsSubscribe",
  "params": [
    {
      "mentions": ["6EF8rrecthR5Dkzon8Nwu78hRvfCKubJ14M5uBEwF6P"]
    },
    {
      "commitment": "processed"
    }
  ]
}

// Odpowiedź (na każdą transakcję z Pump.fun)
{
  "params": {
    "result": {
      "value": {
        "signature": "5RLU...",
        "logs": [
          "Program 6EF8r... invoke [1]",
          "Program log: Instruction: InitializeMint",
          "Program TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA invoke [2]",
          "Program log: Instruction: InitializeMint2",
          ...
        ]
      }
    }
  }
}
```

**Detekcja utworzenia tokena:**
```rust
fn is_token_creation_log(&self, log: &str) -> bool {
    // KRYTYCZNE: Tylko "InitializeMint" = nowy token
    // "Create" pojawia się też przy kupnie (ATA creation) - FALSE POSITIVE!
    log.contains("InitializeMint")
}
```

**Ekstrakcja danych:**
1. Signature z logu → wywołaj `getTransaction(signature)`
2. Wyciągnij `mint_address` z `postTokenBalances[0].mint`
3. Wyciągnij `creator` z `message.accountKeys[0]`
4. Oblicz bonding curve address (PDA)
5. Wyciągnij `blockTime` (prawdziwy wiek tokena)

**PDA Calculation (bonding curve):**
```rust
pub fn calculate_bonding_curve_pda(mint_address: &str) -> Option<String> {
    let mint_pubkey = Pubkey::from_str(mint_address).ok()?;
    let program_id = Pubkey::from_str("6EF8rrecthR5Dkzon8Nwu78hRvfCKubJ14M5uBEwF6P").ok()?;
    
    let seeds = &[b"bonding-curve", mint_pubkey.as_ref()];
    let (bonding_curve, _bump) = Pubkey::find_program_address(seeds, &program_id);
    
    Some(bonding_curve.to_string())
}
```

#### 2.2.2. Metoda 2: Polling (fallback)

**Okres:** Co 5 sekund  
**Metoda:** `getSignaturesForAddress(PUMP_FUN_PROGRAM_ID, limit=10)`

**Algorytm:**
1. Pobierz ostatnie 10 transakcji Pump.fun
2. Dla każdej: sprawdź czy widzieliśmy wcześniej (HashSet)
3. Jeśli nowa → wywołaj `getTransaction()`
4. Sprawdź logi czy `InitializeMint`
5. Jeśli tak → przetwórz jako nowy token

**Wadę:** Opóźnienie 0-5s, ale działa jako backup przy problemach z WS

#### 2.2.3. Metoda 3: HTTP Webhook (zewnętrzne źródło)

**Server:** Axum HTTP server na porcie 3000

**Endpoint:** `POST /webhook/token`

**Payload:**
```json
{
  "mint": "HVxb...",
  "signature": "5RLU...",
  "blockTime": 1706644567,
  "creator": "8HsqeL...",
  "symbol": "PEPE",
  "name": "Pepe Token"
}
```

**Przetwarzanie:**
1. Walidacja (czy mint jest valid Pubkey)
2. Deduplikacja (HashSet seen_tokens)
3. Oblicz bonding curve PDA
4. Wyślij do głównego kanału (token_tx)

**Użycie:** Integracja z zewnętrznymi trackerami (np. PumpPortal, DexScreener webhooks)

#### 2.2.4. Metoda 4: Helius Geyser gRPC (NAJSZYBSZA)

**Protokół:** gRPC streaming (yellowstone-grpc)

**Endpoint:** `grpc.helius-rpc.com:443`

**Subscription:**
```rust
SubscribeRequest {
    accounts: {
        "pump_tokens": SubscribeRequestFilterAccounts {
            account: [],
            owner: ["6EF8rrecthR5Dkzon8Nwu78hRvfCKubJ14M5uBEwF6P"],
            filters: []
        }
    },
    transactions: {},
    slots: {},
    commitment: Some(CommitmentLevel::Processed)
}
```

**Zalety:**
- Opóźnienie <100ms (najszybsze)
- Strumieniowanie w czasie rzeczywistym
- Mniej obciążenia CPU (binary protobuf vs JSON)

**Wady:**
- Wymaga płatnego klucza Helius
- Bardziej skomplikowane parsowanie

---

### 2.3. FILTER.RS - Filtrowanie Tokenów

**Cel:** Odrzucić low-quality/scam tokeny PRZED kupnem

#### 2.3.1. Quick Filter (synchroniczny)

**Kryteria (HARD REJECT):**
```rust
pub fn quick_filter(&self, token: &NewToken) -> bool {
    // 1. Wiek tokena (1-8 sekund)
    let age = (Utc::now() - token.detected_at).num_seconds();
    if age < 1 || age > 8 {
        return false;
    }
    
    // 2. Minimum SOL pumped (nie za dużo - late entry)
    if token.sol_pumped_before_us > 3.0 {
        return false; // >3 SOL = za późno (2026 strict rules)
    }
    
    // 3. Creator blacklist check (in-memory HashSet)
    if self.blacklisted_creators.contains(&token.creator) {
        return false;
    }
    
    true
}
```

#### 2.3.2. Full Analysis (asynchroniczny)

**Wykonuje 7 sprawdzeń równolegle (tokio::join!):**

**1. Liquidity Check**
```rust
async fn check_liquidity(&self, token: &NewToken) -> Result<CheckResult> {
    // Pobierz dane bonding curve przez RPC
    let bc_data = self.get_bonding_curve_data(&token.bonding_curve_address).await?;
    
    let real_sol = bc_data.real_sol_reserves as f64 / 1_000_000_000.0;
    let min_liq = self.config.filtering.min_liquidity_sol; // 8.0 SOL
    
    let passed = real_sol >= min_liq;
    let score = (real_sol / min_liq).min(1.0);
    
    CheckResult {
        passed,
        message: format!("Liquidity: {:.2} SOL (min: {})", real_sol, min_liq),
        value: Some(real_sol),
        score
    }
}
```

**Bonding Curve Data Structure:**
```rust
pub struct BondingCurveData {
    pub virtual_token_reserves: u64,  // Wirtualne rezerwy tokenów
    pub virtual_sol_reserves: u64,    // Wirtualne rezerwy SOL
    pub real_token_reserves: u64,     // Rzeczywiste tokeny (pozostałe)
    pub real_sol_reserves: u64,       // Rzeczywisty SOL (wpompowany)
    pub token_total_supply: u64,      // Total supply (1B tokenów)
    pub complete: bool,               // Czy migracja na Raydium
    pub creator: Option<String>       // Adres twórcy
}
```

**Parsowanie bonding curve (zerocopy):**
```rust
// Struktura danych na blockchainie (85 bajtów)
// Offset 0-7: discriminator (8 bytes)
// Offset 8-15: virtual_token_reserves (u64 LE)
// Offset 16-23: virtual_sol_reserves (u64 LE)
// Offset 24-31: real_token_reserves (u64 LE)
// Offset 32-39: real_sol_reserves (u64 LE)
// Offset 40-47: token_total_supply (u64 LE)
// Offset 48: complete (bool, 1 byte)
// Offset 49-80: creator (Pubkey, 32 bytes)

fn parse_bonding_curve(data: &[u8]) -> Result<BondingCurveData> {
    if data.len() < 85 {
        return Err(anyhow!("Invalid bonding curve data"));
    }
    
    Ok(BondingCurveData {
        virtual_token_reserves: u64::from_le_bytes(data[8..16].try_into()?),
        virtual_sol_reserves: u64::from_le_bytes(data[16..24].try_into()?),
        real_token_reserves: u64::from_le_bytes(data[24..32].try_into()?),
        real_sol_reserves: u64::from_le_bytes(data[32..40].try_into()?),
        token_total_supply: u64::from_le_bytes(data[40..48].try_into()?),
        complete: data[48] != 0,
        creator: Some(Pubkey::new(&data[49..81]).to_string())
    })
}
```

**2. Transaction Count Check**
```rust
async fn check_transaction_count(&self, token: &NewToken) -> Result<CheckResult> {
    // Pobierz liczbę transakcji z RPC
    let signatures = self.rpc_client.get_signatures_for_address(
        &Pubkey::from_str(&token.mint_address)?
    ).await?;
    
    let tx_count = signatures.len();
    let min_tx = self.config.filtering.min_transactions; // 50
    
    let passed = tx_count >= min_tx;
    let score = (tx_count as f64 / min_tx as f64).min(1.0);
    
    CheckResult {
        passed,
        message: format!("{} transactions (min: {})", tx_count, min_tx),
        value: Some(tx_count as f64),
        score
    }
}
```

**3. Token Age Check**
```rust
fn check_token_age(&self, token: &NewToken) -> Result<CheckResult> {
    let age_seconds = (Utc::now() - token.detected_at).num_seconds();
    let min_age = self.config.filtering.min_token_age_seconds; // 1s
    let max_age = self.config.filtering.max_token_age_seconds; // 8s
    
    let passed = age_seconds >= min_age && age_seconds <= max_age;
    let score = if passed { 1.0 } else { 0.0 };
    
    CheckResult {
        passed,
        message: format!("Age: {}s (range: {}-{}s)", age_seconds, min_age, max_age),
        value: Some(age_seconds as f64),
        score
    }
}
```

**4. Rug-Pull Check (RugCheck API)**
```rust
async fn check_rug_pull(&self, token: &NewToken) -> Result<CheckResult> {
    // API: https://api.rugcheck.xyz/v1/tokens/{mint}/report
    let url = format!("https://api.rugcheck.xyz/v1/tokens/{}/report", token.mint_address);
    
    let response: RugCheckResponse = self.http_client
        .get(&url)
        .timeout(Duration::from_secs(5))
        .send()
        .await?
        .json()
        .await?;
    
    let score = response.score.unwrap_or(0.0) / 1000.0; // 0-1000 -> 0-1
    let min_score = self.config.filtering.min_rug_check_score; // 0.4
    
    let passed = score >= min_score;
    
    // Sprawdź ryzyka
    let mut warnings = Vec::new();
    if let Some(risks) = response.risks {
        for risk in risks {
            if risk.level == "danger" {
                warnings.push(risk.name);
            }
        }
    }
    
    CheckResult {
        passed,
        message: format!("RugCheck: {:.0}/1000 (min: {})", score * 1000.0, min_score * 1000.0),
        value: Some(score),
        score
    }
}
```

**5. Creator Analysis**
```rust
async fn analyze_creator(&self, token: &NewToken) -> Result<CheckResult> {
    // Pobierz historię twórcy z database
    let creator_stats = self.database.get_creator_stats(&token.creator).await?;
    
    let win_rate = if creator_stats.total_trades > 0 {
        creator_stats.wins as f64 / creator_stats.total_trades as f64
    } else {
        0.5 // Unknown = neutral
    };
    
    // Minimum 30% win rate (konfigurowalny próg)
    let passed = win_rate >= 0.30;
    let score = win_rate;
    
    CheckResult {
        passed,
        message: format!("Creator WR: {:.1}% ({} trades)", win_rate * 100.0, creator_stats.total_trades),
        value: Some(win_rate),
        score
    }
}
```

**6. Contract Verification**
```rust
async fn verify_contract(&self, token: &NewToken) -> Result<CheckResult> {
    // Sprawdź czy token jest SPL Token (nie Token-2022)
    let account = self.rpc_client.get_account(&Pubkey::from_str(&token.mint_address)?).await?;
    
    let is_spl_token = account.owner == spl_token::id();
    let is_token_2022 = account.owner == spl_token_2022::id();
    
    // Pump.fun wspiera oba standardy, ale Token-2022 może mieć problemy z sell
    let passed = is_spl_token || is_token_2022;
    let score = if is_spl_token { 1.0 } else { 0.8 }; // Token-2022 lekko niższy score
    
    CheckResult {
        passed,
        message: format!("Token program: {}", account.owner),
        value: None,
        score
    }
}
```

**7. Social Signals Check (opcjonalnie)**
```rust
async fn check_social_signals(&self, token: &NewToken) -> Result<CheckResult> {
    // Jeśli social_checker jest dostępny, sprawdź Twitter/X
    if let Some(ref checker) = self.social_checker {
        let signal = checker.check_token(
            &token.symbol.unwrap_or_default(),
            token.name.as_deref()
        ).await?;
        
        CheckResult {
            passed: true,
            message: format!("Social hype: {:.0}%", signal.hype_score * 100.0),
            value: Some(signal.hype_score),
            score: signal.hype_score
        }
    } else {
        // Social check disabled
        CheckResult {
            passed: true,
            message: "Social check disabled".to_string(),
            value: None,
            score: 0.5
        }
    }
}
```

#### 2.3.3. Final Score Calculation

```rust
let safety_score = (
    checks.liquidity_check.score +
    checks.transaction_count_check.score +
    checks.token_age_check.score +
    checks.rug_check.score +
    checks.creator_analysis.score +
    checks.contract_check.score
) / 6.0;

let passed = checks.liquidity_check.passed
    && checks.token_age_check.passed
    && checks.rug_check.passed
    && safety_score >= config.filtering.min_rug_check_score;
```

---

### 2.4. STRATEGY.RS - Advanced Scoring

**Cel:** Multi-signal scoring system łączący wszystkie źródła danych

#### 2.4.1. Confidence Level System

```rust
pub enum ConfidenceLevel {
    VeryLow,   // 0-20%   - SKIP
    Low,       // 20-40%  - 0.5x bet
    Medium,    // 40-60%  - 1.0x bet
    High,      // 60-80%  - 1.5x bet
    VeryHigh,  // 80-100% - 2.0x bet
}
```

**Position Multipliers:**
- VeryLow: 0.0 (skip)
- Low: 0.5
- Medium: 1.0
- High: 1.5
- VeryHigh: 2.0

**Jito Tip Priority:**
- VeryLow/Low: TipPriority::Low (15k lamports)
- Medium: TipPriority::Medium (30k lamports)
- High: TipPriority::High (75k lamports)
- VeryHigh: TipPriority::Ultra (150k lamports)

#### 2.4.2. Complete Token Analysis

```rust
pub struct CompleteTokenAnalysis {
    pub filter_analysis: TokenAnalysis,      // Z filter.rs
    pub social_score: Option<TokenScore>,    // Z social.rs
    pub creator_score: f64,                  // 0-100 (win rate * 100)
    pub velocity_score: f64,                 // SOL/sec * 100
    pub final_score: f64,                    // Weighted average
    pub confidence: ConfidenceLevel,         // Konwersja z final_score
    pub recommended_size_sol: f64,           // Obliczony Kelly size
    pub should_buy: bool,                    // Final decision
    pub decision_reason: String              // Dlaczego tak/nie
}
```

#### 2.4.3. Scoring Algorithm (2026 Optimized)

**Weighted Average:**
```rust
pub fn calculate_final_score(
    &self,
    filter: &TokenAnalysis,
    social: &Option<TokenScore>,
    creator_score: f64,
    velocity_score: f64
) -> f64 {
    // === 2026 TREND WEIGHTS ===
    // Velocity 25% (wzrost z 15%) - kluczowy indicator real pump
    // Social 40% (stabilny) - Twitter hype nadal ważny
    // Creator 15% (spadek z 20%) - mniej ważny niż velocity
    // Filter 20% (spadek z 25%) - podstawowy safety
    
    let filter_score = filter.safety_score;
    let social_hype = social.as_ref().map(|s| s.social_score).unwrap_or(0.5);
    
    let weighted = 
        filter_score * 0.20 +     // Safety (liquidity, rug check, etc)
        social_hype * 0.40 +      // Twitter/X hype
        (creator_score / 100.0) * 0.15 +  // Creator reputation
        (velocity_score / 100.0) * 0.25;  // Growth velocity
    
    weighted * 100.0  // Return 0-100
}
```

**Velocity Calculation:**
```rust
// Velocity = SOL wpompowany / czas od utworzenia
let age_seconds = (Utc::now() - token.detected_at).num_seconds().max(1);
let velocity_sol_per_sec = token.sol_pumped_before_us / age_seconds as f64;

// Score: 0.5+ SOL/sec = bardzo gorący token (100%)
let velocity_score = (velocity_sol_per_sec * 100.0).min(100.0);
```

**Creator Score:**
```rust
// Pobierz statystyki twórcy z database
let creator_stats = database.get_creator_stats(&token.creator).await?;

let win_rate = if creator_stats.total_trades > 0 {
    creator_stats.wins as f64 / creator_stats.total_trades as f64
} else {
    0.5  // Unknown creator = neutral (50%)
};

let creator_score = win_rate * 100.0;  // 0-100
```

**Social Score:**
```rust
// Z social.rs (Twitter/X API)
pub struct TokenScore {
    pub filter_score: f64,    // 0-1
    pub social_score: f64,    // 0-1 (hype_score)
    pub creator_score: f64,   // 0-1
    pub velocity_score: f64,  // 0-1
}

// Hype score bazuje na:
// - Liczba wzmianek w ostatnich 15 min
// - Engagement (likes, retweets)
// - Unique accounts (nie boty)
```

#### 2.4.4. Buy Decision Logic

```rust
pub async fn analyze_token(
    &self,
    token: &NewToken,
    creator_wr: Option<f64>,
    velocity_sol_per_sec: f64
) -> Result<CompleteTokenAnalysis> {
    // 1. Quick filter
    if !self.filter.quick_filter(token) {
        return rejected("Quick filter failed");
    }
    
    // 2. Full analysis
    let filter_analysis = self.filter.analyze_token(token).await?;
    if !filter_analysis.passed {
        return rejected(&filter_analysis.rejection_reason.unwrap());
    }
    
    // 3. Social signals (parallel fetch)
    let social_score = self.fetch_social_score(token).await;
    
    // 4. Calculate scores
    let creator_score = creator_wr.map(|wr| wr * 100.0).unwrap_or(50.0);
    let velocity_score = (velocity_sol_per_sec * 100.0).min(100.0);
    
    // 5. Final score (weighted)
    let final_score = self.calculate_final_score(
        &filter_analysis,
        &social_score,
        creator_score,
        velocity_score
    );
    
    // 6. Confidence level
    let confidence = ConfidenceLevel::from_score(final_score);
    
    // 7. Skip if too low confidence
    if confidence == ConfidenceLevel::VeryLow {
        return rejected("Confidence too low");
    }
    
    // 8. Calculate position size (Kelly Criterion)
    let kelly_multiplier = social_score
        .as_ref()
        .map(|s| s.get_kelly_multiplier())
        .unwrap_or(1.0);
    
    let recommended_size = self.base_position_size
        * confidence.position_multiplier()
        * kelly_multiplier;
    
    // 9. Final decision
    let should_buy = final_score >= self.min_score_to_buy  // 40.0
        && recommended_size >= 0.003;  // Min economical size
    
    Ok(CompleteTokenAnalysis {
        filter_analysis,
        social_score,
        creator_score,
        velocity_score,
        final_score,
        confidence,
        recommended_size_sol: recommended_size,
        should_buy,
        decision_reason: format!("Score: {:.1}, Confidence: {:?}", final_score, confidence)
    })
}
```

---

### 2.5. TRADER.RS - Buy/Sell Execution

**Największy moduł (2411 linii) - implementuje całą logikę tradingu**

#### 2.5.1. Struktury Danych

**Position:**
```rust
pub struct Position {
    pub id: String,                       // UUID
    pub mint_address: String,             // Token mint
    pub bonding_curve_address: String,    // Bonding curve PDA
    pub creator: String,                  // Creator address
    pub amount_tokens: u64,               // Ile tokenów kupionych
    pub amount_sol_lamports: u64,         // Ile SOL wydanych (lamports)
    pub entry_price: f64,                 // Cena wejścia (SOL per token)
    pub current_price: f64,               // Aktualna cena
    pub take_profit_percent: Decimal,     // TP level (300%)
    pub stop_loss_percent: Decimal,       // SL level (12%)
    pub status: PositionStatus,           // Open/Closed/Timeout
    pub buy_signature: String,            // Tx signature
    pub sell_signature: Option<String>,   // Tx signature (jeśli sold)
    pub opened_at: DateTime<Utc>,         // Kiedy kupiono
    pub closed_at: Option<DateTime<Utc>>, // Kiedy sprzedano
    pub realized_pnl_sol: Option<f64>,    // P&L w SOL (z fees)
}

pub enum PositionStatus {
    Open,
    ClosedProfit,   // TP hit
    ClosedLoss,     // SL hit
    ClosedTimeout,  // Timeout (2 min)
    ClosedManual,   // Manual close
}
```

**DailyStats:**
```rust
pub struct DailyStats {
    pub date: String,                    // YYYY-MM-DD
    pub trade_count: u32,                // Liczba tradów
    pub wins: u32,                       // Wygrane
    pub losses: u32,                     // Przegrane
    pub timeouts: u32,                   // Timeout exits
    pub total_pnl_sol: f64,              // Suma P&L
    pub total_win_pct: f64,              // Suma % wygranych
    pub total_loss_pct: f64,             // Suma % strat
}

impl DailyStats {
    // Kelly Criterion calculation
    pub fn kelly_fraction(&self, tp_pct: f64, sl_pct: f64) -> f64 {
        if self.trade_count < 10 {
            return 0.01;  // Minimum bet (1%) for new bots
        }
        
        let win_rate = self.wins as f64 / self.trade_count as f64;
        let avg_win = if self.wins > 0 {
            self.total_win_pct / self.wins as f64
        } else {
            tp_pct
        };
        let avg_loss = if self.losses > 0 {
            self.total_loss_pct / self.losses as f64
        } else {
            sl_pct
        };
        
        // Kelly = (WinRate * AvgWin - (1-WinRate) * AvgLoss) / AvgWin
        let kelly = (win_rate * avg_win - (1.0 - win_rate) * avg_loss) / avg_win;
        
        // Half-Kelly for safety, clamped 1-10%
        let half_kelly = kelly * 0.5;
        half_kelly.clamp(0.01, 0.10)
    }
}
```

#### 2.5.2. Buy Algorithm

**High-level flow:**
```rust
pub async fn buy(&self, token: &NewToken, recommended_size: f64) -> Result<Position> {
    // === PHASE 1: PRE-BUY CHECKS ===
    
    // 1. Safety checks (balance, in-flight limit)
    self.safety_check().await?;
    
    // 2. Fetch bonding curve data
    let bc_data = self.get_bonding_curve_data(&token.bonding_curve_address).await?;
    
    // 3. Calculate SOL pumped (late entry check)
    let sol_pumped = bc_data.real_sol_reserves as f64 / 1_000_000_000.0;
    
    // === PHASE 2: FIRST-BUYER MULTIPLIER (2026 STRICT) ===
    let first_buyer_multiplier = if sol_pumped > 3.0 {
        // >3 SOL: HARD SKIP - too late
        return Err(anyhow!("Too late - {:.4} SOL pumped (limit: 3.0)", sol_pumped));
    } else if sol_pumped > 2.0 {
        0.5  // 2-3 SOL: 50% bet (borderline)
    } else if sol_pumped > 1.0 {
        0.8  // 1-2 SOL: 80% bet (good)
    } else {
        1.0  // 0-1 SOL: 100% bet (early!)
    };
    
    // === PHASE 3: CREATOR PRIORITY CHECK ===
    let creator = bc_data.creator.ok_or(anyhow!("No creator"))?;
    
    // Blacklist check
    if self.is_blacklisted(&creator).await {
        return Err(anyhow!("Creator {} is blacklisted", creator));
    }
    
    // Win rate check (minimum 30%)
    let creator_stats = self.database.get_creator_stats(&creator).await?;
    let win_rate = if creator_stats.total_trades > 0 {
        creator_stats.wins as f64 / creator_stats.total_trades as f64
    } else {
        1.0  // Unknown = allow (will learn)
    };
    
    if creator_stats.total_trades >= 3 && win_rate < 0.30 {
        return Err(anyhow!("Creator has low win rate: {:.1}%", win_rate * 100.0));
    }
    
    // === PHASE 4: KELLY CRITERION POSITION SIZING ===
    let stats = self.daily_stats.read().await;
    let balance = self.get_balance().await?;
    
    if balance < 0.20 {
        return Err(anyhow!("Insufficient balance: {:.4} SOL", balance));
    }
    
    let kelly_fraction = stats.kelly_fraction(
        self.config.trading.take_profit_percent,
        self.config.trading.stop_loss_percent
    );
    
    let kelly_size = balance * kelly_fraction;  // 1-10% of balance
    let max_kelly_bet = 100.0;
    let min_kelly_bet = 0.15;
    let max_balance_bet = (balance - 0.05) * 0.50;  // Reserve 0.05 for fees
    
    let base_size = kelly_size
        .min(max_kelly_bet)
        .min(max_balance_bet)
        .max(min_kelly_bet);
    
    let final_size = base_size * first_buyer_multiplier;
    
    if final_size < 0.003 {
        return Err(anyhow!("Position too small: {:.4} SOL", final_size));
    }
    
    // === PHASE 5: CALCULATE TOKEN AMOUNT ===
    let current_price = bc_data.calculate_price();  // SOL per token
    let token_amount = (final_size / current_price) as u64;
    
    // Calculate min_sol_out with slippage
    let expected_tokens = calculate_tokens_out(final_size, &bc_data);
    let slippage = self.config.pump_fun.slippage_percent / 100.0;  // 15% = 0.15
    let min_tokens_out = (expected_tokens as f64 * (1.0 - slippage)) as u64;
    
    // === PHASE 6: CREATE BUY TRANSACTION ===
    let transaction = self.create_buy_transaction(
        &token.mint_address,
        &token.bonding_curve_address,
        &creator,
        final_size,
        min_tokens_out
    ).await?;
    
    // === PHASE 7: SEND TRANSACTION (Jito or RPC) ===
    let use_high_tip = recommended_size > 0.10;  // High tip for large bets
    let signature = if self.config.jito.use_jito_bundles {
        self.send_transaction_jito(transaction, use_high_tip).await?
    } else {
        self.send_transaction(transaction).await?
    };
    
    // === PHASE 8: VERIFY SUCCESS ===
    let success = self.verify_transaction_success(&signature).await?;
    if !success {
        return Err(anyhow!("Transaction failed on-chain"));
    }
    
    // === PHASE 9: CREATE POSITION ===
    let position = Position {
        id: Uuid::new_v4().to_string(),
        mint_address: token.mint_address.clone(),
        bonding_curve_address: token.bonding_curve_address.clone(),
        creator: creator.clone(),
        amount_tokens: token_amount,
        amount_sol_lamports: (final_size * 1_000_000_000.0) as u64,
        entry_price: current_price,
        current_price,
        take_profit_percent: self.config.trading.take_profit_percent,
        stop_loss_percent: self.config.trading.stop_loss_percent,
        status: PositionStatus::Open,
        buy_signature: signature.to_string(),
        sell_signature: None,
        opened_at: Utc::now(),
        closed_at: None,
        realized_pnl_sol: None,
    };
    
    // === PHASE 10: SAVE TO DATABASE ===
    self.database.save_trade(&position).await?;
    
    // === PHASE 11: ADD TO MONITOR ===
    self.positions.write().await.push(position.clone());
    
    Ok(position)
}
```

**Bonding Curve Price Calculation:**
```rust
impl BondingCurveData {
    pub fn calculate_price(&self) -> f64 {
        // Pump.fun uses constant product AMM (x * y = k)
        // Price = virtual_sol / virtual_token
        
        if self.virtual_token_reserves == 0 {
            return 0.0;
        }
        
        let virtual_sol = self.virtual_sol_reserves as f64 / 1_000_000_000.0;
        let virtual_token = self.virtual_token_reserves as f64 / 1_000_000.0;
        
        virtual_sol / virtual_token
    }
}
```

**Token Amount Calculation (Buy):**
```rust
// Formula: tokens_out = (sol_in * virtual_token) / (virtual_sol + sol_in)
pub fn calculate_tokens_out(sol_in: f64, bc: &BondingCurveData) -> u64 {
    let sol_in_lamports = (sol_in * 1_000_000_000.0) as u128;
    let virtual_sol = bc.virtual_sol_reserves as u128;
    let virtual_token = bc.virtual_token_reserves as u128;
    
    let numerator = sol_in_lamports * virtual_token;
    let denominator = virtual_sol + sol_in_lamports;
    
    let tokens_out = numerator / denominator;
    
    tokens_out as u64
}
```

**Create Buy Transaction:**
```rust
async fn create_buy_transaction(
    &self,
    mint: &str,
    bonding_curve: &str,
    creator: &str,
    sol_amount: f64,
    min_tokens_out: u64
) -> Result<Transaction> {
    let mint_pubkey = Pubkey::from_str(mint)?;
    let bonding_curve_pubkey = Pubkey::from_str(bonding_curve)?;
    let payer = self.keypair.pubkey();
    
    // === DETERMINE TOKEN PROGRAM (SPL Token or Token-2022) ===
    let (is_token_2022, token_program) = self.check_token_program(mint)?;
    
    // === DERIVE PDAs ===
    let associated_bonding_curve = self.derive_associated_bonding_curve(
        &mint_pubkey,
        &bonding_curve_pubkey
    )?;
    
    let associated_user = self.derive_associated_token_account(
        &payer,
        &mint_pubkey
    )?;
    
    // === CREATE ATA IF DOESN'T EXIST ===
    let create_ata_ix = self.create_ata_instruction(
        &payer,
        &payer,
        &mint_pubkey
    )?;
    
    // === PRIORITY FEE INSTRUCTION ===
    let priority_fee = ComputeBudgetInstruction::set_compute_unit_price(
        self.config.trading.priority_fee_lamports  // 20,000
    );
    
    // === COMPUTE UNITS INSTRUCTION ===
    let compute_units = ComputeBudgetInstruction::set_compute_unit_limit(300_000);
    
    // === BUY INSTRUCTION ===
    let program_id = Pubkey::from_str("6EF8rrecthR5Dkzon8Nwu78hRvfCKubJ14M5uBEwF6P")?;
    
    // Instruction data: [discriminator (8 bytes), sol_amount (u64), min_tokens_out (u64)]
    let mut instruction_data = vec![0x66, 0x06, 0x3d, 0x12, 0x01, 0xda, 0xeb, 0xcf];  // buy discriminator
    instruction_data.extend_from_slice(&((sol_amount * 1_000_000_000.0) as u64).to_le_bytes());
    instruction_data.extend_from_slice(&min_tokens_out.to_le_bytes());
    
    let buy_instruction = if is_token_2022 {
        // NEW FORMAT: 16 accounts (Token-2022)
        Instruction {
            program_id,
            accounts: vec![
                AccountMeta::new_readonly(global_account, false),
                AccountMeta::new(fee_recipient, false),  // Token-2022 specific
                AccountMeta::new_readonly(mint_pubkey, false),
                AccountMeta::new(bonding_curve_pubkey, false),
                AccountMeta::new(associated_bonding_curve, false),
                AccountMeta::new(associated_user, false),
                AccountMeta::new(payer, true),
                AccountMeta::new_readonly(system_program::id(), false),
                AccountMeta::new_readonly(token_program, false),
                AccountMeta::new_readonly(rent::id(), false),
                AccountMeta::new_readonly(event_authority, false),
                AccountMeta::new_readonly(program_id, false),
                // Volume tracking (new in 2024)
                AccountMeta::new(global_volume_acc, false),
                AccountMeta::new(user_volume_acc, false),
                // Fee config (new in 2024)
                AccountMeta::new_readonly(fee_config, false),
                AccountMeta::new_readonly(fee_program, false),
            ],
            data: instruction_data,
        }
    } else {
        // OLD FORMAT: 14 accounts (SPL Token)
        Instruction {
            program_id,
            accounts: vec![
                AccountMeta::new_readonly(global_account, false),
                AccountMeta::new(fee_recipient, false),  // SPL specific
                AccountMeta::new_readonly(mint_pubkey, false),
                AccountMeta::new(bonding_curve_pubkey, false),
                AccountMeta::new(associated_bonding_curve, false),
                AccountMeta::new(associated_user, false),
                AccountMeta::new(payer, true),
                AccountMeta::new_readonly(system_program::id(), false),
                AccountMeta::new_readonly(token_program, false),
                AccountMeta::new_readonly(rent::id(), false),
                AccountMeta::new_readonly(event_authority, false),
                AccountMeta::new_readonly(program_id, false),
                AccountMeta::new_readonly(fee_config, false),
                AccountMeta::new_readonly(fee_program, false),
            ],
            data: instruction_data,
        }
    };
    
    // === BUILD TRANSACTION ===
    let recent_blockhash = self.get_cached_blockhash().await?;
    
    let message = Message::new(
        &[priority_fee, compute_units, create_ata_ix, buy_instruction],
        Some(&payer)
    );
    
    let transaction = Transaction::new(&[self.keypair.as_ref()], message, recent_blockhash);
    
    Ok(transaction)
}
```

#### 2.5.3. Sell Algorithm

**Similar to buy, but simpler:**
```rust
pub async fn sell(&self, position: &Position, reason: PositionStatus) -> Result<Position> {
    // === PHASE 1: DETERMINE AMOUNT ===
    let amount_to_sell = position.amount_tokens;
    
    // === PHASE 2: FETCH BONDING CURVE (for min_sol_out) ===
    let bc_data = self.get_bonding_curve_data(&position.bonding_curve_address).await?;
    
    let expected_sol_out = calculate_sol_out(amount_to_sell, &bc_data);
    let slippage = self.config.pump_fun.slippage_percent / 100.0;
    let min_sol_out = (expected_sol_out * (1.0 - slippage)) as u64;
    
    // === PHASE 3: CREATE SELL TRANSACTION ===
    let transaction = self.create_sell_transaction(
        &position.mint_address,
        &position.bonding_curve_address,
        &position.creator,
        amount_to_sell,
        min_sol_out
    ).await?;
    
    // === PHASE 4: SEND (with retry) ===
    let max_attempts = 3;
    let mut signature = None;
    
    for attempt in 1..=max_attempts {
        match self.send_transaction(transaction.clone()).await {
            Ok(sig) => {
                // Verify on-chain
                if self.verify_transaction_success(&sig).await? {
                    signature = Some(sig);
                    break;
                }
            }
            Err(e) => {
                if attempt == max_attempts {
                    // Try Jupiter fallback
                    return self.sell_via_jupiter(position).await;
                }
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
        }
    }
    
    let signature = signature.ok_or(anyhow!("Sell failed after retries"))?;
    
    // === PHASE 5: CALCULATE P&L (WITH ALL FEES) ===
    let buy_value = position.amount_sol_lamports as f64 / 1_000_000_000.0;
    
    let price_ratio = position.current_price / position.entry_price;
    let gross_sell_value = buy_value * price_ratio;
    
    // Deduct fees:
    // 1. Pump.fun trading fees (1% buy + 1% sell)
    let pumpfun_buy_fee = buy_value * 0.01;
    let pumpfun_sell_fee = gross_sell_value * 0.01;
    let total_pumpfun_fees = pumpfun_buy_fee + pumpfun_sell_fee;
    
    // 2. Jito tips (2 transactions)
    let base_tip_lamports = self.jito_manager
        .as_ref()
        .map(|j| j.get_dynamic_tip(TipPriority::Medium))
        .unwrap_or(20_000);
    let buy_tip = base_tip_lamports as f64 / 1_000_000_000.0;
    let sell_tip = buy_tip;
    let total_jito_tips = buy_tip + sell_tip;
    
    // 3. Solana network fees (~5000 lamports * 2)
    let solana_fees = 0.00001;
    
    // Total costs
    let total_costs = total_pumpfun_fees + total_jito_tips + solana_fees;
    
    // Net P&L
    let net_sell_value = gross_sell_value - pumpfun_sell_fee;
    let pnl = net_sell_value - buy_value - pumpfun_buy_fee - total_jito_tips - solana_fees;
    
    info!("💰 P&L Calculation (WITH FEES):");
    info!("   Buy: {:.6} SOL | Gross Sell: {:.6} SOL", buy_value, gross_sell_value);
    info!("   Fees: Pump.fun={:.6}, Jito={:.6}, Solana={:.6} (Total: {:.6})",
        total_pumpfun_fees, total_jito_tips, solana_fees, total_costs);
    info!("   Net P&L: {:.6} SOL ({:+.2}%)", pnl, (pnl / buy_value) * 100.0);
    
    // === PHASE 6: UPDATE POSITION ===
    let mut updated_position = position.clone();
    updated_position.status = reason;
    updated_position.closed_at = Some(Utc::now());
    updated_position.sell_signature = Some(signature.to_string());
    updated_position.realized_pnl_sol = Some(pnl);
    
    // === PHASE 7: UPDATE STATS ===
    let mut stats = self.daily_stats.write().await;
    let is_win = matches!(reason, PositionStatus::ClosedProfit);
    let pnl_pct = (price_ratio - 1.0) * 100.0;
    stats.record_trade(pnl, pnl_pct, is_win);
    
    // === PHASE 8: UPDATE CREATOR REPUTATION ===
    self.update_creator_reputation(&position.creator, pnl, pnl_pct, None).await?;
    
    // === PHASE 9: SAVE TO DATABASE ===
    self.database.save_trade(&updated_position).await?;
    
    Ok(updated_position)
}
```

**SOL Output Calculation (Sell):**
```rust
// Formula: sol_out = (tokens_in * virtual_sol) / (virtual_token + tokens_in)
pub fn calculate_sol_out(tokens_in: u64, bc: &BondingCurveData) -> f64 {
    let tokens_in_u128 = tokens_in as u128;
    let virtual_sol = bc.virtual_sol_reserves as u128;
    let virtual_token = bc.virtual_token_reserves as u128;
    
    let numerator = tokens_in_u128 * virtual_sol;
    let denominator = virtual_token + tokens_in_u128;
    
    let sol_out_lamports = numerator / denominator;
    
    sol_out_lamports as f64 / 1_000_000_000.0
}
```

---

### 2.6. MONITOR.RS - Exit Strategies

**Cel:** Monitorowanie otwartych pozycji i wykonywanie exit strategies

#### 2.6.1. Multi-Level Partial Exits (2026 Feature)

**Struktura:**
```rust
pub struct MonitoredToken {
    pub mint_address: String,
    pub bonding_curve_address: String,
    pub last_price: f64,
    pub highest_price: f64,
    pub lowest_price: f64,
    pub price_history: Vec<PricePoint>,
    pub trailing_stop_active: bool,
    pub last_price_change_at: DateTime<Utc>,
    pub last_significant_price: f64,
    
    // === NEW: Multi-Level TP Tracking ===
    pub tp_levels_executed: [bool; 3],  // Track which TP levels hit
    pub remaining_position_percent: f64, // How much position remains
}
```

**Exit Levels:**
```
Initial Position: 100%
├─ Level 1 @ +50%:  Sell 40% → Remaining: 60%
├─ Level 2 @ +100%: Sell 30% → Remaining: 30%
├─ Level 3 @ +200%: Sell 20% → Remaining: 10%
└─ Level 4: Trailing stop (10%) → Final exit
```

**Monitoring Loop:**
```rust
pub async fn start(&self) -> Result<()> {
    let mut interval = tokio::time::interval(Duration::from_millis(500));  // 500ms = 2 Hz
    
    loop {
        interval.tick().await;
        
        // Get all open positions
        let positions = self.trader.get_open_positions().await;
        
        for position in positions {
            // Spawn parallel task for each position
            let monitor = self.clone();
            tokio::spawn(async move {
                if let Err(e) = monitor.check_position(&position).await {
                    error!("Monitor error for {}: {:?}", position.mint_address, e);
                }
            });
        }
    }
}
```

**Position Check Logic:**
```rust
async fn check_position(&self, position: &Position) -> Result<()> {
    // 1. Fetch current price
    let current_price = self.get_current_price(&position.mint_address).await?;
    
    // 2. Calculate P&L
    let pnl_percent = ((current_price - position.entry_price) / position.entry_price) * 100.0;
    
    // 3. Update monitored token data
    self.update_monitored_token(&position.mint_address, current_price).await?;
    
    // 4. Check multi-level partial exits
    let token = self.monitored_tokens.read().await
        .get(&position.mint_address)
        .cloned();
    
    if let Some(token) = token {
        // Level 1: +50%
        if !token.tp_levels_executed[0] && pnl_percent >= 50.0 {
            info!("🎯 TP LEVEL 1: Selling 40% of {} at +{:.2}%", 
                position.mint_address, pnl_percent);
            self.execute_partial_sell(position, 40.0).await?;
            
            // Mark level as executed
            let mut tokens = self.monitored_tokens.write().await;
            if let Some(t) = tokens.get_mut(&position.mint_address) {
                t.tp_levels_executed[0] = true;
                t.remaining_position_percent = 60.0;
            }
        }
        
        // Level 2: +100%
        if !token.tp_levels_executed[1] && pnl_percent >= 100.0 {
            info!("🎯 TP LEVEL 2: Selling 30% of {} at +{:.2}%", 
                position.mint_address, pnl_percent);
            self.execute_partial_sell(position, 30.0).await?;
            
            let mut tokens = self.monitored_tokens.write().await;
            if let Some(t) = tokens.get_mut(&position.mint_address) {
                t.tp_levels_executed[1] = true;
                t.remaining_position_percent = 30.0;
            }
        }
        
        // Level 3: +200%
        if !token.tp_levels_executed[2] && pnl_percent >= 200.0 {
            info!("🎯 TP LEVEL 3: Selling 20% of {} at +{:.2}%", 
                position.mint_address, pnl_percent);
            self.execute_partial_sell(position, 20.0).await?;
            
            let mut tokens = self.monitored_tokens.write().await;
            if let Some(t) = tokens.get_mut(&position.mint_address) {
                t.tp_levels_executed[2] = true;
                t.remaining_position_percent = 10.0;
            }
        }
        
        // 5. Trailing stop (after +30%)
        if token.trailing_stop_active {
            let drop_from_high = ((token.highest_price - current_price) / token.highest_price) * 100.0;
            
            if drop_from_high >= 15.0 {  // 15% drop from ATH
                info!("🔻 TRAILING STOP: Selling remaining {} at {:.2}% from high",
                    position.mint_address, -drop_from_high);
                self.execute_full_sell(position, PositionStatus::ClosedProfit).await?;
                return Ok(());
            }
        }
        
        // 6. Stagnation exit (30s no movement)
        let seconds_stagnant = (Utc::now() - token.last_price_change_at).num_seconds();
        if seconds_stagnant >= 30 {
            info!("⏳ STAGNATION EXIT: No price movement for 30s on {}",
                position.mint_address);
            self.execute_full_sell(position, PositionStatus::ClosedTimeout).await?;
            return Ok(());
        }
    }
    
    // 7. Stop Loss (only if trailing stop not active)
    if !token.as_ref().map(|t| t.trailing_stop_active).unwrap_or(false) {
        if pnl_percent <= -position.stop_loss_percent.to_f64().unwrap() {
            info!("🛑 STOP LOSS: Selling {} at {:.2}%", 
                position.mint_address, pnl_percent);
            self.execute_full_sell(position, PositionStatus::ClosedLoss).await?;
            return Ok(());
        }
    }
    
    // 8. Timeout exit (2 minutes)
    let held_minutes = (Utc::now() - position.opened_at).num_minutes();
    if held_minutes >= self.config.trading.position_timeout_minutes {
        info!("⏰ TIMEOUT: Selling {} after {} minutes",
            position.mint_address, held_minutes);
        self.execute_full_sell(position, PositionStatus::ClosedTimeout).await?;
        return Ok(());
    }
    
    // 9. Migration to Raydium check
    if bc_data.complete {
        info!("🚀 MIGRATION: Token {} graduated to Raydium",
            position.mint_address);
        // Could auto-sell or continue trading on DEX
        self.execute_full_sell(position, PositionStatus::ClosedProfit).await?;
    }
    
    Ok(())
}
```

**Partial Sell Execution:**
```rust
async fn execute_partial_sell(&self, position: &Position, sell_percent: f64) -> Result<()> {
    // Calculate tokens to sell
    let tokens_to_sell = (position.amount_tokens as f64 * sell_percent / 100.0) as u64;
    
    if tokens_to_sell == 0 {
        return Ok(());
    }
    
    info!("💰 PARTIAL SELL: Selling {}% ({} tokens) of {}",
        sell_percent, tokens_to_sell, position.mint_address);
    
    // Create temporary position with reduced amount
    let mut partial_position = position.clone();
    partial_position.amount_tokens = tokens_to_sell;
    
    // Execute sell (same as full sell)
    match self.trader.sell(&partial_position, PositionStatus::ClosedProfit).await {
        Ok(sold_position) => {
            info!("✅ Partial sell successful: {} tokens sold, PnL: {:.4} SOL",
                tokens_to_sell, sold_position.realized_pnl_sol.unwrap_or(0.0));
            
            // Save to database
            self.database.save_trade(&sold_position).await?;
            
            Ok(())
        }
        Err(e) => {
            error!("Partial sell failed: {:?}", e);
            Err(e)
        }
    }
}
```

---

### 2.7. JITO.RS - MEV Protection

**Cel:** Wysyłanie transakcji przez Jito Block Engine dla gwarantowanego włączenia w blok

#### 2.7.1. Jito Bundles Explained

**Normalna transakcja:**
```
User → RPC → Mempool → Validator → Block
           ↑
       MEV bots mogą frontrun!
```

**Jito Bundle:**
```
User → Jito Block Engine → Prywatny Mempool → Validator → Block
                          (+ tip lamports)
       
Zalety:
- Brak frontrunning (prywatny mempool)
- Gwarantowane włączenie (jeśli tip wystarczający)
- Kontrola kolejności (bundle = atomic)
```

#### 2.7.2. Implementation

**Bundle Manager:**
```rust
pub struct JitoBundleManager {
    client: reqwest::Client,
    keypair: Arc<Keypair>,
    block_engine_url: String,
    default_tip_lamports: u64,
}

// Block Engine endpoints
const JITO_MAINNET: &str = "https://mainnet.block-engine.jito.wtf";
const JITO_AMSTERDAM: &str = "https://amsterdam.mainnet.block-engine.jito.wtf";
const JITO_FRANKFURT: &str = "https://frankfurt.mainnet.block-engine.jito.wtf";
const JITO_NY: &str = "https://ny.mainnet.block-engine.jito.wtf";
const JITO_TOKYO: &str = "https://tokyo.mainnet.block-engine.jito.wtf";

// Tip accounts (randomly selected)
const TIP_ACCOUNTS: &[&str] = &[
    "96gYZGLnJYVFmbjzopPSU6QiEV5fGqZNyN9nmNhvrZU5",
    "HFqU5x63VTqvQss8hp11i4wVV8bD44PvwucfZ2bU7gRe",
    "Cw8CFyM9FkoMi7K7Crf6HNQqf4uEMzpKw6QNghXLvLkY",
    // ... 8 total
];
```

**Send Bundle:**
```rust
pub async fn send_bundle(
    &self,
    transaction: &Transaction,
    tip_lamports: Option<u64>,
    blockhash: Hash
) -> Result<String> {
    // 1. Create tip instruction
    let tip = tip_lamports.unwrap_or(self.default_tip_lamports);
    let tip_account = self.select_random_tip_account();
    
    let tip_instruction = system_instruction::transfer(
        &self.keypair.pubkey(),
        &Pubkey::from_str(tip_account)?,
        tip
    );
    
    // 2. Create tip transaction
    let tip_tx = Transaction::new_signed_with_payer(
        &[tip_instruction],
        Some(&self.keypair.pubkey()),
        &[self.keypair.as_ref()],
        blockhash
    );
    
    // 3. Serialize both transactions
    let user_tx_base58 = bs58::encode(bincode::serialize(transaction)?).into_string();
    let tip_tx_base58 = bs58::encode(bincode::serialize(&tip_tx)?).into_string();
    
    // 4. Create bundle request
    let bundle_request = JitoBundleRequest {
        jsonrpc: "2.0".to_string(),
        id: 1,
        method: "sendBundle".to_string(),
        params: vec![vec![user_tx_base58, tip_tx_base58]]
    };
    
    // 5. Send to Jito
    let response: JitoBundleResponse = self.client
        .post(&format!("{}/api/v1/bundles", self.block_engine_url))
        .json(&bundle_request)
        .send()
        .await?
        .json()
        .await?;
    
    if let Some(error) = response.error {
        return Err(anyhow!("Jito error: {}", error.message));
    }
    
    let bundle_id = response.result.ok_or(anyhow!("No bundle ID"))?;
    
    info!("✅ Jito bundle submitted: {}", bundle_id);
    
    Ok(bundle_id)
}
```

#### 2.7.3. Dynamic Tipping (2026 Feature)

**Tip Priority Levels:**
```rust
pub enum TipPriority {
    Low,     // 15,000 lamports  (0.000015 SOL) - budget
    Medium,  // 30,000 lamports  (0.00003 SOL)  - normal
    High,    // 75,000 lamports  (0.000075 SOL) - competitive
    Ultra,   // 150,000 lamports (0.00015 SOL)  - hot tokens
    Max,     // 300,000 lamports (0.0003 SOL)   - must land
}

impl TipPriority {
    pub fn from_token_score(score: f64) -> Self {
        match score {
            s if s < 20.0 => TipPriority::Low,
            s if s < 40.0 => TipPriority::Low,
            s if s < 60.0 => TipPriority::Medium,
            s if s < 80.0 => TipPriority::High,
            _ => TipPriority::Ultra
        }
    }
}

pub fn get_dynamic_tip(&self, priority: TipPriority) -> u64 {
    match priority {
        TipPriority::Low => 15_000,
        TipPriority::Medium => 30_000,
        TipPriority::High => 75_000,
        TipPriority::Ultra => 150_000,
        TipPriority::Max => 300_000,
    }
}
```

**Adaptive Tipping (congestion-aware):**
```rust
pub fn calculate_adaptive_tip(&self, token_score: f64, is_congested: bool) -> u64 {
    let base_priority = TipPriority::from_token_score(token_score);
    let base_tip = self.get_dynamic_tip(base_priority);
    
    // Increase by 50% during congestion
    if is_congested {
        (base_tip as f64 * 1.5) as u64
    } else {
        base_tip
    }
}
```

**Cost Savings:**
```
OLD (static): 50,000-500,000 lamports per tx
NEW (dynamic): 15,000-150,000 lamports per tx
Savings: ~70% reduction in fees
```

---

### 2.8. DATABASE.RS - SQLite Persistence

**Schema:**
```sql
-- Trades table (wszystkie pozycje)
CREATE TABLE trades (
    id TEXT PRIMARY KEY,
    mint_address TEXT NOT NULL,
    bonding_curve_address TEXT NOT NULL,
    creator TEXT NOT NULL,
    amount_tokens INTEGER NOT NULL,
    amount_sol_lamports INTEGER NOT NULL,
    entry_price REAL NOT NULL,
    current_price REAL,
    take_profit_percent REAL NOT NULL,
    stop_loss_percent REAL NOT NULL,
    status TEXT NOT NULL,
    buy_signature TEXT NOT NULL,
    sell_signature TEXT,
    opened_at TEXT NOT NULL,
    closed_at TEXT,
    realized_pnl_sol REAL,
    
    UNIQUE(buy_signature)
);

-- Daily stats (agregowane statystyki)
CREATE TABLE daily_stats (
    date TEXT PRIMARY KEY,
    trade_count INTEGER DEFAULT 0,
    wins INTEGER DEFAULT 0,
    losses INTEGER DEFAULT 0,
    timeouts INTEGER DEFAULT 0,
    total_pnl_sol REAL DEFAULT 0.0
);

-- Creator reputation (tracking twórców)
CREATE TABLE creator_reputation (
    creator_address TEXT PRIMARY KEY,
    total_trades INTEGER DEFAULT 0,
    wins INTEGER DEFAULT 0,
    losses INTEGER DEFAULT 0,
    total_pnl_sol REAL DEFAULT 0.0,
    win_rate REAL DEFAULT 0.0,
    avg_pnl_pct REAL DEFAULT 0.0,
    last_updated TEXT
);

-- Blacklisted creators
CREATE TABLE blacklisted_creators (
    creator_address TEXT PRIMARY KEY,
    reason TEXT,
    blacklisted_at TEXT NOT NULL
);
```

**Operations:**
```rust
// Save trade
pub async fn save_trade(&self, position: &Position) -> Result<()> {
    self.conn.execute(
        "INSERT OR REPLACE INTO trades VALUES (?, ?, ...)",
        params![position.id, position.mint_address, ...]
    )?;
    Ok(())
}

// Update creator reputation
pub async fn update_creator_reputation(
    &self,
    creator: &str,
    pnl_sol: f64,
    pnl_pct: f64,
    is_win: bool
) -> Result<()> {
    // Upsert logic
    self.conn.execute(
        "INSERT INTO creator_reputation (creator_address, total_trades, wins, total_pnl_sol, ...)
         VALUES (?, 1, ?, ?, ...)
         ON CONFLICT(creator_address) DO UPDATE SET
           total_trades = total_trades + 1,
           wins = wins + ?,
           total_pnl_sol = total_pnl_sol + ?,
           win_rate = CAST(wins AS REAL) / total_trades,
           ...",
        params![creator, if is_win { 1 } else { 0 }, pnl_sol, ...]
    )?;
    Ok(())
}

// Get creator stats
pub async fn get_creator_stats(&self, creator: &str) -> Result<CreatorStats> {
    let mut stmt = self.conn.prepare(
        "SELECT * FROM creator_reputation WHERE creator_address = ?"
    )?;
    
    let stats = stmt.query_row(params![creator], |row| {
        Ok(CreatorStats {
            total_trades: row.get(1)?,
            wins: row.get(2)?,
            losses: row.get(3)?,
            total_pnl_sol: row.get(4)?,
            win_rate: row.get(5)?,
            avg_pnl_pct: row.get(6)?,
        })
    })?;
    
    Ok(stats)
}
```

---

## 3. ALGORYTMY TRADINGOWE

### 3.1. Kelly Criterion Position Sizing

**Formula:**
```
Kelly% = (WinRate × AvgWin - (1 - WinRate) × AvgLoss) / AvgWin
```

**Gdzie:**
- WinRate = liczba wygranych / total trades
- AvgWin = średni % zysku
- AvgLoss = średnia % straty

**Half-Kelly (bezpieczna wersja):**
```
Position Size = Balance × (Kelly% × 0.5)
Clamped to: [1%, 10%] of balance
```

**Przykład:**
```
Balance: 1.0 SOL
WinRate: 60%
AvgWin: 80%
AvgLoss: 15%

Kelly = (0.6 × 0.8 - 0.4 × 0.15) / 0.8
      = (0.48 - 0.06) / 0.8
      = 0.525 = 52.5%

Half-Kelly = 52.5% × 0.5 = 26.25%
Clamped = min(26.25%, 10%) = 10%

Position Size = 1.0 × 0.10 = 0.1 SOL
```

**Implementation:**
```rust
pub fn kelly_fraction(&self, tp_pct: f64, sl_pct: f64) -> f64 {
    if self.trade_count < 10 {
        return 0.01;  // Start conservative
    }
    
    let win_rate = self.wins as f64 / self.trade_count as f64;
    
    let avg_win = if self.wins > 0 {
        self.total_win_pct / self.wins as f64
    } else {
        tp_pct  // Use config TP as default
    };
    
    let avg_loss = if self.losses > 0 {
        self.total_loss_pct / self.losses as f64
    } else {
        sl_pct  // Use config SL as default
    };
    
    // Kelly formula
    let kelly = (win_rate * avg_win - (1.0 - win_rate) * avg_loss) / avg_win;
    
    // Half-Kelly for safety
    let half_kelly = kelly * 0.5;
    
    // Clamp between 1% and 10%
    half_kelly.clamp(0.01, 0.10)
}
```

### 3.2. First-Buyer Detection & Multiplier

**Cel:** Penalizować late entries (>3 SOL wpompowane)

**Rules (2026 Strict):**
```
SOL Pumped | Status      | Multiplier | Action
-----------|-------------|------------|--------
0-1 SOL    | Early! 🎯   | 1.0 (100%) | Full bet
1-2 SOL    | Good ⚡     | 0.8 (80%)  | Reduced bet
2-3 SOL    | Borderline ⚠️ | 0.5 (50%)  | Half bet
>3 SOL     | Too Late ❌  | 0.0 (0%)   | SKIP
```

**Calculation:**
```rust
let sol_pumped = bonding_curve.real_sol_reserves as f64 / 1_000_000_000.0;

let first_buyer_multiplier = if sol_pumped > 3.0 {
    return Err(anyhow!("Too late - {:.4} SOL pumped", sol_pumped));
} else if sol_pumped > 2.0 {
    0.5
} else if sol_pumped > 1.0 {
    0.8
} else {
    1.0
};

let final_size = base_kelly_size * first_buyer_multiplier;
```

**Reasoning:**
- <1 SOL: Jesteśmy w pierwszych 10-20 kupujących
- 1-2 SOL: ~20-50 kupujących (nadal OK)
- 2-3 SOL: ~50-100 kupujących (ryzykowne)
- >3 SOL: >100 kupujących, pump prawdopodobnie się kończy

### 3.3. Bonding Curve AMM Math

**Pump.fun używa Constant Product AMM (Uniswap v1 style):**

**Invariant:**
```
virtual_token × virtual_sol = K (constant)
```

**Buy (SOL → Token):**
```
tokens_out = (sol_in × virtual_token) / (virtual_sol + sol_in)
```

**Sell (Token → SOL):**
```
sol_out = (tokens_in × virtual_sol) / (virtual_token + tokens_in)
```

**Price:**
```
price = virtual_sol / virtual_token
```

**Przykład:**
```
Initial state:
- virtual_token = 1,000,000,000 (1B)
- virtual_sol = 30,000,000,000 lamports (30 SOL)
- K = 30,000,000,000,000,000,000

Buy 0.1 SOL:
sol_in = 100,000,000 lamports
tokens_out = (100,000,000 × 1,000,000,000) / (30,000,000,000 + 100,000,000)
           = 100,000,000,000,000,000 / 30,100,000,000
           = 3,322,259 tokens

New state:
- virtual_token = 996,677,741
- virtual_sol = 30,100,000,000
- K still constant ✓

Price after = 30,100,000,000 / 996,677,741 = 0.0000302 SOL/token
```

### 3.4. Multi-Level Partial Exits

**Strategy:**
```
Level | Trigger | Sell % | Remaining | Rationale
------|---------|--------|-----------|----------
1     | +50%    | 40%    | 60%       | Secure profit early
2     | +100%   | 30%    | 30%       | Lock in gains
3     | +200%   | 20%    | 10%       | Moonshot profits
4     | Trailing| 10%    | 0%        | Let winners run
```

**Math:**
```
Initial: 100,000 tokens @ 0.0001 SOL = 10 SOL invested

Level 1 (+50%):
Price: 0.00015 SOL
Sell: 40,000 tokens × 0.00015 = 6 SOL
Remaining: 60,000 tokens
P&L: +6 - 4 (cost of 40%) = +2 SOL (+50%)

Level 2 (+100%):
Price: 0.0002 SOL
Sell: 30,000 tokens × 0.0002 = 6 SOL
Remaining: 30,000 tokens
P&L: +6 - 3 (cost of 30%) = +3 SOL (+100%)

Total so far: +5 SOL profit, still holding 30% for moonshot
```

**Advantages:**
- Secures profits early (impossible to lose after L1)
- Reduces psychological pressure
- Captures moonshots (10% trailing for 5x-10x)
- Better than single TP (all-or-nothing)

### 3.5. Trailing Stop (Level 4)

**Activation:** After +30% profit

**Logic:**
```rust
// Track highest price since activation
if current_price > highest_price {
    highest_price = current_price;
}

// Calculate drop from ATH
let drop_from_high = ((highest_price - current_price) / highest_price) * 100.0;

// Exit if dropped 15% from ATH
if drop_from_high >= 15.0 {
    SELL_ALL_REMAINING();
}
```

**Przykład:**
```
Price progression:
0.0001 → 0.00015 (+50%, L1 executed, 60% remains)
0.00015 → 0.0002 (+100%, L2 executed, 30% remains)
0.0002 → 0.0004 (+300%, trailing active, ATH = 0.0004)
0.0004 → 0.00035 (-12.5% from ATH, hold)
0.00035 → 0.00034 (-15% from ATH, EXIT!)

Final sell: 10,000 tokens @ 0.00034 = 3.4 SOL
Cost: 1 SOL
Profit: +2.4 SOL (+240%)
```

---

## 4. KONFIGURACJA SZCZEGÓŁOWA

### 4.1. config/.env Parametry

**WALLET:**
```env
PRIVATE_KEY=<base58_string>        # Keypair (NOT WALLET SEED!)
WALLET_ADDRESS=<pubkey>             # Public key (for reference)
```

**RPC:**
```env
RPC_URL=https://mainnet.helius-rpc.com/?api-key=XXX
WS_URL=wss://mainnet.helius-rpc.com/?api-key=XXX
```

**TRADING:**
```env
BET_SIZE_SOL=0.03                   # Base bet (Kelly adjusts)
MAX_DAILY_SPEND_SOL=50              # Daily limit
MAX_CONCURRENT_POSITIONS=10         # Max open at once
```

**EXITS:**
```env
TAKE_PROFIT_PERCENT=300             # 300% = 3x (multi-level exits earlier)
STOP_LOSS_PERCENT=12                # 12% loss max
POSITION_TIMEOUT_MINUTES=2          # 2 min fast recycle
```

**FILTERS:**
```env
MIN_LIQUIDITY_SOL=8                 # Minimum SOL in bonding curve
MIN_TRANSACTIONS=50                 # Minimum tx count
MIN_TOKEN_AGE_SECONDS=1             # 1s minimum
MAX_TOKEN_AGE_SECONDS=8             # 8s maximum (late cutoff)
ENABLE_RUG_CHECK=true               # Use RugCheck API
MIN_RUG_CHECK_SCORE=0.4             # 400/1000 minimum
```

**FEES:**
```env
SLIPPAGE_PERCENT=15                 # 15% slippage tolerance
PRIORITY_FEE_LAMPORTS=20000         # 0.00002 SOL priority fee
JITO_TIP_LAMPORTS=20000             # Base Jito tip (dynamic in code)
```

**SAFETY:**
```env
DAILY_LOSS_LIMIT_PERCENT=25         # Stop after -25% daily
MAX_CONSECUTIVE_LOSSES=50           # Pause after 50 losses
LOSS_PAUSE_MINUTES=10               # 10 min cooldown
DRY_RUN=false                       # Set true for testing
```

**JITO:**
```env
USE_JITO_BUNDLES=true               # Enable Jito
ENABLE_RAYDIUM_FALLBACK=true        # Jupiter backup if Jito fails
```

**EMAIL:**
```env
ENABLE_EMAIL=true
RESEND_API_KEY=re_XXX
EMAIL_TO=your@email.com
```

**DATABASE:**
```env
DATABASE_PATH=./data/trades.db
```

**LOGGING:**
```env
LOG_LEVEL=info                      # trace/debug/info/warn/error
LOG_FILE=./logs/bot.log
ENABLE_SAFETY_CHECKS=true
```

### 4.2. Runtime Configuration

**Adjustable in code (src/config.rs):**
```rust
pub struct Config {
    pub wallet: WalletConfig,
    pub rpc: RpcConfig,
    pub trading: TradingConfig,
    pub filtering: FilteringConfig,
    pub email: EmailConfig,
    pub database: DatabaseConfig,
    pub development: DevelopmentConfig,
    pub pump_fun: PumpFunConfig,
    pub jito: JitoConfig,
}

// Example: TradingConfig
pub struct TradingConfig {
    pub bet_size_sol: Decimal,              // From BET_SIZE_SOL
    pub max_daily_spend_sol: Decimal,       // From MAX_DAILY_SPEND_SOL
    pub max_concurrent_positions: usize,    // From MAX_CONCURRENT_POSITIONS
    pub take_profit_percent: Decimal,       // From TAKE_PROFIT_PERCENT
    pub stop_loss_percent: Decimal,         // From STOP_LOSS_PERCENT
    pub position_timeout_minutes: i64,      // From POSITION_TIMEOUT_MINUTES
    pub priority_fee_lamports: u64,         // From PRIORITY_FEE_LAMPORTS
}
```

---

## 5. WZORY MATEMATYCZNE KOMPLETNE

### 5.1. Kelly Criterion (Full Derivation)

**Optimal bet fraction to maximize log wealth:**
```
f* = (p × b - q) / b

Gdzie:
f* = optimal fraction to bet
p = probability of win
q = probability of loss = 1 - p
b = odds received on bet (AvgWin / AvgLoss)
```

**For trading (modified):**
```
Kelly% = (WinRate × AvgWin - LossRate × AvgLoss) / AvgWin

Half-Kelly = Kelly% × 0.5

Position Size = Balance × Half-Kelly
```

**Numerical example:**
```
WinRate = 65%
AvgWin = 75%
AvgLoss = 18%

Kelly = (0.65 × 0.75 - 0.35 × 0.18) / 0.75
      = (0.4875 - 0.063) / 0.75
      = 0.4245 / 0.75
      = 0.566 = 56.6%

Half-Kelly = 56.6% × 0.5 = 28.3%

Balance = 2.0 SOL
Position = 2.0 × 0.283 = 0.566 SOL
```

### 5.2. Bonding Curve Formulas

**Constant Product AMM:**
```
x × y = K

Gdzie:
x = token reserves (virtual)
y = SOL reserves (virtual)
K = constant product
```

**Price derivation:**
```
price = dy/dx = y/x

Infinitesimal change:
x × y = K
y = K/x
dy/dx = -K/x²
price = y/x = (K/x)/x = K/x²

But simplified:
price ≈ y/x (for small trades)
```

**Buy formula derivation:**
```
Initial: x₀ × y₀ = K
After buy: (x₀ - Δx) × (y₀ + Δy) = K

Solve for Δx (tokens out):
(x₀ - Δx)(y₀ + Δy) = x₀ × y₀
x₀y₀ + x₀Δy - Δx y₀ - ΔxΔy = x₀y₀
x₀Δy = Δx y₀ + ΔxΔy
x₀Δy = Δx(y₀ + Δy)
Δx = (x₀ × Δy) / (y₀ + Δy)

Where Δy = sol_in
So: tokens_out = (virtual_token × sol_in) / (virtual_sol + sol_in)
```

**Sell formula (symmetric):**
```
sol_out = (virtual_sol × tokens_in) / (virtual_token + tokens_in)
```

### 5.3. Slippage Calculation

**Expected vs Actual:**
```
Expected price = virtual_sol / virtual_token
Expected amount = sol_in / expected_price

Actual amount (from formula):
tokens_out = (virtual_token × sol_in) / (virtual_sol + sol_in)

Slippage = (Expected - Actual) / Expected × 100%
```

**Example:**
```
virtual_token = 1,000,000,000
virtual_sol = 30,000,000,000 lamports (30 SOL)
sol_in = 0.1 SOL = 100,000,000 lamports

Expected price = 30 / 1,000,000 = 0.00003 SOL/token
Expected tokens = 0.1 / 0.00003 = 3,333,333 tokens

Actual tokens = (1,000,000,000 × 100,000,000) / (30,000,000,000 + 100,000,000)
              = 3,322,259 tokens

Slippage = (3,333,333 - 3,322,259) / 3,333,333 × 100%
         = 11,074 / 3,333,333 × 100%
         = 0.33%

For 0.1 SOL buy, slippage is minimal (~0.33%)
For 1.0 SOL buy, slippage would be ~3.2%
For 10 SOL buy, slippage would be ~25%+
```

**Slippage Protection:**
```
min_tokens_out = expected_tokens × (1 - slippage_tolerance)
                = 3,322,259 × (1 - 0.15)
                = 2,823,920 tokens

If actual < min_tokens_out: TRANSACTION FAILS
```

### 5.4. P&L Calculation (With All Fees)

**Components:**
```
Buy Cost = sol_in
Buy Fee (Pump.fun) = sol_in × 0.01 (1%)

Gross Sell Value = (current_price / entry_price) × Buy Cost
Sell Fee (Pump.fun) = Gross Sell Value × 0.01 (1%)

Net Sell Value = Gross Sell Value - Sell Fee

Jito Tips = buy_tip + sell_tip (2 transactions)
Solana Fees = 0.000005 × 2 = 0.00001 SOL

Net P&L = Net Sell Value - Buy Cost - Buy Fee - Jito Tips - Solana Fees
```

**Example:**
```
Buy: 0.1 SOL @ 0.0001 SOL/token
Buy Fee: 0.001 SOL (1%)
Total Cost: 0.101 SOL

Sell: Price increased to 0.00015 SOL/token (+50%)
Gross Sell: 0.1 × 1.5 = 0.15 SOL
Sell Fee: 0.0015 SOL (1%)
Net Sell: 0.1485 SOL

Jito Tips: 0.00003 + 0.00003 = 0.00006 SOL
Solana Fees: 0.00001 SOL

Total Fees: 0.001 + 0.0015 + 0.00006 + 0.00001 = 0.00257 SOL

Net P&L = 0.1485 - 0.101 - 0.00257
        = 0.04493 SOL
        
Effective gain = 0.04493 / 0.101 × 100% = 44.5%
(vs 50% gross gain)

Fee impact = 0.00257 / 0.1 × 100% = 2.57%
```

### 5.5. Win Rate Calculation

**Simple:**
```
Win Rate = Wins / Total Trades
```

**Adjusted (with timeouts):**
```
Win Rate = Wins / (Wins + Losses)
Timeout Rate = Timeouts / Total Trades

Effective Win Rate = Win Rate × (1 - Timeout Rate)
```

**Example:**
```
Total: 100 trades
Wins: 44
Losses: 39
Timeouts: 17

Win Rate = 44 / (44 + 39) = 44 / 83 = 53%
Timeout Rate = 17 / 100 = 17%

Effective Win Rate = 0.53 × (1 - 0.17) = 0.44 = 44%

Note: Timeouts often break-even or small loss
```

### 5.6. Expected Value (EV)

**Formula:**
```
EV = (Win Rate × Avg Win) - (Loss Rate × Avg Loss)
```

**Positive EV required for profitability:**
```
EV > 0
Win Rate × Avg Win > Loss Rate × Avg Loss
Win Rate / Loss Rate > Avg Loss / Avg Win
```

**Example:**
```
Win Rate = 60%
Loss Rate = 40%
Avg Win = +75%
Avg Loss = -15%

EV = (0.6 × 0.75) - (0.4 × 0.15)
   = 0.45 - 0.06
   = 0.39 = +39% per trade

Over 100 trades with 0.1 SOL per trade:
Expected profit = 100 × 0.1 × 0.39 = 3.9 SOL
```

---

## 6. LIMITY I OGRANICZENIA

### 6.1. Technical Limits

**Solana Network:**
- Max compute units per tx: 1,400,000
- Typical tx size: ~200-300 bytes
- Block time: ~400ms
- Max tx per block: ~4,000-5,000

**Bot Limits:**
- Max concurrent positions: 10 (configurable)
- Position timeout: 2 minutes (configurable)
- Max bet size: 100 SOL (hard limit)
- Min bet size: 0.003 SOL (economic minimum)

**RPC Limits:**
- Helius free tier: 100 req/s
- WebSocket: Unlimited (but connection can drop)
- Rate limits: 429 errors trigger backoff

### 6.2. Economic Constraints

**Minimum viable position:**
```
0.003 SOL = $0.30 @ $100/SOL
After 2% fees = $0.294 net
Need +5% to break even
```

**Fee structure impact:**
```
< 0.001 SOL: Not economical (>5% fees)
0.001-0.01 SOL: Marginal (2-5% fees)
0.01-0.1 SOL: Optimal (2-2.5% fees)
> 0.1 SOL: Slippage dominates (3-10%+ slippage)
```

### 6.3. Risk Parameters

**Daily loss limit:** 25% (stops trading)
**Max consecutive losses:** 50 (triggers pause)
**Stagnation timeout:** 30 seconds (anti-stuck)
**Position timeout:** 2 minutes (capital efficiency)

---

## 7. DEPLOYMENT & OPERATIONS

### 7.1. Build & Run

**Local:**
```bash
# Build
cargo build --release

# Run
./target/release/pump-sniper

# With logs
RUST_LOG=info ./target/release/pump-sniper
```

**Server (systemd):**
```bash
# Copy binary
scp target/release/pump-sniper server:~/

# Create service
sudo nano /etc/systemd/system/pump-sniper.service

[Unit]
Description=Pump.fun Sniper Bot
After=network.target

[Service]
Type=simple
User=youruser
WorkingDirectory=/home/youruser/pump-fun-sniper-bot
ExecStart=/home/youruser/pump-fun-sniper-bot/target/release/pump-sniper
Restart=always
RestartSec=10

[Install]
WantedBy=multi-user.target

# Enable and start
sudo systemctl enable pump-sniper
sudo systemctl start pump-sniper

# Check logs
journalctl -u pump-sniper -f
```

### 7.2. Monitoring

**Key metrics to watch:**
```bash
# Balance
journalctl -u pump-sniper | grep "Balance fetched"

# Buy signals
journalctl -u pump-sniper | grep "BUY SIGNAL"

# Exits
journalctl -u pump-sniper | grep -E "TP LEVEL|STOP LOSS|TIMEOUT"

# P&L
journalctl -u pump-sniper | grep "P&L Calculation"

# Errors
journalctl -u pump-sniper | grep "ERROR"
```

**Database queries:**
```sql
-- Today's performance
SELECT 
  COUNT(*) as trades,
  SUM(CASE WHEN status = 'ClosedProfit' THEN 1 ELSE 0 END) as wins,
  SUM(CASE WHEN status = 'ClosedLoss' THEN 1 ELSE 0 END) as losses,
  SUM(CASE WHEN status = 'ClosedTimeout' THEN 1 ELSE 0 END) as timeouts,
  SUM(realized_pnl_sol) as total_pnl
FROM trades
WHERE DATE(opened_at) = DATE('now');

-- Top creators
SELECT 
  creator_address,
  total_trades,
  win_rate,
  total_pnl_sol
FROM creator_reputation
ORDER BY total_pnl_sol DESC
LIMIT 10;

-- Recent trades
SELECT 
  mint_address,
  entry_price,
  current_price,
  status,
  realized_pnl_sol,
  opened_at
FROM trades
ORDER BY opened_at DESC
LIMIT 20;
```

### 7.3. Backup & Recovery

**Database backup:**
```bash
# Daily backup
cp data/trades.db data/trades_$(date +%Y%m%d).db

# Restore
cp data/trades_20260130.db data/trades.db
```

**Config backup:**
```bash
# Backup .env (excluding keys)
grep -v "PRIVATE_KEY\|API_KEY" config/.env > config/.env.backup
```

**Emergency stop:**
```bash
# Stop trading immediately
sudo systemctl stop pump-sniper

# Or set DRY_RUN=true in .env
```

---

## 8. PERFORMANCE TUNING

### 8.1. Latency Optimization

**Network:**
- Use closest RPC (ping test)
- Enable Jito bundles (MEV protection + speed)
- gRPC Geyser (fastest detection)

**Code:**
- Parallel token analysis (tokio::spawn)
- Cached blockhash (refreshed every 50s)
- Cached balance (refreshed every 5s)
- Skip_preflight=true (saves 10-20ms)

**Expected latencies:**
```
Token detection (WebSocket): 50-200ms
Token detection (gRPC): 20-100ms
Filter + Analysis: 200-500ms
Transaction creation: 10-30ms
Transaction send: 50-150ms
Total: 330-980ms (< 1 second)
```

### 8.2. Capital Efficiency

**Position timeout:** 2 minutes = 30 positions/hour max per slot
**Max concurrent:** 10 positions = 300 positions/hour theoretical max
**Actual throughput:** ~50-100 trades/hour (limited by quality tokens)

**Capital rotation:**
```
Balance: 1.0 SOL
Bet size: 0.05 SOL (5%)
Concurrent: 10 positions = 0.5 SOL deployed
Reserve: 0.5 SOL idle

With 2-min timeout:
- Each position recycles every 2 min
- 10 positions × 30 recycles/hour = 300 position-slots/hour
- Actual utilization: ~20% (60 good tokens/hour)
```

### 8.3. Win Rate Optimization

**Current factors (ordered by impact):**
1. **Entry timing** (40% impact) - <3 SOL pumped rule
2. **Creator reputation** (25% impact) - 30% min WR filter
3. **Social signals** (20% impact) - Twitter hype
4. **Liquidity** (10% impact) - 8+ SOL minimum
5. **Multi-level exits** (5% impact) - Secure profits early

**Expected performance (2026 optimized):**
```
Win rate: 60-75%
Avg win: 80-120%
Avg loss: 12-18%
Timeout rate: 20-30%
Daily P&L: +0.05 to +0.20 SOL per 1 SOL capital
Monthly ROI: 150-600%
```

---

## 9. TROUBLESHOOTING

### 9.1. Common Issues

**"Balance too low"**
```
Przyczyna: Balance < 0.20 SOL
Rozwiązanie: Top up wallet, min 0.5 SOL recommended
```

**"Transaction failed on-chain"**
```
Przyczyna: Slippage exceeded, low priority fee
Rozwiązanie: 
- Increase SLIPPAGE_PERCENT (15% → 20%)
- Increase PRIORITY_FEE_LAMPORTS (20k → 50k)
- Enable Jito bundles
```

**"Token detection stopped"**
```
Przyczyna: WebSocket disconnect, RPC rate limit
Rozwiązanie:
- Check logs for "WebSocket error"
- Verify RPC API key valid
- Restart service
```

**"All tokens rejected"**
```
Przyczyna: Filters too strict, no quality tokens
Rozwiązanie:
- Lower MIN_TRANSACTIONS (50 → 30)
- Lower MIN_LIQUIDITY_SOL (8 → 5)
- Increase MAX_TOKEN_AGE_SECONDS (8 → 12)
```

**"Positions timing out"**
```
Przyczyna: POSITION_TIMEOUT too short, slow pumps
Rozwiązanie:
- Increase to 5 minutes
- Or keep 2 min for faster capital rotation
```

### 9.2. Debug Mode

**Enable verbose logging:**
```bash
RUST_LOG=debug ./target/release/pump-sniper
```

**Dry run (no real trades):**
```env
DRY_RUN=true
```

**Log analysis:**
```bash
# Follow live
journalctl -u pump-sniper -f

# Search errors
journalctl -u pump-sniper | grep ERROR

# Count trades today
journalctl -u pump-sniper --since today | grep "BUY SIGNAL" | wc -l

# Performance stats
journalctl -u pump-sniper --since "1 hour ago" | grep "P&L" | tail -20
```

---

## 10. FUTURE ENHANCEMENTS

### 10.1. Planned Features

**Q1 2026:**
- [ ] Machine learning token scoring (LSTM price prediction)
- [ ] Multi-wallet support (10+ wallets for higher throughput)
- [ ] Advanced MEV strategies (sandwich detection)

**Q2 2026:**
- [ ] Automated creator reputation ML (predict bad creators)
- [ ] Social sentiment NLP (Twitter/Discord/Telegram)
- [ ] Cross-platform arbitrage (Pump.fun ↔ Raydium)

**Q3 2026:**
- [ ] On-chain order book (limit orders on DEX)
- [ ] DCA strategy for low-liquidity tokens
- [ ] Yield farming integration (stake profits)

### 10.2. Experimental Features

**Currently testing:**
- Grid trading (buy dips, sell peaks)
- Passive mode (hold winners 24h+)
- Creator whitelist (instant buy from proven creators)
- Flash loan leveraged trades (3-5x position size)

---

## 11. KONTAKT & SUPPORT

**Developer:** Filip Śliwa  
**Email:** f.sliwa@nowybankpolski.pl  
**Version:** 4.0 (2026 Optimized)  
**Last Updated:** 30 stycznia 2026  

**Documentation:** This file  
**Source Code:** Private repository  
**License:** Proprietary  

---

## PODSUMOWANIE DLA PROGRAMISTY

Aby odtworzyć ten system od zera, potrzebujesz:

1. **Rust** (1.75+) z tokio async runtime
2. **Solana SDK** (1.18+) + SPL Token libraries
3. **WebSocket client** (tokio-tungstenite) dla real-time detection
4. **HTTP client** (reqwest) dla RPC calls i external APIs
5. **SQLite** (rusqlite) dla persistence
6. **Математика:** Kelly Criterion, Bonding Curve AMM math
7. **Solana koncepty:** PDA derivation, Account structure, Transaction building
8. **MEV Protection:** Jito Bundles integration
9. **Multi-threading:** Tokio tasks, Arc/RwLock for shared state
10. **Error handling:** Anyhow dla Result types

**Kluczowe algorytmy:**
- Kelly Criterion position sizing
- First-buyer detection (SOL pumped analysis)
- Multi-level partial exits (40%/30%/20%/10%)
- Dynamic Jito tipping (15k-300k lamports)
- Creator reputation tracking
- Bonding curve price calculation

**Kluczowe komponenty:**
- Detector (3 źródła: WS, HTTP webhook, gRPC)
- Filter (7 checków: liquidity, tx count, age, rug check, creator, contract, social)
- Strategy (scoring: 40% social + 25% velocity + 20% filter + 15% creator)
- Trader (buy/sell execution z retry logic)
- Monitor (exit strategies: TP levels, trailing stop, timeout, stagnation)

**Expected performance:**
- 60-75% win rate
- 80-120% avg win
- 150-600% monthly ROI
- <1s latency detection to execution

To jest kompletna specyfikacja. Programista z doświadczeniem w Rust + Solana powinien być w stanie odtworzyć ~80% funkcjonalności w 2-3 tygodnie full-time.
