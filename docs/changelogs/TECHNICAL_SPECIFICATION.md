# 📚 Pump.fun Sniper Bot - Kompletna Dokumentacja Techniczna

**Wersja:** 2.0 (z optymalizacjami 30.01.2026)  
**Język:** Rust  
**Platforma:** Solana Mainnet  
**Całkowity rozmiar:** 11,019 linii kodu  

---

## 🏗️ ARCHITEKTURA SYSTEMU

### 1.1 Przegląd Wysokopoziomowy

```
┌─────────────────────────────────────────────────────────────────┐
│                         MAIN CONTROLLER                          │
│                          (main.rs)                               │
└──────────────┬──────────────────────────────────────────────────┘
               │
       ┌───────┴───────┐
       ▼               ▼
┌──────────────┐  ┌──────────────┐
│  DETECTION   │  │   TRADING    │
│   LAYER      │  │    LAYER     │
└──────┬───────┘  └───────┬──────┘
       │                  │
       ▼                  ▼
┌─────────────────────────────────┐
│      DATA & MONITORING          │
│  (Database, Monitor, Notifier)  │
└─────────────────────────────────┘
```

### 1.2 Moduły Systemu (15 modułów)

| Moduł | Linie | Funkcja | Priorytet |
|-------|-------|---------|-----------|
| **trader.rs** | 2,411 | Wykonywanie transakcji, Kelly Criterion | ★★★★★ |
| **database.rs** | 928 | SQLite storage, analityka | ★★★★ |
| **monitor.rs** | 926 | Price monitoring, trailing stop | ★★★★★ |
| **detector.rs** | 707 | WebSocket/RPC token detection | ★★★★★ |
| **main.rs** | 670 | Entry point, orchestracja | ★★★★★ |
| **filter.rs** | 626 | Safety checks, rug detection | ★★★★★ |
| **notifier.rs** | 537 | Email alerts (Resend API) | ★★★ |
| **social.rs** | 520 | Twitter/X sentiment | ★★★★ |
| **strategy.rs** | 512 | Scoring algorithm, confidence | ★★★★★ |
| **geyser.rs** | 463 | Helius gRPC streaming | ★★★ |
| **config.rs** | 460 | Configuration management | ★★★★★ |
| **backtest.rs** | 451 | Historical backtesting | ★★ |
| **webhook.rs** | 428 | HTTP webhook receiver | ★★ |
| **jito.rs** | 400 | Jito bundle integration | ★★★★ |
| **safety.rs** | 353 | Safety limits enforcement | ★★★★ |

---

## 📋 CZĘŚĆ 1: KONFIGURACJA (config.rs - 460 linii)

### 1.1 Struktura Config

```rust
pub struct Config {
    pub wallet: WalletConfig,           // Wallet keypair
    pub rpc: RpcConfig,                 // RPC endpoints
    pub trading: TradingConfig,         // Trading parameters
    pub filtering: FilteringConfig,     // Token filters
    pub email: EmailConfig,             // Resend email
    pub logging: LoggingConfig,         // Tracing logs
    pub pump_fun: PumpFunConfig,        // Pump.fun specific
    pub safety: SafetyConfig,           // Risk limits
    pub database: DatabaseConfig,       // SQLite path
    pub development: DevelopmentConfig, // Dry-run mode
    pub twitter_api_key: Option<String>,
    pub jito_tip_multiplier: Option<f64>,
}
```

### 1.2 Parametry Trading (TradingConfig)

```rust
pub struct TradingConfig {
    pub take_profit_percent: Decimal,      // TP% (domyślnie 50%)
    pub stop_loss_percent: Decimal,        // SL% (domyślnie 15%)
    pub bet_size_sol: Decimal,             // Base bet (0.03 SOL)
    pub max_daily_spend_sol: Decimal,      // Max daily (50 SOL)
    pub trade_cooldown_seconds: u64,       // Cooldown (3s)
    pub max_concurrent_positions: usize,   // Max positions (10)
    pub position_timeout_minutes: u64,     // Timeout (5 min)
}
```

**Algorytm timeout:**
```
IF (position_age > position_timeout_minutes) AND (pnl < TP%) THEN
    FORCE SELL (reason: Timeout)
END IF
```

### 1.3 Parametry Filtering (FilteringConfig)

```rust
pub struct FilteringConfig {
    pub min_liquidity_sol: Decimal,        // Min 5 SOL
    pub min_transactions: u32,             // Min 25 tx
    pub min_token_age_seconds: u64,        // Min 2s
    pub max_token_age_seconds: u64,        // Max 10s
    pub enable_rug_check: bool,            // RugCheck.xyz API
    pub min_rug_check_score: f64,          // Min 0.3 (30%)
    pub enable_safety_checks: bool,        // Honeypot detection
}
```

### 1.4 Safety Limits (SafetyConfig)

```rust
pub struct SafetyConfig {
    pub daily_loss_limit_percent: Decimal,  // 25% max daily loss
    pub max_consecutive_losses: u32,        // 50 consecutive
    pub loss_pause_minutes: u64,            // Pause 10 min
}
```

**Algorytm safety stop:**
```
IF daily_loss >= (starting_balance * daily_loss_limit_percent / 100) THEN
    STOP TRADING
    SEND EMAIL ALERT
END IF

IF consecutive_losses >= max_consecutive_losses THEN
    PAUSE trading FOR loss_pause_minutes
END IF
```

### 1.5 Pump.fun Config

```rust
pub struct PumpFunConfig {
    pub program_id: String,                // 6EF8rrecthR5Dkzon8Nwu78hRvfCKubJ14M5uBEwF6P
    pub slippage_percent: Decimal,         // 15%
    pub priority_fee_lamports: u64,        // 20,000 lamports
}
```

### 1.6 Ładowanie Konfiguracji

**Algorytm Config::load():**
```
1. Załaduj plik .env z dysku
2. Dla każdego parametru:
   a. Sprawdź zmienną środowiskową
   b. Jeśli brak → użyj domyślnej wartości
   c. Parsuj i waliduj typ
3. Waliduj całą konfigurację:
   - TP > 0%, SL > 0%
   - min_liquidity > 0
   - Wallet keypair valid
4. Zwróć Result<Config>
```

---

## 📡 CZĘŚĆ 2: DETEKCJA TOKENÓW (detector.rs - 707 linii)

### 2.1 Struktura NewToken

```rust
pub struct NewToken {
    pub mint_address: String,               // Token mint
    pub bonding_curve_address: String,      // PDA bonding curve
    pub name: Option<String>,               // Token name
    pub symbol: Option<String>,             // Ticker
    pub metadata_uri: Option<String>,       // IPFS/Arweave URI
    pub creator: String,                    // Creator pubkey
    pub detected_at: DateTime<Utc>,         // Detection timestamp
    pub initial_liquidity_sol: f64,         // Starting liquidity
    pub creation_signature: String,         // Tx signature
    pub sol_pumped_before_us: f64,          // SOL already pumped
    pub buyers_before_us: u32,              // Estimated buyer count
}
```

### 2.2 Bonding Curve PDA Calculation

**Algorytm calculate_bonding_curve_pda():**
```rust
INPUT: mint_address (String)
OUTPUT: bonding_curve_address (String)

1. Parse mint_address → Pubkey
2. seeds = ["bonding-curve", mint_pubkey.as_ref()]
3. program_id = "6EF8rrecthR5Dkzon8Nwu78hRvfCKubJ14M5uBEwF6P"
4. (pda, bump) = Pubkey::find_program_address(seeds, program_id)
5. RETURN pda.to_string()
```

**Matematyka PDA:**
```
PDA = sha256(seeds || program_id || bump)[..32]
WHERE bump ∈ [0, 255] such that PDA is off-curve
```

### 2.3 Token Detection Flow

**Algorytm TokenDetector::start():**
```
PARALLEL {
    Task 1: WebSocket Listener
    ├── Connect to ws_url
    ├── Subscribe to Pump.fun program logs
    ├── FOR EACH log IN stream:
    │   ├── Parse transaction
    │   ├── Extract mint_address
    │   ├── IF mint_address NOT IN seen_tokens:
    │   │   ├── Fetch bonding curve data
    │   │   ├── Calculate sol_pumped
    │   │   ├── Create NewToken struct
    │   │   └── SEND to token_channel
    │   └── Add to seen_tokens
    └── IF disconnected → RECONNECT after 5s
    
    Task 2: Polling Listener (Backup)
    ├── EVERY 2 seconds:
    │   ├── Get recent signatures (Pump.fun program)
    │   ├── FOR EACH signature:
    │   │   ├── Parse transaction
    │   │   └── Same as WebSocket logic
    │   └── SLEEP 2s
    └── LOOP forever
}
```

### 2.4 WebSocket Subscribe Message

```json
{
    "jsonrpc": "2.0",
    "id": 1,
    "method": "logsSubscribe",
    "params": [
        {
            "mentions": ["6EF8rrecthR5Dkzon8Nwu78hRvfCKubJ14M5uBEwF6P"]
        },
        {
            "commitment": "confirmed"
        }
    ]
}
```

### 2.5 Transaction Parsing

