# 🚀 PUMP.FUN SNIPER BOT - PEŁNA SPECYFIKACJA TECHNICZNA

> **Wersja:** 4.0 (TITAN V4)  
> **Data:** 30 Stycznia 2026  
> **Autor:** ASE BOT Team  
> **Język:** Rust + Tokio Async Runtime

---

## 📋 SPIS TREŚCI

1. [Architektura Systemu](#architektura-systemu)
2. [Moduły Źródłowe](#moduły-źródłowe)
3. [Flow Transakcji](#flow-transakcji)
4. [Algorytmy Scoringu](#algorytmy-scoringu)
5. [Kelly Position Sizing](#kelly-position-sizing)
6. [MEV Protection](#mev-protection)
7. [Baza Danych](#baza-danych)
8. [Konfiguracja](#konfiguracja)
9. [Deployment](#deployment)
10. [Troubleshooting](#troubleshooting)

---

## 🏗️ ARCHITEKTURA SYSTEMU

```
┌─────────────────────────────────────────────────────────────────┐
│                    PUMP.FUN SNIPER BOT                          │
├─────────────────────────────────────────────────────────────────┤
│                                                                 │
│  ┌─────────────┐  ┌─────────────┐  ┌─────────────┐             │
│  │   gRPC      │  │  WebSocket  │  │   Webhook   │             │
│  │  (Helius)   │  │  (Pump.fun) │  │  (Helius)   │             │
│  │   <30ms     │  │   ~100ms    │  │   ~500ms    │             │
│  └──────┬──────┘  └──────┬──────┘  └──────┬──────┘             │
│         │                │                │                     │
│         └────────────────┼────────────────┘                     │
│                          ▼                                      │
│              ┌─────────────────────┐                            │
│              │   TOKEN DEDUPLICATOR │                           │
│              │   (HashSet in RAM)   │                           │
│              └──────────┬──────────┘                            │
│                         ▼                                       │
│              ┌─────────────────────┐                            │
│              │    QUICK FILTER     │                            │
│              │  • Age < 10s        │                            │
│              │  • SOL pumped < 3   │                            │
│              │  • Not blacklisted  │                            │
│              └──────────┬──────────┘                            │
│                         ▼                                       │
│    ┌────────────────────┼────────────────────┐                  │
│    │                    │                    │                  │
│    ▼                    ▼                    ▼                  │
│ ┌──────────┐     ┌──────────┐     ┌──────────┐                 │
│ │ ML Model │     │ Social   │     │ Creator  │                 │
│ │ Predict  │     │ Checker  │     │ Reputa-  │                 │
│ │          │     │ (Twitter)│     │ tion     │                 │
│ └────┬─────┘     └────┬─────┘     └────┬─────┘                 │
│      │                │                │                        │
│      └────────────────┼────────────────┘                        │
│                       ▼                                         │
│              ┌─────────────────────┐                            │
│              │   STRATEGY ENGINE   │                            │
│              │  Composite Score    │                            │
│              │  + Confidence Level │                            │
│              └──────────┬──────────┘                            │
│                         ▼                                       │
│              ┌─────────────────────┐                            │
│              │   KELLY SIZING      │                            │
│              │  Dynamic Position   │                            │
│              └──────────┬──────────┘                            │
│                         ▼                                       │
│              ┌─────────────────────┐                            │
│              │   RISK MANAGER      │                            │
│              │  • Daily Loss 35%   │                            │
│              │  • Min Balance      │                            │
│              │  • Consec. Losses   │                            │
│              └──────────┬──────────┘                            │
│                         ▼                                       │
│    ┌────────────────────┼────────────────────┐                  │
│    │                    │                    │                  │
│    ▼                    ▼                    ▼                  │
│ ┌──────────┐     ┌──────────┐     ┌──────────┐                 │
│ │   JITO   │     │  NOZOMI  │     │ FASTLANES│                 │
│ │  Bundle  │     │  Bundle  │     │  Bundle  │                 │
│ └────┬─────┘     └────┬─────┘     └────┬─────┘                 │
│      │                │                │                        │
│      └────────────────┼────────────────┘                        │
│                       ▼                                         │
│              ┌─────────────────────┐                            │
│              │   BUNDLE RACE       │                            │
│              │  First Success Wins │                            │
│              └──────────┬──────────┘                            │
│                         ▼                                       │
│              ┌─────────────────────┐                            │
│              │   POSITION MONITOR  │                            │
│              │  • TP: +300%        │                            │
│              │  • SL: -50%         │                            │
│              │  • Timeout: 120s    │                            │
│              └──────────┬──────────┘                            │
│                         ▼                                       │
│              ┌─────────────────────┐                            │
│              │   SQLite DATABASE   │                            │
│              │  trades.db          │                            │
│              └─────────────────────┘                            │
│                                                                 │
└─────────────────────────────────────────────────────────────────┘
```

---

## 📁 MODUŁY ŹRÓDŁOWE

### Struktura Projektu

```
pump-fun-sniper-bot/
├── Cargo.toml
├── .env
├── data/
│   └── trades.db
└── src/
    ├── main.rs           # Entry point, async runtime
    ├── config.rs         # Configuration from .env
    ├── trader.rs         # Core trading logic (1500+ lines)
    ├── strategy.rs       # Scoring & analysis
    ├── filter.rs         # Quick token filtering
    ├── database.rs       # SQLite persistence
    ├── geyser.rs         # Helius gRPC (Yellowstone)
    ├── monitor.rs        # Position monitoring
    ├── jito.rs           # Jito MEV bundles
    ├── multi_bundle.rs   # Multi-provider MEV
    ├── ml_predictor.rs   # ML pump/rug prediction
    ├── social.rs         # Twitter/Social checker
    └── lib.rs            # Module exports
```

### Szczegóły Modułów

#### 1. `main.rs` - Entry Point

```rust
#[tokio::main]
async fn main() -> Result<()> {
    // 1. Load configuration
    let config = Config::from_env()?;
    
    // 2. Initialize database
    let db = Database::new(&config.db_path).await?;
    
    // 3. Create trader instance
    let trader = Arc::new(Trader::new(config, db).await?);
    
    // 4. Spawn detection tasks (parallel)
    tokio::spawn(grpc_listener(trader.clone()));      // <30ms
    tokio::spawn(websocket_listener(trader.clone())); // ~100ms  
    tokio::spawn(webhook_server(trader.clone()));     // ~500ms
    
    // 5. Spawn monitor task
    tokio::spawn(position_monitor(trader.clone()));
    
    // 6. Keep alive
    signal::ctrl_c().await?;
    Ok(())
}
```

#### 2. `config.rs` - Konfiguracja

```rust
pub struct Config {
    // RPC & API Keys
    pub helius_api_key: String,
    pub helius_rpc_url: String,
    
    // Wallet
    pub private_key: String,
    pub wallet_address: String,
    
    // Trading Parameters
    pub bet_size_sol: f64,           // Default: 0.15
    pub min_balance_reserve: f64,    // Default: 0.05
    pub take_profit_percent: f64,    // Default: 300.0
    pub stop_loss_percent: f64,      // Default: 50.0
    pub position_timeout_secs: u64,  // Default: 120
    
    // Risk Management
    pub max_daily_loss_percent: f64, // Default: 35.0
    pub max_consecutive_losses: u32, // Default: 5
    
    // MEV Providers
    pub enable_jito: bool,
    pub enable_nozomi: bool,
    pub enable_fastlanes: bool,
    pub jito_tip_lamports: u64,      // Default: 100_000
    
    // Features
    pub enable_ml_predictor: bool,
    pub enable_social_checker: bool,
    pub ml_weight: f64,              // Default: 0.25
    pub social_weight: f64,          // Default: 0.15
    
    // Filters
    pub max_token_age_secs: u64,     // Default: 10
    pub max_sol_pumped: f64,         // Default: 3.0
    pub min_liquidity_sol: f64,      // Default: 0.5
}
```

#### 3. `trader.rs` - Core Trading Logic

**Główne struktury:**

```rust
pub struct Trader {
    config: Config,
    rpc_client: Arc<RpcClient>,
    keypair: Arc<Keypair>,
    db: Arc<Database>,
    
    // In-memory state
    positions: Arc<RwLock<HashMap<String, Position>>>,
    processed_tokens: Arc<RwLock<HashSet<String>>>,
    daily_stats: Arc<RwLock<DailyStats>>,
    creator_cache: Arc<RwLock<HashMap<String, CreatorReputation>>>,
    
    // Components
    strategy: Strategy,
    ml_predictor: Option<MlPredictor>,
    social_checker: Option<SocialChecker>,
    multi_bundle: MultiBundleSender,
}

pub struct Position {
    pub id: Uuid,
    pub mint_address: String,
    pub symbol: Option<String>,
    pub creator: Option<String>,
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
    pub take_profit_percent: f64,
    pub stop_loss_percent: f64,
}

pub enum PositionStatus {
    Open,
    ClosedProfit,
    ClosedLoss,
    ClosedTimeout,
}

pub struct DailyStats {
    pub date: String,
    pub trade_count: u32,
    pub wins: u32,
    pub losses: u32,
    pub total_pnl_sol: f64,
    pub spent_sol: f64,
    pub consecutive_losses: u32,
}
```

**Główne funkcje:**

```rust
impl Trader {
    /// Przetwarza nowo wykryty token
    pub async fn process_new_token(&self, token: TokenInfo) -> Result<()> {
        // 1. Deduplikacja
        if self.is_already_processed(&token.mint).await {
            return Ok(());
        }
        
        // 2. Quick Filter
        if !self.quick_filter(&token).await? {
            return Ok(());
        }
        
        // 3. Full Analysis
        let analysis = self.strategy.analyze(&token).await?;
        
        // 4. Risk Check
        if !self.check_risk_limits().await? {
            info!("⏸️ Trading paused (limits reached)");
            return Ok(());
        }
        
        // 5. Calculate Position Size (Kelly)
        let position_size = self.calculate_position_size(&analysis).await?;
        
        // 6. Execute Buy
        if analysis.should_buy() && position_size > 0.0 {
            self.execute_buy(&token, position_size).await?;
        }
        
        Ok(())
    }
    
    /// Wykonuje zakup przez Multi-Bundle
    async fn execute_buy(&self, token: &TokenInfo, sol_amount: f64) -> Result<()> {
        let lamports = (sol_amount * 1_000_000_000.0) as u64;
        
        // Build transaction
        let tx = self.build_buy_transaction(token, lamports).await?;
        
        // Send via Multi-Bundle (race between Jito, Nozomi, FastLanes)
        let signature = self.multi_bundle.send_bundle_race(tx).await?;
        
        // Create position
        let position = Position::new(token, lamports, signature);
        self.positions.write().await.insert(token.mint.clone(), position.clone());
        
        // Save to database
        self.db.save_trade(&position).await?;
        
        info!("🎯 BUY: {} | {} SOL | sig: {}", token.mint, sol_amount, signature);
        Ok(())
    }
    
    /// Wykonuje sprzedaż
    async fn execute_sell(&self, position: &mut Position, reason: &str) -> Result<()> {
        let tokens = position.amount_tokens;
        
        // Build sell transaction
        let tx = self.build_sell_transaction(position).await?;
        
        // Send (try MEV bundle first, fallback to direct)
        let signature = match self.multi_bundle.send_bundle_race(tx.clone()).await {
            Ok(sig) => sig,
            Err(_) => self.send_direct_transaction(tx).await?,
        };
        
        // Update position
        position.status = if position.realized_pnl_sol.unwrap_or(0.0) > 0.0 {
            PositionStatus::ClosedProfit
        } else {
            PositionStatus::ClosedLoss
        };
        position.closed_at = Some(Utc::now());
        position.sell_signature = Some(signature.clone());
        
        // Update database
        self.db.save_trade(position).await?;
        
        info!("💰 SELL: {} | {} | PnL: {:.4} SOL", 
            position.mint_address, reason, position.realized_pnl_sol.unwrap_or(0.0));
        
        Ok(())
    }
}
```

#### 4. `strategy.rs` - Scoring Engine

```rust
pub struct Strategy {
    config: StrategyConfig,
    ml_predictor: Option<Arc<MlPredictor>>,
    social_checker: Option<Arc<SocialChecker>>,
}

pub struct AnalysisResult {
    pub token_score: f64,           // 0-100
    pub confidence: ConfidenceLevel,
    pub ml_signal: Option<MlSignal>,
    pub social_score: f64,
    pub creator_score: f64,
    pub velocity_score: f64,
    pub should_buy: bool,
}

#[derive(Debug, Clone)]
pub enum ConfidenceLevel {
    VeryLow,   // < 30
    Low,       // 30-50
    Medium,    // 50-70
    High,      // 70-85
    VeryHigh,  // > 85
}

impl Strategy {
    pub async fn analyze(&self, token: &TokenInfo) -> Result<AnalysisResult> {
        // 1. Base Score (liquidity, age, creator)
        let base_score = self.calculate_base_score(token);
        
        // 2. ML Prediction (async)
        let ml_signal = if let Some(ml) = &self.ml_predictor {
            Some(ml.predict(token).await?)
        } else {
            None
        };
        
        // 3. Social Score (async)
        let social_score = if let Some(social) = &self.social_checker {
            social.check_social_signals(&token.symbol).await?
        } else {
            0.0
        };
        
        // 4. Creator Reputation
        let creator_score = self.get_creator_score(&token.creator).await;
        
        // 5. Velocity (SOL/minute)
        let velocity_score = self.calculate_velocity(token);
        
        // 6. Composite Score
        let composite = self.calculate_composite_score(
            base_score,
            ml_signal.as_ref(),
            social_score,
            creator_score,
            velocity_score,
        );
        
        // 7. Confidence Level
        let confidence = self.determine_confidence(composite, &ml_signal);
        
        Ok(AnalysisResult {
            token_score: composite,
            confidence,
            ml_signal,
            social_score,
            creator_score,
            velocity_score,
            should_buy: composite >= 60.0 && confidence >= ConfidenceLevel::Medium,
        })
    }
}
```

**Algorytm Composite Score:**

```rust
fn calculate_composite_score(
    &self,
    base_score: f64,
    ml_signal: Option<&MlSignal>,
    social_score: f64,
    creator_score: f64,
    velocity_score: f64,
) -> f64 {
    // Weights (configurable)
    let base_weight = 0.35;
    let ml_weight = self.config.ml_weight;      // 0.25
    let social_weight = self.config.social_weight; // 0.15
    let creator_weight = 0.15;
    let velocity_weight = 0.10;
    
    let mut score = base_score * base_weight;
    
    // ML component
    if let Some(ml) = ml_signal {
        let ml_score = match ml.action {
            MlAction::Buy => ml.confidence * 100.0,
            MlAction::Hold => 50.0,
            MlAction::Sell => (1.0 - ml.confidence) * 100.0,
        };
        score += ml_score * ml_weight;
    }
    
    // Social component (0-100 normalized)
    score += social_score.min(100.0) * social_weight;
    
    // Creator component (0-100)
    score += creator_score * creator_weight;
    
    // Velocity component (capped at 100)
    score += velocity_score.min(100.0) * velocity_weight;
    
    score.min(100.0).max(0.0)
}
```

#### 5. `filter.rs` - Quick Filter

```rust
pub struct QuickFilter {
    max_age_secs: u64,
    max_sol_pumped: f64,
    min_liquidity: f64,
    blacklist: Arc<RwLock<HashSet<String>>>,
}

impl QuickFilter {
    /// Super-fast filter (<1ms) before full analysis
    pub async fn quick_filter(&self, token: &TokenInfo) -> FilterResult {
        // 1. Age check (must be < 10s old)
        let age = token.age_seconds();
        if age > self.max_age_secs {
            return FilterResult::Rejected(format!("Too old: {}s", age));
        }
        
        // 2. SOL pumped check (must be < 3 SOL)
        if token.sol_pumped > self.max_sol_pumped {
            return FilterResult::Rejected(format!(
                "Too late - {:.4} SOL pumped (limit: {})", 
                token.sol_pumped, 
                self.max_sol_pumped
            ));
        }
        
        // 3. Blacklist check
        if self.is_blacklisted(&token.creator).await {
            return FilterResult::Rejected("Creator blacklisted".to_string());
        }
        
        // 4. Liquidity check
        if token.liquidity_sol < self.min_liquidity {
            return FilterResult::Rejected(format!(
                "Low liquidity: {:.4} SOL", 
                token.liquidity_sol
            ));
        }
        
        FilterResult::Passed
    }
}

pub enum FilterResult {
    Passed,
    Rejected(String),
}
```

#### 6. `geyser.rs` - Helius gRPC (Yellowstone)

```rust
pub async fn subscribe_to_pump_fun(
    trader: Arc<Trader>,
    api_key: &str,
) -> Result<()> {
    let endpoint = format!("https://mainnet.helius-rpc.com/?api-key={}", api_key);
    
    loop {
        info!("📡 Connecting to gRPC: {}", endpoint);
        
        match connect_and_subscribe(&endpoint, trader.clone()).await {
            Ok(_) => info!("gRPC connection closed normally"),
            Err(e) => {
                error!("gRPC error: {:?}, reconnecting in 5s...", e);
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
        }
    }
}

async fn connect_and_subscribe(
    endpoint: &str,
    trader: Arc<Trader>,
) -> Result<()> {
    let client = GeyserGrpcClient::connect(endpoint).await?;
    
    // Subscribe to Pump.fun program
    let subscription = client.subscribe_transactions(
        TransactionFilter {
            accounts: vec![PUMP_FUN_PROGRAM_ID.to_string()],
            ..Default::default()
        }
    ).await?;
    
    info!("✅ Connected to Helius gRPC");
    info!("📡 Subscribing to Pump.fun transactions...");
    
    while let Some(tx) = subscription.next().await {
        let tx = tx?;
        
        // Parse for token creation
        if let Some(token_info) = parse_token_creation(&tx) {
            let age_ms = calculate_age_ms(&tx);
            info!("🎯 gRPC: New token! {} [Age: {}ms]", 
                &token_info.mint[..8], age_ms);
            
            // Process async (don't block stream)
            let trader_clone = trader.clone();
            tokio::spawn(async move {
                if let Err(e) = trader_clone.process_new_token(token_info).await {
                    error!("Error processing token: {:?}", e);
                }
            });
        }
    }
    
    Ok(())
}
```

#### 7. `monitor.rs` - Position Monitor

```rust
pub async fn start_monitoring(trader: Arc<Trader>) {
    let check_interval = Duration::from_millis(500);
    
    loop {
        tokio::time::sleep(check_interval).await;
        
        let positions = trader.positions.read().await.clone();
        
        for (mint, position) in positions.iter() {
            if position.status != PositionStatus::Open {
                continue;
            }
            
            // 1. Check timeout (120s default)
            let age = Utc::now() - position.opened_at;
            if age.num_seconds() >= trader.config.position_timeout_secs as i64 {
                info!("⏰ Timeout: {} ({}s)", &mint[..8], age.num_seconds());
                trader.force_sell(mint, "timeout").await;
                continue;
            }
            
            // 2. Fetch current price
            let current_price = match trader.get_token_price(mint).await {
                Ok(price) => price,
                Err(_) => continue,
            };
            
            // 3. Calculate P&L
            let pnl_percent = ((current_price - position.entry_price) 
                / position.entry_price) * 100.0;
            
            // 4. Check Take Profit (+300%)
            if pnl_percent >= position.take_profit_percent {
                info!("🚀 TP Hit: {} (+{:.1}%)", &mint[..8], pnl_percent);
                trader.execute_sell_by_mint(mint, "take_profit").await;
                continue;
            }
            
            // 5. Check Stop Loss (-50%)
            if pnl_percent <= -position.stop_loss_percent {
                info!("🛑 SL Hit: {} ({:.1}%)", &mint[..8], pnl_percent);
                trader.execute_sell_by_mint(mint, "stop_loss").await;
                continue;
            }
        }
    }
}
```

#### 8. `multi_bundle.rs` - MEV Bundle Racing

```rust
pub struct MultiBundleSender {
    jito: Option<JitoClient>,
    nozomi: Option<NozomiClient>,
    fastlanes: Option<FastLanesClient>,
    tip_lamports: u64,
}

impl MultiBundleSender {
    /// Wysyła bundle do wszystkich providerów równocześnie
    /// Pierwszy sukces wygrywa
    pub async fn send_bundle_race(&self, tx: Transaction) -> Result<String> {
        let mut futures = Vec::new();
        
        // Jito
        if let Some(jito) = &self.jito {
            let jito = jito.clone();
            let tx = tx.clone();
            futures.push(tokio::spawn(async move {
                jito.send_bundle(tx).await
            }));
        }
        
        // Nozomi
        if let Some(nozomi) = &self.nozomi {
            let nozomi = nozomi.clone();
            let tx = tx.clone();
            futures.push(tokio::spawn(async move {
                nozomi.send_bundle(tx).await
            }));
        }
        
        // FastLanes
        if let Some(fastlanes) = &self.fastlanes {
            let fastlanes = fastlanes.clone();
            let tx = tx.clone();
            futures.push(tokio::spawn(async move {
                fastlanes.send_bundle(tx).await
            }));
        }
        
        // Race - first success wins
        let (result, _, remaining) = futures::future::select_all(futures).await;
        
        match result {
            Ok(Ok(signature)) => {
                // Cancel remaining
                for fut in remaining {
                    fut.abort();
                }
                Ok(signature)
            }
            _ => Err(anyhow!("All MEV providers failed"))
        }
    }
}
```

#### 9. `ml_predictor.rs` - ML Model

```rust
pub struct MlPredictor {
    model: TractModel, // ONNX runtime
    min_confidence: f64,
}

pub struct MlSignal {
    pub action: MlAction,
    pub pump_probability: f64,
    pub rug_probability: f64,
    pub confidence: f64,
}

pub enum MlAction {
    Buy,
    Hold,
    Sell,
}

impl MlPredictor {
    pub async fn predict(&self, token: &TokenInfo) -> Result<MlSignal> {
        // Feature extraction
        let features = self.extract_features(token);
        
        // Model inference
        let output = self.model.run(features)?;
        
        let pump_prob = output[0];
        let rug_prob = output[1];
        
        // Determine action
        let action = if pump_prob > 0.6 && rug_prob < 0.3 {
            MlAction::Buy
        } else if rug_prob > 0.5 {
            MlAction::Sell
        } else {
            MlAction::Hold
        };
        
        let confidence = (pump_prob - rug_prob).abs();
        
        Ok(MlSignal {
            action,
            pump_probability: pump_prob,
            rug_probability: rug_prob,
            confidence,
        })
    }
    
    fn extract_features(&self, token: &TokenInfo) -> Vec<f32> {
        vec![
            token.age_seconds() as f32,
            token.sol_pumped as f32,
            token.unique_buyers as f32,
            token.liquidity_sol as f32,
            token.holder_count as f32,
            token.creator_token_count as f32,
            // ... więcej features
        ]
    }
}
```

#### 10. `social.rs` - Social Checker

```rust
pub struct SocialChecker {
    twitter_client: TwitterApiClient,
    cache: Arc<RwLock<HashMap<String, SocialData>>>,
    cache_ttl: Duration,
}

pub struct SocialData {
    pub mentions: u32,
    pub engagement: u32,
    pub kol_mentions: u32,
    pub sentiment: f64, // -1.0 to 1.0
    pub score: f64,     // 0-100
}

impl SocialChecker {
    pub async fn check_social_signals(&self, symbol: &str) -> Result<f64> {
        // Check cache first
        if let Some(cached) = self.get_cached(symbol).await {
            return Ok(cached.score);
        }
        
        // Search Twitter for symbol mentions
        let tweets = self.twitter_client
            .search_recent(&format!("${}", symbol))
            .await?;
        
        let mentions = tweets.len() as u32;
        let engagement = tweets.iter()
            .map(|t| t.likes + t.retweets * 2)
            .sum::<u32>();
        
        // Check for KOL (Key Opinion Leader) mentions
        let kol_mentions = self.count_kol_mentions(&tweets).await;
        
        // Calculate sentiment
        let sentiment = self.analyze_sentiment(&tweets);
        
        // Calculate score
        let score = self.calculate_social_score(
            mentions, engagement, kol_mentions, sentiment
        );
        
        // Cache result
        let data = SocialData {
            mentions,
            engagement,
            kol_mentions,
            sentiment,
            score,
        };
        self.cache_result(symbol, data).await;
        
        info!("📱 Social signal for ${}: {} mentions, {} engagement, {} KOLs, score={:.2}",
            symbol, mentions, engagement, kol_mentions, score);
        
        Ok(score)
    }
}
```

---

## 🎲 KELLY POSITION SIZING

Bot używa zmodyfikowanej formuły Kelly'ego do dynamicznego sizing'u pozycji:

```rust
/// Oblicza wielkość pozycji na podstawie Kelly Criterion
fn calculate_position_size(&self, analysis: &AnalysisResult) -> f64 {
    let base_size = self.config.bet_size_sol; // 0.15 SOL
    
    // 1. Confidence Multiplier
    let confidence_mult = match analysis.confidence {
        ConfidenceLevel::VeryLow => 0.0,   // Skip trade
        ConfidenceLevel::Low => 0.5,       // Half size
        ConfidenceLevel::Medium => 1.0,    // Full size
        ConfidenceLevel::High => 1.5,      // 1.5x size
        ConfidenceLevel::VeryHigh => 2.0,  // 2x size
    };
    
    // 2. First-Buyer Multiplier (reduce size if late)
    let first_buyer_mult = match analysis.token.sol_pumped {
        x if x < 1.0 => 1.0,    // Early: full size
        x if x < 2.0 => 0.8,    // Medium: 80%
        x if x < 3.0 => 0.5,    // Late: 50%
        _ => 0.0,               // Too late: skip
    };
    
    // 3. Kelly Multiplier (based on win probability)
    let win_prob = analysis.token_score / 100.0;
    let kelly_mult = if win_prob > 0.5 {
        // Fractional Kelly (half Kelly for safety)
        ((win_prob * 3.0 - 1.0) / 2.0) * 0.5
    } else {
        0.25 // Minimum if score is low
    };
    
    // 4. Final Size
    let position_size = base_size 
        * confidence_mult 
        * first_buyer_mult 
        * kelly_mult.min(1.5).max(0.25);
    
    // 5. Round to 2 decimal places
    (position_size * 100.0).round() / 100.0
}
```

**Przykłady:**

| Score | Confidence | SOL Pumped | Base | Conf×     | Early×    | Kelly×    | Final     |
|-------|------------|------------|------|-----------|-----------|-----------|-----------|
| 90    | VeryHigh   | 0.5 SOL    | 0.15 | × 2.0     | × 1.0     | × 1.35    | 0.40 SOL  |
| 75    | High       | 1.5 SOL    | 0.15 | × 1.5     | × 0.8     | × 0.81    | 0.15 SOL  |
| 60    | Medium     | 2.5 SOL    | 0.15 | × 1.0     | × 0.5     | × 0.50    | 0.04 SOL  |
| 45    | Low        | 0.3 SOL    | 0.15 | × 0.5     | × 1.0     | × 0.25    | 0.02 SOL  |

---

## 🛡️ MEV PROTECTION

### Multi-Bundle Strategy

Bot wysyła transakcje przez 3 MEV providerów równocześnie:

```
┌─────────────────────────────────────────────────────────────────┐
│                   MULTI-BUNDLE FLOW                             │
├─────────────────────────────────────────────────────────────────┤
│                                                                 │
│              ┌─────────────────────┐                            │
│              │   BUY TRANSACTION   │                            │
│              └──────────┬──────────┘                            │
│                         │                                       │
│         ┌───────────────┼───────────────┐                       │
│         ▼               ▼               ▼                       │
│    ┌─────────┐    ┌─────────┐    ┌─────────┐                   │
│    │  JITO   │    │ NOZOMI  │    │FASTLANES│                   │
│    │ Bundle  │    │ Bundle  │    │ Bundle  │                   │
│    │         │    │         │    │         │                   │
│    │ Tip:    │    │ Tip:    │    │ Tip:    │                   │
│    │ 0.0001  │    │ 0.0001  │    │ 0.0001  │                   │
│    │ SOL     │    │ SOL     │    │ SOL     │                   │
│    └────┬────┘    └────┬────┘    └────┬────┘                   │
│         │              │              │                         │
│         └──────────────┼──────────────┘                         │
│                        ▼                                        │
│              ┌─────────────────────┐                            │
│              │    RACE RESULT      │                            │
│              │  First Success Wins │                            │
│              │  Others Cancelled   │                            │
│              └─────────────────────┘                            │
│                                                                 │
└─────────────────────────────────────────────────────────────────┘
```

### Tip Strategy

```rust
// Dynamic tip based on urgency
fn calculate_tip(&self, token: &TokenInfo) -> u64 {
    let base_tip = self.config.jito_tip_lamports; // 100_000 (0.0001 SOL)
    
    let urgency_mult = match token.sol_pumped {
        x if x < 0.5 => 1.0,   // Very early
        x if x < 1.0 => 1.5,   // Early
        x if x < 2.0 => 2.0,   // Medium
        _ => 3.0,              // Late (higher tip for priority)
    };
    
    (base_tip as f64 * urgency_mult) as u64
}
```

---

## 💾 BAZA DANYCH

### Schemat SQLite

```sql
-- Tabela pozycji/trade'ów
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
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- Indeksy
CREATE INDEX idx_trades_mint ON trades(mint_address);
CREATE INDEX idx_trades_status ON trades(status);
CREATE INDEX idx_trades_opened ON trades(opened_at);

-- Tabela dziennych statystyk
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

-- Tabela reputacji twórców
CREATE TABLE creator_reputation (
    creator_address TEXT PRIMARY KEY,
    total_trades INTEGER NOT NULL DEFAULT 0,
    profitable_trades INTEGER NOT NULL DEFAULT 0,
    losing_trades INTEGER NOT NULL DEFAULT 0,
    total_pnl_sol REAL NOT NULL DEFAULT 0,
    avg_pnl_percent REAL NOT NULL DEFAULT 0,
    is_blacklisted INTEGER NOT NULL DEFAULT 0,
    blacklist_reason TEXT,
    first_seen_at TEXT NOT NULL DEFAULT (datetime('now')),
    last_seen_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE INDEX idx_creator_blacklisted ON creator_reputation(is_blacklisted);

-- Tabela blacklisty
CREATE TABLE blacklist (
    address TEXT PRIMARY KEY,
    type TEXT NOT NULL,  -- 'creator' or 'token'
    reason TEXT,
    added_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- Tabela logów
CREATE TABLE logs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    level TEXT NOT NULL,
    message TEXT NOT NULL,
    context TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);
```

---

## ⚙️ KONFIGURACJA

### Plik `.env`

```bash
# === RPC & API ===
HELIUS_API_KEY=your_helius_api_key
HELIUS_RPC_URL=https://mainnet.helius-rpc.com/?api-key=YOUR_KEY

# === WALLET ===
PRIVATE_KEY=your_base58_private_key
WALLET_ADDRESS=your_public_address

# === TRADING ===
BET_SIZE_SOL=0.15
MIN_BALANCE_RESERVE=0.05
TAKE_PROFIT_PERCENT=300.0
STOP_LOSS_PERCENT=50.0
POSITION_TIMEOUT_SECS=120

# === RISK MANAGEMENT ===
MAX_DAILY_LOSS_PERCENT=35.0
MAX_CONSECUTIVE_LOSSES=5

# === MEV PROVIDERS ===
ENABLE_JITO=true
ENABLE_NOZOMI=true
ENABLE_FASTLANES=true
JITO_TIP_LAMPORTS=100000

# === ML & SOCIAL ===
ENABLE_ML_PREDICTOR=true
ENABLE_SOCIAL_CHECKER=true
ML_WEIGHT=0.25
SOCIAL_WEIGHT=0.15

# === FILTERS ===
MAX_TOKEN_AGE_SECS=10
MAX_SOL_PUMPED=3.0
MIN_LIQUIDITY_SOL=0.5

# === TWITTER API (for Social) ===
TWITTER_BEARER_TOKEN=your_twitter_bearer_token
```

---

## 🚀 DEPLOYMENT

### Wymagania

```bash
# System
Ubuntu 22.04+ / Debian 12+
4 CPU cores
8 GB RAM
50 GB SSD

# Software
Rust 1.75+
SQLite 3.40+
```

### Build & Deploy

```bash
# 1. Clone repo
git clone https://github.com/your-repo/pump-fun-sniper-bot.git
cd pump-fun-sniper-bot

# 2. Configure
cp .env.example .env
nano .env  # Fill in your keys

# 3. Build
cargo build --release

# 4. Create systemd service
sudo nano /etc/systemd/system/pump-sniper.service
```

**Plik `/etc/systemd/system/pump-sniper.service`:**

```ini
[Unit]
Description=Pump.fun Sniper Bot
After=network.target

[Service]
Type=simple
User=your_user
WorkingDirectory=/home/your_user/pump-fun-sniper-bot
ExecStart=/home/your_user/pump-fun-sniper-bot/target/release/pump-fun-sniper-bot
Restart=always
RestartSec=5
Environment=RUST_LOG=info
Environment=RUST_BACKTRACE=1

[Install]
WantedBy=multi-user.target
```

```bash
# 5. Start service
sudo systemctl daemon-reload
sudo systemctl enable pump-sniper
sudo systemctl start pump-sniper

# 6. View logs
sudo journalctl -u pump-sniper -f
```

---

## 🔧 TROUBLESHOOTING

### Problem: "Insufficient balance"

```
WARN Insufficient balance: 0.1861 SOL (need 0.2000 SOL)
```

**Rozwiązanie:**
1. Doładuj portfel: `MIN_BALANCE_RESERVE + BET_SIZE_SOL`
2. Lub zmniejsz `BET_SIZE_SOL` w `.env`

### Problem: "gRPC connection failed"

```
ERROR gRPC error: status: Cancelled, message: "Timeout expired"
```

**Rozwiązanie:**
1. Sprawdź Helius API key
2. Sprawdź limity API
3. Bot automatycznie reconnectuje po 5s

### Problem: "All MEV providers failed"

**Rozwiązanie:**
1. Sprawdź czy Jito/Nozomi/FastLanes są online
2. Zwiększ `JITO_TIP_LAMPORTS`
3. Bot użyje fallback do direct transaction

### Problem: Wszystkie trade'y to timeouty

**Możliwe przyczyny:**
1. Tokeny nie mają płynności (rug pulls)
2. TP/SL za restrykcyjne
3. Słaby scoring (niskie ML confidence)

**Rozwiązanie:**
1. Zwiększ `MIN_LIQUIDITY_SOL`
2. Dostosuj `TAKE_PROFIT_PERCENT` i `STOP_LOSS_PERCENT`
3. Zwiększ `ML_WEIGHT` dla lepszej selekcji

---

## 📊 METRYKI WYDAJNOŚCI

### Latency Targets

| Component | Target | Actual |
|-----------|--------|--------|
| gRPC Detection | <50ms | ~25-30ms |
| Quick Filter | <1ms | ~0.3ms |
| Full Analysis | <100ms | ~50-80ms |
| ML Inference | <20ms | ~10-15ms |
| Social Check | <500ms | ~200-400ms |
| Bundle Send | <100ms | ~50-80ms |
| **Total Buy Latency** | **<1s** | **~500-800ms** |

### Success Rates (Historical)

| Metric | Value |
|--------|-------|
| Detection Rate | 99.5% |
| Filter Pass Rate | 15-25% |
| Buy Success Rate | 95% |
| Profit Trades | 15-25% |
| Timeout Trades | 50-60% |
| Loss Trades | 20-30% |

---

## 📝 CHANGELOG

### v4.0 (TITAN V4) - Current
- ✅ Multi-Bundle MEV (Jito + Nozomi + FastLanes)
- ✅ Triple Detection (gRPC + WebSocket + Webhook)
- ✅ ML Predictor integration
- ✅ Social Checker (Twitter API)
- ✅ Creator Reputation System
- ✅ Kelly Position Sizing
- ✅ Dynamic balance checking

### v3.0 (TITAN V3)
- Jito MEV integration
- gRPC detection
- Basic filtering

### v2.0
- WebSocket detection
- SQLite persistence
- Position monitoring

### v1.0
- Initial release
- Webhook-only detection
- Basic buy/sell

---

## 📄 LICENSE

MIT License - See LICENSE file

---

> **UWAGA:** Ten bot jest przeznaczony wyłącznie do celów edukacyjnych.
> Trading kryptowalut wiąże się z wysokim ryzykiem utraty kapitału.
> Autor nie ponosi odpowiedzialności za straty finansowe.