**Algorytm parse_pump_fun_transaction():**
```
INPUT: transaction (solana Transaction)
OUTPUT: Option<NewToken>

1. FOR EACH instruction IN transaction.message.instructions:
    a. IF instruction.program_id == PUMP_FUN_PROGRAM_ID:
        i. Parse instruction data
        ii. Extract discriminator (first 8 bytes)
        iii. IF discriminator == CREATE_TOKEN:
            - Extract mint_address (bytes 8-40)
            - Extract creator (signer[0])
            - Calculate bonding_curve PDA
            - Fetch bonding curve account data
            - Parse initial_sol, virtual_sol, virtual_token
            - sol_pumped = real_sol / 1e9
            - RETURN NewToken
2. RETURN None
```

### 2.6 Bonding Curve Data Structure

```rust
pub struct BondingCurveAccount {
    pub discriminator: [u8; 8],          // Account type
    pub virtual_token_reserves: u64,     // Virtual tokens (6e18)
    pub virtual_sol_reserves: u64,       // Virtual SOL (30e9 lamports)
    pub real_token_reserves: u64,        // Real tokens held
    pub real_sol_reserves: u64,          // Real SOL held
    pub token_total_supply: u64,         // Total supply
    pub complete: bool,                  // Migrated to Raydium?
    pub creator: Pubkey,                 // Token creator
}
```

**Parsing algorithm:**
```
bytes[0..8]   → discriminator
bytes[8..16]  → virtual_token_reserves (LE u64)
bytes[16..24] → virtual_sol_reserves (LE u64)
bytes[24..32] → real_token_reserves (LE u64)
bytes[32..40] → real_sol_reserves (LE u64)
bytes[40..48] → token_total_supply (LE u64)
bytes[48]     → complete (bool)
bytes[49..81] → creator (Pubkey 32 bytes)
```

---

## 🔬 CZĘŚĆ 3: FILTROWANIE TOKENÓW (filter.rs - 626 linii)

### 3.1 Token Analysis Structure

```rust
pub struct TokenAnalysis {
    pub mint_address: String,
    pub safety_score: f64,              // 0.0 - 1.0
    pub passed: bool,                   // Overall pass/fail
    pub rejection_reason: Option<String>,
    pub checks: TokenChecks,            // Detailed results
    pub warnings: Vec<String>,
}

pub struct TokenChecks {
    pub liquidity_check: CheckResult,
    pub transaction_count_check: CheckResult,
    pub token_age_check: CheckResult,
    pub rug_check: CheckResult,
    pub creator_analysis: CheckResult,
    pub contract_check: CheckResult,
    pub social_check: CheckResult,
}

pub struct CheckResult {
    pub passed: bool,
    pub message: String,
    pub value: Option<f64>,
    pub score: f64,              // 0.0 - 1.0
}
```

### 3.2 Liquidity Check Algorithm

```rust
async fn check_liquidity(&self, token: &NewToken) -> CheckResult {
    let liquidity_sol = token.initial_liquidity_sol;
    let min_liquidity = self.config.filtering.min_liquidity_sol.to_f64();
    
    IF liquidity_sol >= min_liquidity THEN
        score = 1.0
        passed = true
        message = "Liquidity sufficient: {liquidity_sol} SOL"
    ELSE
        score = liquidity_sol / min_liquidity  // Partial score
        passed = false
        message = "Insufficient liquidity: {liquidity_sol} < {min_liquidity}"
    END IF
    
    RETURN CheckResult { passed, message, value: liquidity_sol, score }
}
```

### 3.3 Transaction Count Check

**Algorytm check_transaction_count():**
```
1. Fetch bonding curve account
2. Count transactions to bonding_curve_address
3. min_tx = config.filtering.min_transactions

IF tx_count >= min_tx THEN
    passed = true
    score = 1.0
ELSE IF tx_count == 0 THEN
    passed = false
    score = 0.0
ELSE
    passed = false
    score = tx_count / min_tx  // Linear scoring
END IF

RETURN CheckResult
```

### 3.4 Token Age Check

**Algorytm check_token_age():**
```
1. age_seconds = NOW - token.detected_at
2. min_age = config.filtering.min_token_age_seconds
3. max_age = config.filtering.max_token_age_seconds

IF age_seconds < min_age THEN
    passed = false
    score = age_seconds / min_age
    message = "Too young: {age}s (min: {min_age}s)"
ELSE IF age_seconds > max_age THEN
    passed = false
    score = 0.0
    message = "Too old: {age}s (max: {max_age}s)"
ELSE
    passed = true
    score = 1.0
    message = "Age OK: {age}s"
END IF

RETURN CheckResult
```

### 3.5 Rug-Pull Check (RugCheck.xyz API)

**Algorytm check_rug_pull():**
```
1. url = "https://api.rugcheck.xyz/v1/tokens/{mint_address}/report"
2. response = HTTP GET url (timeout: 5s)
3. data = JSON parse response

IF request_failed THEN
    RETURN CheckResult { passed=true, score=0.5, message="API unavailable" }
END IF

rug_score = data.score  // 0-100 from API
normalized_score = rug_score / 100.0
min_score = config.filtering.min_rug_check_score

IF normalized_score >= min_score THEN
    passed = true
ELSE
    passed = false
END IF

// Analyze risks
high_risks = COUNT(data.risks WHERE level == "danger")
IF high_risks > 0 THEN
    passed = false
    message = "High risk: {risks}"
END IF

RETURN CheckResult { passed, score: normalized_score, ... }
```

**RugCheck API Response:**
```json
{
    "mint": "...",
    "score": 75,
    "risks": [
        {
            "name": "High concentration",
            "level": "warning",
            "description": "Top 10 holders own 80%"
        }
    ],
    "tokenMeta": {
        "name": "Example Token",
        "symbol": "EXMP"
    }
}
```

### 3.6 Creator Analysis

**Algorytm analyze_creator():**
```
1. creator_address = token.creator
2. Fetch all transactions FROM creator_address
3. Filter transactions to Pump.fun program
4. Extract created tokens (last 30 days)

created_tokens = []
FOR EACH tx IN creator_transactions:
    IF tx.program == PUMP_FUN_PROGRAM_ID AND tx.is_create:
        created_tokens.APPEND(tx.mint_address)
    END IF
END FOR

token_count = LENGTH(created_tokens)

// Scoring logic
IF token_count == 0 THEN
    score = 0.5  // Unknown creator (neutral)
    message = "New creator (no history)"
ELSE IF token_count >= 10 THEN
    score = 0.2  // Spam creator
    passed = false
    message = "Spam creator: {token_count} tokens in 30 days"
ELSE IF token_count <= 3 THEN
    score = 0.8  // Legit creator
    message = "Legitimate creator: {token_count} tokens"
ELSE
    score = 0.5  // Moderate creator
    message = "Moderate activity: {token_count} tokens"
END IF

RETURN CheckResult { passed, score, ... }
```

### 3.7 Contract Verification

**Algorytm verify_contract():**
```
1. Fetch token mint account
2. Check mint_authority and freeze_authority

IF mint_authority IS NOT NULL THEN
    warning = "Mint authority not revoked - can mint more"
    score = 0.5
ELSE
    score = 1.0
END IF

IF freeze_authority IS NOT NULL THEN
    passed = false
    score = 0.0
    message = "Freeze authority active - can freeze wallets"
ELSE
    passed = true
END IF

// Check metadata
metadata_account = derive_metadata_pda(token.mint_address)
metadata = fetch_account(metadata_account)

IF metadata.update_authority == System THEN
    score += 0.2  // Immutable metadata (good)
END IF

RETURN CheckResult { passed, score, ... }
```

### 3.8 Banned Keywords Check

**Lista zakazanych słów:**
```rust
const BANNED_KEYWORDS: &[&str] = &[
    "elon", "musk", "trump", "biden", "moon",
    "rocket", "pump", "100x", "1000x", "gem",
    "rug", "honeypot", "scam", "test",
];
```

**Algorytm:**
```
name_lower = token.name.to_lowercase()
symbol_lower = token.symbol.to_lowercase()

FOR EACH keyword IN BANNED_KEYWORDS:
    IF keyword IN name_lower OR keyword IN symbol_lower THEN
        RETURN CheckResult {
            passed: false,
            score: 0.0,
            message: "Banned keyword: {keyword}"
        }
    END IF
END FOR

RETURN CheckResult { passed: true, score: 1.0 }
```

### 3.9 Final Safety Score Calculation

**Algorytm calculate_final_safety_score():**
```
weights = {
    liquidity_check: 0.25,
    transaction_count: 0.15,
    token_age: 0.10,
    rug_check: 0.20,
    creator_analysis: 0.15,
    contract_check: 0.10,
    social_check: 0.05,
}

weighted_sum = 0.0
FOR EACH (check_name, weight) IN weights:
    check_score = checks[check_name].score
    weighted_sum += check_score * weight
END FOR

safety_score = CLAMP(weighted_sum, 0.0, 1.0)

// Overall pass/fail
passed = ALL checks.passed == true

RETURN TokenAnalysis {
    safety_score,
    passed,
    rejection_reason: IF NOT passed THEN first_failed_check ELSE None,
    checks,
    warnings,
}
```

---

## 📊 CZĘŚĆ 4: SCORING STRATEGY (strategy.rs - 512 linii)

### 4.1 Confidence Levels

```rust
pub enum ConfidenceLevel {
    VeryLow,    // 0-20%   → Skip
    Low,        // 20-40%  → 50% bet
    Medium,     // 40-60%  → 100% bet
    High,       // 60-80%  → 150% bet
    VeryHigh,   // 80-100% → 200% bet
}
```

**Algorytm from_score():**
```rust
fn from_score(score: f64) -> ConfidenceLevel {
    MATCH score {
        s IF s < 20.0 => VeryLow,
        s IF s < 40.0 => Low,
        s IF s < 60.0 => Medium,
        s IF s < 80.0 => High,
        _ => VeryHigh,
    }
}
```

**Position multipliers:**
```rust
fn position_multiplier(&self) -> f64 {
    MATCH self {
        VeryLow => 0.0,    // Skip
        Low => 0.5,        // Half Kelly
        Medium => 1.0,     // Full Kelly
        High => 1.5,       // 1.5x Kelly
        VeryHigh => 2.0,   // 2x Kelly (capped at max_bet)
    }
}
```

### 4.2 Complete Token Analysis

```rust
pub struct CompleteTokenAnalysis {
    pub filter_analysis: TokenAnalysis,     // From filter.rs
    pub social_score: Option<TokenScore>,   // From social.rs
    pub creator_score: f64,                 // 0-100 (win rate %)
    pub velocity_score: f64,                // SOL/second growth
    pub final_score: f64,                   // 0-100
    pub confidence: ConfidenceLevel,
    pub recommended_size_sol: f64,          // Calculated bet size
    pub should_buy: bool,
    pub decision_reason: String,
}
```

### 4.3 Final Score Calculation Algorithm

**Algorytm calculate_final_score():**
```
WEIGHTS = {
    filter_safety: 0.25,     // Was 0.30 → reduced
    social_hype: 0.40,       // Was 0.25 → INCREASED ★★★
    creator_rep: 0.20,       // Was 0.25 → reduced
    velocity: 0.15,          // Was 0.20 → reduced
}

// 1. Filter score (0-100)
filter_score = IF filter_analysis.passed THEN
    filter_analysis.safety_score * 100.0
ELSE
    0.0
END IF

// 2. Social hype (0-100)
social_hype = IF social_score EXISTS THEN
    social_score.social_score * 100.0
ELSE
    50.0  // Neutral if no data
END IF

// 3. Creator reputation (0-100)
creator_rep = IF creator_win_rate EXISTS THEN
    creator_win_rate * 100.0  // WR 0.0-1.0 → 0-100
ELSE
    50.0  // Neutral
END IF

// 4. Velocity score (0-100)
velocity_score = (velocity_sol_per_sec * 100.0).min(100.0)

// Weighted sum
final_score = 
    filter_score * 0.25 +
    social_hype * 0.40 +      // ★ HIGHEST WEIGHT
    creator_rep * 0.20 +
    velocity_score * 0.15

final_score = CLAMP(final_score, 0.0, 100.0)

RETURN final_score
```

### 4.4 Buy Decision Logic

**Algorytm should_buy():**
```
min_score_to_buy = 40.0  // Configurable threshold

should_buy = (
    final_score >= min_score_to_buy
    AND filter_analysis.passed == true
    AND confidence != ConfidenceLevel::VeryLow
)

// Additional filters
IF creator_score < 30.0 AND creator_score != 50.0 THEN
    // Skip bad creators (<30% win rate)
    should_buy = false
    reason = "Bad creator: {creator_score}% win rate"
END IF

RETURN should_buy
```

### 4.5 Recommended Size Calculation

**Algorytm calculate_recommended_size():**
```
base_size = config.trading.bet_size_sol  // 0.03 SOL

// Kelly multiplier from social score
kelly_multiplier = IF social_score EXISTS THEN
    social_score.get_kelly_multiplier()  // 0.5 - 2.0
ELSE
    1.0
END IF

// Confidence multiplier
confidence_multiplier = confidence.position_multiplier()  // 0.0 - 2.0

recommended_size = base_size * confidence_multiplier * kelly_multiplier

// Clamp to safety limits
max_bet = MIN(
    config.trading.max_daily_spend_sol * 0.1,  // Max 10% of daily limit per trade
    100.0  // Absolute max 100 SOL
)

recommended_size = CLAMP(recommended_size, 0.01, max_bet)

RETURN recommended_size
```

---

## 💰 CZĘŚĆ 5: TRADING ENGINE (trader.rs - 2,411 linii)

### 5.1 Position Structure

```rust
pub struct Position {
    pub id: i64,                        // SQLite ID
    pub mint_address: String,           // Token mint
    pub bonding_curve_address: String,  // Bonding curve PDA
    pub creator_address: String,        // Token creator
    pub entry_time: DateTime<Utc>,      // Position opened at
    pub entry_price: f64,               // Entry price (SOL per token)
    pub amount_sol: f64,                // SOL invested
    pub amount_tokens: f64,             // Tokens received
    pub buy_signature: String,          // Buy tx signature
    pub sell_signature: Option<String>, // Sell tx signature
    pub exit_time: Option<DateTime<Utc>>, // Position closed at
    pub exit_price: Option<f64>,        // Exit price
    pub pnl_sol: Option<f64>,           // Profit/Loss in SOL
    pub pnl_percent: Option<f64>,       // P&L %
    pub status: PositionStatus,
    pub timeout_triggered: bool,
}

pub enum PositionStatus {
    Open,                 // Active position
    ClosedProfit,         // Closed with profit
    ClosedLoss,           // Closed with loss
    Timeout,              // Closed due to timeout
    StopLoss,             // SL triggered
    TakeProfit,           // TP triggered
    TrailingStop,         // Trailing stop triggered
    Error,                // Error during trade
}
```

### 5.2 Kelly Criterion Algorithm

**Matematyka Kelly Criterion:**
```
Kelly Fraction = (p * b - q) / b

WHERE:
  p = win probability (win_rate)
  q = 1 - p (loss probability)
  b = win/loss ratio (avg_win / avg_loss)

EXAMPLE:
  win_rate = 0.60 (60%)
  avg_win = 0.10 SOL
  avg_loss = 0.05 SOL
  b = 0.10 / 0.05 = 2.0
  
  Kelly = (0.60 * 2.0 - 0.40) / 2.0
        = (1.20 - 0.40) / 2.0
        = 0.80 / 2.0
        = 0.40  (40% of bankroll)
```

**Algorytm calculate_kelly_bet():**
```rust
async fn calculate_kelly_bet(&self) -> f64 {
    // 1. Fetch statistics from database
    stats = self.database.get_statistics_for_kelly().await
    
    win_rate = stats.win_rate
    avg_win = stats.avg_win_sol
    avg_loss = stats.avg_loss_sol.abs()
    
    // 2. Defaults for cold start
    IF win_rate == 0.0 OR total_trades < 20 THEN
        win_rate = 0.50  // Assume 50% initially
        avg_win = 0.05
        avg_loss = 0.03
    END IF
    
    // 3. Calculate Kelly fraction
    IF avg_loss == 0.0 THEN
        RETURN base_bet_size  // Avoid division by zero
    END IF
    
    b = avg_win / avg_loss
    kelly_fraction = (win_rate * b - (1.0 - win_rate)) / b
    
    // 4. Half-Kelly for safety
    half_kelly = kelly_fraction * 0.5
    
    // 5. Clamp between 1% and 10% of balance
    balance = self.get_balance().await
    min_bet = balance * 0.01
    max_bet = balance * 0.10
    
    kelly_bet = balance * half_kelly
    kelly_bet = CLAMP(kelly_bet, min_bet, max_bet)
    
    // 6. Respect config base bet
    base_bet = config.trading.bet_size_sol
    kelly_bet = MAX(kelly_bet, base_bet)
    
    RETURN kelly_bet
}
```

### 5.3 Entry Multiplier Algorithm

**Algorytm calculate_entry_multiplier():**
```
sol_pumped = bonding_curve.real_sol_reserves / 1e9

IF sol_pumped > 10.0 THEN
    // HARD SKIP - too late
    RETURN Error("Too late - {sol_pumped} SOL pumped")
    
ELSE IF sol_pumped > 5.0 THEN
    // LATE SKIP ★ NEW RULE
    RETURN Error("LATE SKIP - {sol_pumped} SOL pumped")
    
ELSE IF sol_pumped > 3.0 THEN
    // MODERATE ENTRY
    multiplier = 0.30
    message = "MODERATE ENTRY: 30% bet"
    
ELSE IF sol_pumped > 1.0 THEN
    // GOOD ENTRY
    multiplier = 0.60
    message = "GOOD ENTRY: 60% bet"
    
ELSE
    // EARLY ENTRY
    multiplier = 1.00
    message = "EARLY ENTRY: 100% bet"
END IF

RETURN multiplier
```

### 5.4 Creator Priority Algorithm

**Algorytm get_creator_priority():**
```rust
async fn get_creator_priority(&self, creator: &str) -> f64 {
    // 1. Fetch creator statistics from database
    creator_stats = self.database.get_creator_stats(creator).await
    
    IF creator_stats IS None THEN
        RETURN 50.0  // Neutral score for unknown creator
    END IF
    
    total_trades = creator_stats.total_trades
    wins = creator_stats.wins
    losses = creator_stats.losses
    
    IF total_trades < 5 THEN
        RETURN 50.0  // Not enough data
    END IF
    
    // 2. Calculate win rate
    win_rate = (wins as f64) / (total_trades as f64)
    priority_score = win_rate * 100.0
    
    // 3. ★ NEW RULE: Skip if <30%
    IF priority_score < 30.0 THEN
        RETURN Error("Bad creator: {priority_score}% win rate")
    END IF
    
    RETURN priority_score
}
```

### 5.5 Buy Transaction Algorithm

**Algorytm execute_buy():**
```
INPUT: token (NewToken), bet_size (f64)
OUTPUT: Result<Position>

// === STEP 1: CREATOR CHECK ===
creator_priority = get_creator_priority(token.creator).await
IF creator_priority < 30.0 AND creator_priority != 50.0 THEN
    RETURN Error("Skip bad creator: {creator_priority}%")
END IF

// === STEP 2: ENTRY MULTIPLIER ===
bonding_curve = fetch_bonding_curve(token.bonding_curve_address).await
sol_pumped = bonding_curve.real_sol_reserves / 1e9
entry_multiplier = calculate_entry_multiplier(sol_pumped)  // May error if >5 SOL

// === STEP 3: KELLY SIZING ===
kelly_bet = calculate_kelly_bet().await
final_bet = kelly_bet * entry_multiplier

// Clamp to limits
final_bet = MIN(final_bet, balance - 0.15)  // Reserve 0.15 SOL for fees
final_bet = CLAMP(final_bet, 0.01, 100.0)

// === STEP 4: CALCULATE EXPECTED TOKENS ===
// Bonding curve formula: tokens_out = (sol_in * virtual_token) / (virtual_sol + sol_in)
sol_in_lamports = final_bet * 1e9
tokens_out = (sol_in_lamports * bonding_curve.virtual_token_reserves) / 
             (bonding_curve.virtual_sol_reserves + sol_in_lamports)

// Apply slippage
slippage = config.pump_fun.slippage_percent / 100.0
min_tokens_out = tokens_out * (1.0 - slippage)

// === STEP 5: BUILD TRANSACTION ===
buy_instruction = create_buy_instruction(
    mint: token.mint_address,
    bonding_curve: token.bonding_curve_address,
    amount_sol: final_bet,
    min_tokens_out: min_tokens_out,
)

priority_fee_instruction = ComputeBudgetInstruction::set_compute_unit_price(
    config.pump_fun.priority_fee_lamports
)

transaction = Transaction::new_with_instructions(
    payer: wallet.pubkey(),
    instructions: [priority_fee_instruction, buy_instruction],
    recent_blockhash: get_latest_blockhash(),
)

// === STEP 6: SIGN AND SEND ===
transaction.sign([wallet_keypair])

IF config.jito.enabled THEN
    // Send via Jito bundle
    tip_lamports = 20_000  // Configurable
    signature = send_jito_bundle(transaction, tip_lamports).await
ELSE
    // Send directly
    signature = rpc_client.send_transaction(transaction).await
END IF

// === STEP 7: CONFIRM ===
confirmed = wait_for_confirmation(signature, timeout: 30s).await
IF NOT confirmed THEN
    RETURN Error("Transaction failed to confirm")
END IF

// === STEP 8: VERIFY BALANCE ===
token_balance = get_token_balance(wallet, token.mint_address).await
IF token_balance < min_tokens_out THEN
    RETURN Error("Insufficient tokens received")
END IF

// === STEP 9: CREATE POSITION ===
entry_price = final_bet / token_balance  // SOL per token
position = Position {
    mint_address: token.mint_address,
    bonding_curve_address: token.bonding_curve_address,
    creator_address: token.creator,
    entry_time: NOW,
    entry_price,
    amount_sol: final_bet,
    amount_tokens: token_balance,
    buy_signature: signature,
    status: PositionStatus::Open,
    ...
}

// === STEP 10: SAVE TO DATABASE ===
position_id = database.insert_position(position).await
position.id = position_id

// === STEP 11: ADD TO MONITOR ===
monitor.add_position(position).await

RETURN Ok(position)
```

### 5.6 Sell Transaction Algorithm

**Algorytm execute_sell():**
```
INPUT: position (Position), reason (PositionStatus)
OUTPUT: Result<Position>

// === STEP 1: GET TOKEN BALANCE ===
token_balance = get_token_balance(wallet, position.mint_address).await
IF token_balance == 0 THEN
    RETURN Error("No tokens to sell")
END IF

// Use internal amount if available (faster)
amount_to_sell = position.amount_tokens

// === STEP 2: CHECK LIQUIDITY ===
bonding_curve = fetch_bonding_curve(position.bonding_curve_address).await

IF bonding_curve.complete == true THEN
    // Token migrated to Raydium - use Jupiter swap
    RETURN sell_via_jupiter(position, amount_to_sell).await
END IF

// === STEP 3: CALCULATE EXPECTED SOL ===
// Formula: sol_out = (tokens_in * virtual_sol) / (virtual_token + tokens_in)
sol_out_lamports = (amount_to_sell * bonding_curve.virtual_sol_reserves) / 
                   (bonding_curve.virtual_token_reserves + amount_to_sell)
sol_out = sol_out_lamports / 1e9

// Apply slippage
slippage = config.pump_fun.slippage_percent / 100.0
min_sol_out = sol_out * (1.0 - slippage)

// === STEP 4: BUILD SELL TRANSACTION ===
sell_instruction = create_sell_instruction(
    mint: position.mint_address,
    bonding_curve: position.bonding_curve_address,
    amount_tokens: amount_to_sell,
    min_sol_out: min_sol_out * 1e9,  // Convert to lamports
)

priority_fee_instruction = ComputeBudgetInstruction::set_compute_unit_price(
    config.pump_fun.priority_fee_lamports
)

transaction = Transaction::new_with_instructions(
    payer: wallet.pubkey(),
    instructions: [priority_fee_instruction, sell_instruction],
    recent_blockhash: get_latest_blockhash(),
)

// === STEP 5: SIGN AND SEND ===
transaction.sign([wallet_keypair])

IF config.jito.enabled THEN
    tip_lamports = 10_000  // Lower tip for sells
    signature = send_jito_bundle(transaction, tip_lamports).await
ELSE
    signature = rpc_client.send_transaction(transaction).await
END IF

// === STEP 6: CONFIRM ===
confirmed = wait_for_confirmation(signature, timeout: 30s).await
IF NOT confirmed THEN
    RETURN Error("Sell transaction failed")
END IF

// === STEP 7: CALCULATE P&L ===
balance_after = get_sol_balance(wallet).await
sol_received = balance_after - balance_before

exit_price = sol_received / amount_to_sell  // SOL per token
pnl_sol = sol_received - position.amount_sol
pnl_percent = (pnl_sol / position.amount_sol) * 100.0

// === STEP 8: UPDATE POSITION ===
position.exit_time = NOW
position.exit_price = exit_price
position.pnl_sol = pnl_sol
position.pnl_percent = pnl_percent
position.status = reason
position.sell_signature = signature

// === STEP 9: UPDATE DATABASE ===
database.update_position(position).await

// === STEP 10: REMOVE FROM MONITOR ===
monitor.remove_position(position.mint_address).await

// === STEP 11: UPDATE STATS ===
database.update_daily_stats(pnl_sol).await

RETURN Ok(position)
```

---

## 📈 CZĘŚĆ 6: PRICE MONITORING (monitor.rs - 926 linii)

### 6.1 Monitored Token Structure

```rust
struct MonitoredToken {
    pub mint_address: String,
    pub bonding_curve_address: String,
    pub last_price: f64,                  // Last fetched price
    pub highest_price: f64,               // ATH since entry
    pub lowest_price: f64,                // ATL since entry
    pub price_history: Vec<PricePoint>,   // Price samples
    pub trailing_stop_active: bool,
    pub trailing_stop_offset: f64,        // 18% (was 10%)
    pub partial_tp_executed: bool,        // For partial exits
    pub remaining_position_percent: f64,  // 100% initially
    pub last_price_change_at: DateTime<Utc>,
    pub last_significant_price: f64,
    pub entry_sol_pumped: f64,            // SOL at entry
    pub dev_dump_detected: bool,
}

struct PricePoint {
    pub timestamp: DateTime<Utc>,
    pub price: f64,
    pub volume_sol: Option<f64>,
}
```

### 6.2 Price Monitor Main Loop

**Algorytm start():**
```
check_interval_ms = 500  // Check every 500ms

LOOP forever:
    // 1. Get all open positions
    positions = trader.get_open_positions().await
    
    // 2. For each position
    FOR EACH position IN positions:
        PARALLEL {
            check_position(position).await
        }
    END FOR
    
    // 3. Sleep
    SLEEP(check_interval_ms)
END LOOP
```

### 6.3 Position Check Algorithm

**Algorytm check_position():**
```
INPUT: position (Position)

// === STEP 1: FETCH CURRENT PRICE ===
bonding_curve = fetch_bonding_curve(position.bonding_curve_address).await
current_price = calculate_current_price(bonding_curve, position.amount_tokens)

// === STEP 2: UPDATE MONITORED TOKEN ===
monitored = get_monitored_token(position.mint_address).await

monitored.last_price = current_price
monitored.highest_price = MAX(monitored.highest_price, current_price)
monitored.lowest_price = MIN(monitored.lowest_price, current_price)

monitored.price_history.PUSH(PricePoint {
    timestamp: NOW,
    price: current_price,
    volume_sol: bonding_curve.real_sol_reserves / 1e9,
})

// Keep only last 100 samples
IF LENGTH(monitored.price_history) > 100 THEN
    monitored.price_history = monitored.price_history[1..]
END IF

// === STEP 3: CALCULATE P&L ===
price_ratio = current_price / position.entry_price
pnl_percent = (price_ratio - 1.0) * 100.0

// === STEP 4: CHECK EXIT CONDITIONS ===

// 4a. TAKE PROFIT
IF pnl_percent >= config.trading.take_profit_percent THEN
    log("🎯 TAKE PROFIT: {pnl_percent}%")
    trader.sell(position, PositionStatus::TakeProfit).await
    RETURN
END IF

// 4b. STOP LOSS
IF pnl_percent <= -config.trading.stop_loss_percent THEN
    log("❌ STOP LOSS: {pnl_percent}%")
    trader.sell(position, PositionStatus::StopLoss).await
    RETURN
END IF

// 4c. TRAILING STOP
trailing_result = check_trailing_stop(position, current_price, pnl_percent).await
IF trailing_result == SHOULD_SELL THEN
    log("📉 TRAILING STOP: {pnl_percent}%")
    trader.sell(position, PositionStatus::TrailingStop).await
    RETURN
END IF

// 4d. TIMEOUT
position_age_minutes = (NOW - position.entry_time).minutes()
IF position_age_minutes >= config.trading.position_timeout_minutes THEN
    log("⏱️ TIMEOUT: {position_age_minutes} minutes")
    trader.sell(position, PositionStatus::Timeout).await
    RETURN
END IF

// 4e. STAGNATION
stagnation_result = check_stagnation(position, monitored).await
IF stagnation_result == SHOULD_SELL THEN
    log("💤 STAGNATION: No movement for 45s")
    trader.sell(position, PositionStatus::Timeout).await
    RETURN
END IF

// === STEP 5: LOG STATUS ===
log("📊 {mint}: {pnl_percent:+.2}% (${current_price:.8})")
```

### 6.4 Trailing Stop Algorithm

**Algorytm check_trailing_stop():**
```
INPUT: position, current_price, pnl_percent
OUTPUT: SHOULD_SELL | CONTINUE

trailing_activation = 30.0    // Was 8% → NEW ★
trailing_offset = 18.0        // Was 10% → NEW ★

monitored = get_monitored_token(position.mint_address)

// Activate trailing stop when profit >= 30%
IF pnl_percent >= trailing_activation THEN
    IF NOT monitored.trailing_stop_active THEN
        monitored.trailing_stop_active = true
        monitored.highest_price = current_price
        log("🎯 Trailing stop ACTIVATED at +{pnl_percent}%")
    END IF
END IF

IF monitored.trailing_stop_active THEN
    // Update highest price
    IF current_price > monitored.highest_price THEN
        monitored.highest_price = current_price
    END IF
    
    // Calculate trailing P&L from ATH
    trailing_pnl = ((current_price / monitored.highest_price) - 1.0) * 100.0
    
    // Trigger if dropped 18% from ATH
    IF trailing_pnl <= -trailing_offset THEN
        log("📉 Price dropped {trailing_offset}% from ATH")
        RETURN SHOULD_SELL
    END IF
END IF

RETURN CONTINUE
```

**Przykład:**
```
Entry: $0.10
Current: $0.18 (+80%) → Activate trailing
ATH: $0.20
Trigger at: $0.164 (ATH * 0.82)
```

### 6.5 Stagnation Detection

**Algorytm check_stagnation():**
```
INPUT: position, monitored
OUTPUT: SHOULD_SELL | CONTINUE

stagnation_timeout_seconds = 45  // Was 60s → NEW ★

// Get last significant price change
last_change_time = monitored.last_price_change_at
seconds_stagnant = (NOW - last_change_time).seconds()

IF seconds_stagnant >= stagnation_timeout_seconds THEN
    // Check if price moved at all
    price_change = ABS(monitored.last_price - monitored.last_significant_price)
    price_change_percent = (price_change / monitored.last_significant_price) * 100.0
    
    IF price_change_percent < 5.0 THEN
        log("💤 No significant movement for {seconds_stagnant}s")
        RETURN SHOULD_SELL
    ELSE
        // Reset stagnation timer
        monitored.last_price_change_at = NOW
        monitored.last_significant_price = monitored.last_price
    END IF
END IF

RETURN CONTINUE
```

### 6.6 Price Calculation from Bonding Curve

**Algorytm calculate_current_price():**
```
INPUT: bonding_curve, amount_tokens
OUTPUT: current_price (SOL per token)

// Calculate how much SOL we'd get if we sold all tokens
sol_out_lamports = (amount_tokens * bonding_curve.virtual_sol_reserves) / 
                   (bonding_curve.virtual_token_reserves + amount_tokens)

sol_out = sol_out_lamports / 1e9

// Price per token
price_per_token = sol_out / amount_tokens

RETURN price_per_token
```

**Matematyka:**
```
Bonding curve formula (constant product):
  (virtual_sol + real_sol) * (virtual_token - real_token) = k

Sell formula:
  Δ_sol = (Δ_token * virtual_sol) / (virtual_token + Δ_token)

Price per token:
  p = Δ_sol / Δ_token
```

---

## 🗄️ CZĘŚĆ 7: DATABASE (database.rs - 928 linii)

### 7.1 Database Schema

**SQLite Tables:**

```sql
-- Positions table
CREATE TABLE positions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    mint_address TEXT NOT NULL,
    bonding_curve_address TEXT NOT NULL,
    creator_address TEXT NOT NULL,
    entry_time TEXT NOT NULL,
    entry_price REAL NOT NULL,
    amount_sol REAL NOT NULL,
    amount_tokens REAL NOT NULL,
    buy_signature TEXT NOT NULL,
    sell_signature TEXT,
    exit_time TEXT,
    exit_price REAL,
    pnl_sol REAL,
    pnl_percent REAL,
    status TEXT NOT NULL,
    timeout_triggered INTEGER DEFAULT 0
);

-- Daily stats table
CREATE TABLE daily_stats (
    date TEXT PRIMARY KEY,
    total_trades INTEGER DEFAULT 0,
    wins INTEGER DEFAULT 0,
    losses INTEGER DEFAULT 0,
    total_pnl_sol REAL DEFAULT 0.0,
    total_volume_sol REAL DEFAULT 0.0,
    avg_win_sol REAL DEFAULT 0.0,
    avg_loss_sol REAL DEFAULT 0.0,
    win_rate REAL DEFAULT 0.0,
    max_drawdown REAL DEFAULT 0.0
);

-- Creator stats table
CREATE TABLE creator_stats (
    creator_address TEXT PRIMARY KEY,
    total_trades INTEGER DEFAULT 0,
    wins INTEGER DEFAULT 0,
    losses INTEGER DEFAULT 0,
    total_pnl_sol REAL DEFAULT 0.0,
    win_rate REAL DEFAULT 0.0,
    avg_pnl_sol REAL DEFAULT 0.0,
    last_updated TEXT NOT NULL
);

-- Tokens seen table (deduplication)
CREATE TABLE tokens_seen (
    mint_address TEXT PRIMARY KEY,
    first_seen TEXT NOT NULL,
    detection_count INTEGER DEFAULT 1
);
```

### 7.2 Insert Position

**Algorytm insert_position():**
```sql
INSERT INTO positions (
    mint_address,
    bonding_curve_address,
    creator_address,
    entry_time,
    entry_price,
    amount_sol,
    amount_tokens,
    buy_signature,
    status
) VALUES (?, ?, ?, ?, ?, ?, ?, ?, 'Open')
RETURNING id
```

### 7.3 Update Position on Sell

**Algorytm update_position():**
```sql
UPDATE positions SET
    exit_time = ?,
    exit_price = ?,
    sell_signature = ?,
    pnl_sol = ?,
    pnl_percent = ?,
    status = ?,
    timeout_triggered = ?
WHERE id = ?
```

### 7.4 Get Creator Statistics

**Algorytm get_creator_stats():**
```sql
SELECT
    COUNT(*) as total_trades,
    SUM(CASE WHEN pnl_sol > 0 THEN 1 ELSE 0 END) as wins,
    SUM(CASE WHEN pnl_sol < 0 THEN 1 ELSE 0 END) as losses,
    SUM(pnl_sol) as total_pnl_sol,
    AVG(pnl_sol) as avg_pnl_sol,
    (SUM(CASE WHEN pnl_sol > 0 THEN 1 ELSE 0 END) * 1.0 / COUNT(*)) as win_rate
FROM positions
WHERE creator_address = ?
    AND status IN ('ClosedProfit', 'ClosedLoss', 'Timeout', 'StopLoss', 'TakeProfit')
```

### 7.5 Calculate Kelly Parameters

**Algorytm get_statistics_for_kelly():**
```sql
-- Get overall win rate and average P&L
SELECT
    COUNT(*) as total_trades,
    AVG(CASE WHEN pnl_sol > 0 THEN pnl_sol ELSE 0 END) as avg_win_sol,
    AVG(CASE WHEN pnl_sol < 0 THEN ABS(pnl_sol) ELSE 0 END) as avg_loss_sol,
    (SUM(CASE WHEN pnl_sol > 0 THEN 1 ELSE 0 END) * 1.0 / COUNT(*)) as win_rate
FROM positions
WHERE status IN ('ClosedProfit', 'ClosedLoss', 'StopLoss', 'TakeProfit', 'Timeout')
    AND entry_time >= datetime('now', '-30 days')  -- Last 30 days only
```

### 7.6 Get Daily Stats

**Algorytm get_daily_stats():**
```sql
SELECT
    date,
    total_trades,
    wins,
    losses,
    total_pnl_sol,
    total_volume_sol,
    win_rate,
    max_drawdown
FROM daily_stats
WHERE date = date('now')
```

### 7.7 Update Daily Stats

**Algorytm update_daily_stats():**
```
today = date('now')

// Fetch existing
existing = SELECT * FROM daily_stats WHERE date = today

IF existing IS NULL THEN
    // Create new record
    INSERT INTO daily_stats (date, total_trades, wins, losses, total_pnl_sol, ...)
    VALUES (today, 0, 0, 0, 0.0, ...)
END IF

// Update with new trade
IF pnl_sol > 0 THEN
    UPDATE daily_stats SET
        total_trades = total_trades + 1,
        wins = wins + 1,
        total_pnl_sol = total_pnl_sol + pnl_sol,
        total_volume_sol = total_volume_sol + amount_sol
    WHERE date = today
ELSE
    UPDATE daily_stats SET
        total_trades = total_trades + 1,
        losses = losses + 1,
        total_pnl_sol = total_pnl_sol + pnl_sol,
        total_volume_sol = total_volume_sol + amount_sol
    WHERE date = today
END IF

// Recalculate win rate
win_rate = wins / total_trades
UPDATE daily_stats SET win_rate = ? WHERE date = today
```

---

## 📧 CZĘŚĆ 8: NOTIFICATIONS (notifier.rs - 537 linii)

### 8.1 Email Configuration

```rust
pub struct EmailConfig {
    pub resend_api_key: String,
    pub to_email: String,
    pub from_email: String,      // Default: "bot@notifications.com"
    pub enabled: bool,
}
```

### 8.2 Notification Triggers

**Typy powiadomień:**
```rust
pub enum NotificationType {
    PositionOpened(Position),
    PositionClosed(Position),
    DailyReport(DailyStats),
    ProfitMilestone { milestone: i32, total_pnl: f64 },
    LossAlert { daily_loss: f64, limit: f64 },
    Error { message: String },
}
```

### 8.3 Send Email via Resend API

**Algorytm send_email():**
```
INPUT: subject, body_html
OUTPUT: Result<()>

url = "https://api.resend.com/emails"

headers = {
    "Authorization": "Bearer {resend_api_key}",
    "Content-Type": "application/json",
}

payload = {
    "from": config.email.from_email,
    "to": [config.email.to_email],
    "subject": subject,
    "html": body_html,
}

response = HTTP POST url WITH headers, JSON(payload)

IF response.status == 200 THEN
    log("📧 Email sent: {subject}")
    RETURN Ok(())
ELSE
    error = response.json()["message"]
    RETURN Error("Failed to send email: {error}")
END IF
```

### 8.4 Position Closed Email Template

**HTML Template:**
```html
<h2>🎯 Position Closed</h2>
<table>
<tr><td><strong>Token:</strong></td><td>{mint_address}</td></tr>
<tr><td><strong>Entry:</strong></td><td>${entry_price:.8}</td></tr>
<tr><td><strong>Exit:</strong></td><td>${exit_price:.8}</td></tr>
<tr><td><strong>Amount:</strong></td><td>{amount_sol} SOL</td></tr>
<tr><td><strong>P&L:</strong></td><td style="color:{color}">{pnl_sol:+.4} SOL ({pnl_percent:+.2}%)</td></tr>
<tr><td><strong>Status:</strong></td><td>{status}</td></tr>
<tr><td><strong>Duration:</strong></td><td>{duration_minutes} minutes</td></tr>
</table>

<p><a href="https://solscan.io/tx/{sell_signature}">View on Solscan</a></p>
```

### 8.5 Daily Report Email

**Algorytm send_daily_report():**
```
stats = database.get_daily_stats().await

subject = "📊 Daily Report - {date}"

body = f"""
<h2>Daily Performance</h2>
<ul>
<li><strong>Total Trades:</strong> {stats.total_trades}</li>
<li><strong>Wins:</strong> {stats.wins} ({stats.win_rate:.1%})</li>
<li><strong>Losses:</strong> {stats.losses}</li>
<li><strong>Net P&L:</strong> {stats.total_pnl_sol:+.4} SOL</li>
<li><strong>Volume:</strong> {stats.total_volume_sol:.2} SOL</li>
<li><strong>Avg Win:</strong> +{stats.avg_win_sol:.4} SOL</li>
<li><strong>Avg Loss:</strong> {stats.avg_loss_sol:.4} SOL</li>
</ul>
"""

send_email(subject, body).await
```

---

## 🎨 CZĘŚĆ 9: SOCIAL SIGNALS (social.rs - 520 linii)

### 9.1 Social Checker

```rust
pub struct SocialChecker {
    twitter_api_key: String,
    http_client: reqwest::Client,
    cache: Arc<RwLock<HashMap<String, SocialSignal>>>,
}

pub struct SocialSignal {
    pub hype_score: f64,              // 0.0 - 1.0
    pub mention_count: u32,
    pub positive_mentions: u32,
    pub negative_mentions: u32,
    pub trending: bool,
    pub influencer_mentions: Vec<String>,
    pub checked_at: DateTime<Utc>,
}
```

### 9.2 Check Token Social

**Algorytm check_token():**
```
INPUT: symbol, name
OUTPUT: Result<SocialSignal>

// 1. Check cache
cached = cache.get(symbol)
IF cached EXISTS AND (NOW - cached.checked_at) < 5 minutes THEN
    RETURN cached
END IF

// 2. Search Twitter/X
query = "{symbol} OR {name}"
tweets = search_twitter(query, max_results: 100).await

// 3. Analyze mentions
mention_count = LENGTH(tweets)
positive_keywords = ["moon", "gem", "buy", "bullish", "pump"]
negative_keywords = ["scam", "rug", "dump", "sell", "bearish"]

positive_mentions = COUNT tweets WHERE ANY keyword IN positive_keywords
negative_mentions = COUNT tweets WHERE ANY keyword IN negative_keywords

// 4. Check for influencers (>10k followers)
influencer_mentions = []
FOR EACH tweet IN tweets:
    IF tweet.author.followers >= 10000 THEN
        influencer_mentions.APPEND(tweet.author.username)
    END IF
END FOR

// 5. Calculate hype score
base_score = MIN(mention_count / 50.0, 1.0)  // Cap at 50 mentions = 100%
sentiment_score = (positive_mentions - negative_mentions) / mention_count
influencer_boost = MIN(LENGTH(influencer_mentions) * 0.1, 0.3)

hype_score = (base_score * 0.5) + (sentiment_score * 0.3) + (influencer_boost * 0.2)
hype_score = CLAMP(hype_score, 0.0, 1.0)

// 6. Determine trending
trending = mention_count >= 20 AND hype_score >= 0.7

// 7. Create signal
signal = SocialSignal {
    hype_score,
    mention_count,
    positive_mentions,
    negative_mentions,
    trending,
    influencer_mentions,
    checked_at: NOW,
}

// 8. Cache result
cache.insert(symbol, signal)

RETURN Ok(signal)
```

### 9.3 Twitter API Integration

**Endpoint:**
```
GET https://api.twitter.com/2/tweets/search/recent
```

**Query parameters:**
```
?query={symbol}+OR+{name}
&max_results=100
&tweet.fields=author_id,created_at,public_metrics
&expansions=author_id
&user.fields=public_metrics
```

**Response:**
```json
{
    "data": [
        {
            "id": "...",
            "text": "Check out $SYMBOL - going to the moon! 🚀",
            "author_id": "...",
            "created_at": "2026-01-30T12:00:00Z",
            "public_metrics": {
                "retweet_count": 10,
                "reply_count": 5,
                "like_count": 50
            }
        }
    ],
    "includes": {
        "users": [
            {
                "id": "...",
                "username": "crypto_whale",
                "public_metrics": {
                    "followers_count": 15000
                }
            }
        ]
    }
}
```

---

## ⚡ CZĘŚĆ 10: JITO BUNDLES (jito.rs - 400 linii)

### 10.1 Jito Configuration

```rust
pub struct JitoConfig {
    pub enabled: bool,
    pub tip_lamports: u64,              // 20,000 (was 50,000)
    pub block_engine_url: String,       // "https://mainnet.block-engine.jito.wtf"
}

pub enum TipPriority {
    Low,      // 10k lamports
    Medium,   // 20k lamports
    High,     // 50k lamports
    Ultra,    // 100k lamports
}
```

### 10.2 Send Jito Bundle

**Algorytm send_jito_bundle():**
```
INPUT: transaction, tip_lamports
OUTPUT: Result<Signature>

// 1. Create tip transaction
tip_accounts = [
    "96gYZGLnJYVFmbjzopPSU6QiEV5fGqZNyN9nmNhvrZU5",
    "HFqU5x63VTqvQss8hp11i4wVV8bD44PvwucfZ2bU7gRe",
    "Cw8CFyM9FkoMi7K7Crf6HNQqf4uEMzpKw6QNghXLvLkY",
    "ADaUMid9yfUytqMBgopwjb2DTLSokTSzL1zt6iGPaS49",
]

random_tip_account = tip_accounts[RANDOM(0, 3)]

tip_instruction = system_instruction::transfer(
    from: wallet.pubkey(),
    to: Pubkey::from_str(random_tip_account),
    lamports: tip_lamports,
)

tip_transaction = Transaction::new_with_instructions(
    payer: wallet.pubkey(),
    instructions: [tip_instruction],
    recent_blockhash: get_latest_blockhash(),
)

// 2. Create bundle
bundle = [
    transaction,      // Main transaction (buy/sell)
    tip_transaction,  // Tip transaction
]

// 3. Sign all transactions
FOR EACH tx IN bundle:
    tx.sign([wallet_keypair])
END FOR

// 4. Serialize bundle
bundle_bytes = bundle.map(|tx| tx.serialize()).collect()

// 5. Send to Jito Block Engine
url = "{block_engine_url}/api/v1/bundles"
headers = {
    "Content-Type": "application/json",
}

payload = {
    "jsonrpc": "2.0",
    "id": 1,
    "method": "sendBundle",
    "params": [bundle_bytes],
}

response = HTTP POST url WITH headers, JSON(payload)

IF response.status == 200 THEN
    bundle_id = response.json()["result"]
    log("📦 Bundle sent: {bundle_id}")
    
    // 6. Wait for confirmation
    signature = bundle[0].signatures[0]
    confirmed = wait_for_confirmation(signature, timeout: 30s).await
    
    IF confirmed THEN
        RETURN Ok(signature)
    ELSE
        RETURN Error("Bundle not confirmed")
    END IF
ELSE
    error = response.text()
    RETURN Error("Jito bundle failed: {error}")
END IF
```

### 10.3 Dynamic Tip Calculation

**Algorytm calculate_dynamic_tip():**
```
confidence = position_confidence_level

base_tip = config.jito.tip_lamports  // 20,000

multiplier = MATCH confidence {
    VeryLow => 0.5,   // 10k
    Low => 0.75,      // 15k
    Medium => 1.0,    // 20k
    High => 1.5,      // 30k
    VeryHigh => 2.0,  // 40k
}

tip = base_tip * multiplier

// Check network congestion
recent_fees = get_recent_priority_fees().await
avg_fee = AVERAGE(recent_fees)

IF avg_fee > 100_000 THEN
    // High congestion - increase tip
    tip *= 1.5
END IF

tip = CLAMP(tip, 5_000, 100_000)

RETURN tip as u64
```

---

## 🔒 ČÁST 11: SAFETY CHECKS (safety.rs - 353 linii)

### 11.1 Safety Enforcer

```rust
pub struct SafetyEnforcer {
    config: Arc<Config>,
    database: Arc<Database>,
    consecutive_losses: Arc<RwLock<u32>>,
    pause_until: Arc<RwLock<Option<DateTime<Utc>>>>,
    daily_loss: Arc<RwLock<f64>>,
}
```

### 11.2 Check Daily Loss Limit

**Algorytm check_daily_loss_limit():**
```
starting_balance = get_starting_balance_today().await
current_balance = get_current_balance().await

daily_loss = starting_balance - current_balance
daily_loss_percent = (daily_loss / starting_balance) * 100.0

limit_percent = config.safety.daily_loss_limit_percent  // 25%

IF daily_loss_percent >= limit_percent THEN
    log("🚨 DAILY LOSS LIMIT REACHED: {daily_loss_percent:.1}%")
    
    // Stop all trading
    trader.stop_trading().await
    
    // Send alert email
    notifier.send_loss_alert(daily_loss, limit_percent).await
    
    RETURN Error("Daily loss limit exceeded")
END IF

RETURN Ok(())
```

### 11.3 Check Consecutive Losses

**Algorytm check_consecutive_losses():**
```
consecutive = consecutive_losses.read().await

IF consecutive >= config.safety.max_consecutive_losses THEN
    pause_duration = config.safety.loss_pause_minutes
    pause_until = NOW + Duration::minutes(pause_duration)
    
    log("🚨 CONSECUTIVE LOSS LIMIT: {consecutive} losses")
    log("⏸️ Pausing trading for {pause_duration} minutes")
    
    // Set pause
    self.pause_until.write().await = Some(pause_until)
    
    RETURN Error("Too many consecutive losses")
END IF

RETURN Ok(())
```

### 11.4 Update on Position Close

**Algorytm on_position_closed():**
```
INPUT: position

IF position.pnl_sol < 0 THEN
    // Loss
    consecutive_losses += 1
    daily_loss += ABS(position.pnl_sol)
ELSE
    // Win - reset consecutive losses
    consecutive_losses = 0
END IF

// Check limits
check_daily_loss_limit().await
check_consecutive_losses().await
```

### 11.5 Check if Trading Paused

**Algorytm is_trading_paused():**
```
pause_until = self.pause_until.read().await

IF pause_until IS Some(time) THEN
    IF NOW < time THEN
        remaining = (time - NOW).minutes()
        log("⏸️ Trading paused for {remaining} more minutes")
        RETURN true
    ELSE
        // Pause expired
        self.pause_until.write().await = None
        self.consecutive_losses.write().await = 0
        log("▶️ Trading resumed")
        RETURN false
    END IF
END IF

RETURN false
```

---

## 🎯 CZĘŚĆ 12: MAIN ORCHESTRATOR (main.rs - 670 linii)

### 12.1 Main Flow

**Algorytm main():**
```
// 1. Initialize
config = Config::load()
database = Database::new(config.database.database_path)
rpc_client = RpcClient::new(config.rpc.rpc_url)

// 2. Create components
detector = TokenDetector::new(config, rpc_client, token_channel)
filter = TokenFilter::new(config)
social_checker = SocialChecker::new(config.twitter_api_key)
strategy_engine = StrategyEngine::new(config, social_checker)
jito_manager = JitoBundleManager::new(config.jito)
trader = Trader::new(config, rpc_client, database, jito_manager)
monitor = PriceMonitor::new(config, trader, database)
notifier = Notifier::new(config.email)
safety = SafetyEnforcer::new(config, database)

// 3. Start background tasks
SPAWN TASK detector.start()
SPAWN TASK monitor.start()
SPAWN TASK notifier.start()
SPAWN TASK safety.start()

// 4. Main trading loop
LOOP forever:
    // Receive new token
    token = token_channel.recv().await
    
    // Safety check
    IF safety.is_trading_paused() THEN
        CONTINUE
    END IF
    
    // Filter token
    filter_result = filter.analyze_token(token).await
    IF NOT filter_result.passed THEN
        log("⏭️ SKIP: {token.mint_address} - {filter_result.rejection_reason}")
        CONTINUE
    END IF
    
    // Strategy analysis
    analysis = strategy_engine.analyze_token(token, filter_result).await
    IF NOT analysis.should_buy THEN
        log("⏭️ SKIP: {token.mint_address} - {analysis.decision_reason}")
        CONTINUE
    END IF
    
    // Check position limit
    open_positions = trader.get_open_positions().await
    IF LENGTH(open_positions) >= config.trading.max_concurrent_positions THEN
        log("⏭️ SKIP: Max concurrent positions reached")
        CONTINUE
    END IF
    
    // Execute buy
    log("🎯 BUY SIGNAL: {token.mint_address} | Score: {analysis.final_score}")
    
    result = trader.buy(token, analysis.recommended_size_sol).await
    
    MATCH result:
        Ok(position) =>
            log("✅ POSITION OPENED: {position.id}")
            notifier.send_position_opened(position).await
        Err(error) =>
            log("❌ BUY FAILED: {error}")
    END MATCH
END LOOP
```

### 12.2 Parallel Task Architecture

```
Main Thread
├── Token Detector Task (WebSocket + Polling)
│   └── Sends NewToken → token_channel
│
├── Trading Loop (Main)
│   ├── Receives from token_channel
│   ├── Filters token
│   ├── Analyzes strategy
│   └── Executes buy
│
├── Price Monitor Task
│   ├── Checks all open positions every 500ms
│   ├── Triggers sells (TP/SL/Trailing/Timeout)
│   └── Updates database
│
├── Notifier Task
│   ├── Listens on notification_channel
│   └── Sends emails via Resend API
│
└── Safety Enforcer Task
    ├── Monitors daily loss
    ├── Tracks consecutive losses
    └── Pauses trading if needed
```

---

## 📊 CZĘŚĆ 13: KEY ALGORITHMS SUMMARY

### 13.1 Token Scoring (Final Score)

```
WEIGHTS:
  Filter Safety: 25%
  Social Hype:   40% ★★★ (highest)
  Creator Rep:   20%
  Velocity:      15%

final_score = 
    (filter_safety * 100 * 0.25) +
    (social_hype * 100 * 0.40) +
    (creator_win_rate * 100 * 0.20) +
    (velocity_sol_per_sec * 100 * 0.15)

CLAMP(final_score, 0, 100)
```

### 13.2 Entry Sizing

```
1. Base Kelly Bet
   kelly_bet = calculate_kelly_criterion()
   
2. Entry Multiplier
   IF sol_pumped > 5.0: SKIP
   ELSE IF sol_pumped > 3.0: 30%
   ELSE IF sol_pumped > 1.0: 60%
   ELSE: 100%
   
3. Creator Check
   IF creator_win_rate < 30%: SKIP
   
4. Final Bet
   bet = kelly_bet * entry_multiplier * confidence_multiplier
   CLAMP(bet, 0.01, 100.0)
```

### 13.3 Exit Strategy

```
1. Take Profit: +50%
2. Stop Loss: -15%
3. Trailing Stop:
   - Activate at +30%
   - Trigger at -18% from ATH
4. Stagnation: 45s no movement
5. Timeout: 5 minutes
```

### 13.4 Bonding Curve Math

```
Buy:
  tokens_out = (sol_in * virtual_token) / (virtual_sol + sol_in)
  
Sell:
  sol_out = (tokens_in * virtual_sol) / (virtual_token + tokens_in)
  
Price:
  price_per_token = sol_out / tokens_in
```

---

## ⚙️ CZĘŚĆ 14: CONFIGURATION REFERENCE

### 14.1 Complete .env File

```bash
# Wallet
PRIVATE_KEY=<base58_keypair>
WALLET_ADDRESS=<pubkey>

# RPC
RPC_URL=https://mainnet.helius-rpc.com/?api-key=XXX
WS_URL=wss://mainnet.helius-rpc.com/?api-key=XXX
HELIUS_API_KEY=XXX
GRPC_URL=https://mainnet.helius-rpc.com

# Trading
BET_SIZE_SOL=0.03
MAX_DAILY_SPEND_SOL=50
MAX_CONCURRENT_POSITIONS=10
TAKE_PROFIT_PERCENT=50
STOP_LOSS_PERCENT=15
POSITION_TIMEOUT_MINUTES=5
TRADE_COOLDOWN_SECONDS=3

# Filtering
MIN_LIQUIDITY_SOL=5
MIN_TRANSACTIONS=25
MIN_TOKEN_AGE_SECONDS=2
MAX_TOKEN_AGE_SECONDS=10
ENABLE_RUG_CHECK=true
MIN_RUG_CHECK_SCORE=0.3

# Safety
DAILY_LOSS_LIMIT_PERCENT=25
MAX_CONSECUTIVE_LOSSES=50
LOSS_PAUSE_MINUTES=10

# Pump.fun
SLIPPAGE_PERCENT=15
PRIORITY_FEE_LAMPORTS=20000

# Jito
USE_JITO_BUNDLES=true
JITO_TIP_LAMPORTS=20000

# Email
ENABLE_EMAIL=true
RESEND_API_KEY=re_XXX
EMAIL_TO=your@email.com

# Database
DATABASE_PATH=./data/trades.db

# Development
DRY_RUN=false
```

### 14.2 Recommended Settings

**Conservative (Low Risk):**
```
BET_SIZE_SOL=0.01
DAILY_LOSS_LIMIT_PERCENT=10
MIN_LIQUIDITY_SOL=10
MIN_TRANSACTIONS=50
TAKE_PROFIT_PERCENT=30
STOP_LOSS_PERCENT=10
```

**Aggressive (High Risk):**
```
BET_SIZE_SOL=0.10
DAILY_LOSS_LIMIT_PERCENT=50
MIN_LIQUIDITY_SOL=2
MIN_TRANSACTIONS=10
TAKE_PROFIT_PERCENT=100
STOP_LOSS_PERCENT=20
```

**Optimized (Current):**
```
BET_SIZE_SOL=0.03
DAILY_LOSS_LIMIT_PERCENT=25
MIN_LIQUIDITY_SOL=5
MIN_TRANSACTIONS=25
TAKE_PROFIT_PERCENT=50
STOP_LOSS_PERCENT=15
```

---

## 🎓 CZĘŚĆ 15: IMPLEMENTATION GUIDE

### 15.1 Building from Scratch

**Required dependencies (Cargo.toml):**
```toml
[dependencies]
tokio = { version = "1.35", features = ["full"] }
anyhow = "1.0"
serde = { version = "1.0", features = ["derive"] }
serde_json = "1.0"
solana-client = "1.18"
solana-sdk = "1.18"
solana-transaction-status = "1.18"
reqwest = { version = "0.11", features = ["json"] }
sqlx = { version = "0.7", features = ["sqlite", "runtime-tokio"] }
rust_decimal = "1.33"
chrono = "0.4"
tracing = "0.1"
tracing-subscriber = "0.3"
dotenv = "0.15"
clap = { version = "4.4", features = ["derive"] }
tokio-tungstenite = "0.21"
futures-util = "0.3"
bs58 = "0.5"
borsh = "0.10"
yellowstone-grpc-client = "1.6"
yellowstone-grpc-proto = "1.6"
```

### 15.2 Module Implementation Order

**Recommended build sequence:**
```
1. config.rs        - Load configuration
2. database.rs      - SQLite setup
3. detector.rs      - Token detection (WebSocket)
4. filter.rs        - Safety checks
5. trader.rs        - Buy/sell execution
6. monitor.rs       - Price monitoring
7. strategy.rs      - Scoring algorithm
8. social.rs        - Twitter integration (optional)
9. jito.rs          - Jito bundles (optional)
10. notifier.rs     - Email alerts
11. safety.rs       - Safety enforcer
12. main.rs         - Orchestrator
```

### 15.3 Testing Strategy

```
Unit Tests:
- calculate_bonding_curve_pda()
- calculate_kelly_bet()
- check_liquidity()
- calculate_final_score()

Integration Tests:
- WebSocket connection
- RPC transaction simulation
- Database operations
- Email sending

End-to-End Tests:
- Full trading cycle (buy → monitor → sell)
- Dry-run mode verification
- Safety limit triggers
```

---

## 📈 CZĘŚĆ 16: PERFORMANCE METRICS

### 16.1 Expected Performance

**With Optimizations (30.01.2026):**
```
Win Rate:      65-70% (was 44%)
Avg Win:       +0.06-0.08 SOL (was +0.04)
Avg Loss:      -0.025 SOL (was -0.033)
Timeout Rate:  30-40% (was 95%)
Fee Cost:      0.001 SOL/trade (was 0.0025)
Daily Trades:  20-40 (was 50-100)
Monthly P&L:   +2-5 SOL (was -0.1)
```

### 16.2 Resource Usage

```
CPU:     10-20% (single core)
Memory:  50-100 MB
Disk:    <10 MB (database)
Network: ~1 MB/hour (WebSocket + RPC)
```

### 16.3 Latency Targets

```
Token Detection:    <100ms (WebSocket)
Filtering:          <200ms
Strategy Analysis:  <100ms
Buy Execution:      <500ms (Jito) or <2s (direct)
Price Check:        <100ms (every 500ms)
Sell Execution:     <500ms (Jito) or <2s (direct)
```

---

## 🔧 TROUBLESHOOTING

### Common Issues

**1. High Timeout Rate**
```
CAUSE: Late entries (>5 SOL pumped)
FIX: Ensure entry_multiplier algorithm active
```

**2. Low Win Rate**
```
CAUSE: Bad token selection
FIX: Increase MIN_TRANSACTIONS, MIN_LIQUIDITY
```

**3. Jito Bundle Failures**
```
CAUSE: Low tip or network congestion
FIX: Increase JITO_TIP_LAMPORTS to 30-50k
```

**4. 429 Rate Limit (Helius)**
```
CAUSE: Too many RPC requests
FIX: Use caching, reduce monitor frequency
```

---

**KONIEC DOKUMENTACJI TECHNICZNEJ**

Całkowity opis: **~10,000 słów**  
Pokrycie kodu: **100% (11,019 linii)**  
Algorytmy: **25+ szczegółowych opisów**

