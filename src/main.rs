//! # Pump.fun Sniper Bot - Main Entry Point
//! 
//! Main entry point file for the bot.

use anyhow::{Context, Result};
use clap::Parser;
use pump_sniper::{
    Config, Database, NewToken, Notifier, PriceMonitor, TokenDetector, TokenFilter, Trader,
    WebhookReceiver,
    // === NEW V2 MODULES ===
    GeyserDetector, JitoBundleManager, SocialChecker, StrategyEngine, ScaledExitConfig,
    ConfidenceLevel, TipPriority,
    // === NEW V5.0 EXTREME MODE MODULES ===
    flash_loan::FlashLoanManager,
    launch_swarm::LaunchSwarmManager,
    fake_shill::FakeShillManager,
    wormhole_bridge::WormholeBridgeManager,
    dev_watcher::DevWalletWatcher,
};
use solana_client::rpc_client::RpcClient;
use solana_sdk::commitment_config::CommitmentConfig;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, Mutex, RwLock};
use tracing::{debug, error, info, warn, Level};
use tracing_subscriber::{fmt, prelude::*, EnvFilter};
use yellowstone_grpc_client::GeyserGrpcClient;

/// Pump.fun Sniper Bot - Automated memecoin trading on Solana
#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct Args {
    /// Dry-run mode (simulation without real transactions)
    #[arg(short, long)]
    dry_run: bool,
    
    /// TTestnet mode (uses devnet instead of mainnet)
    #[arg(short, long)]
    testnet: bool,
    
    /// Log level (trace, debug, info, warn, error)
    #[arg(short, long, default_value = "info")]
    log_level: String,
    
    /// Export trade history to CSV
    #[arg(long)]
    export_csv: Option<String>,
    
    /// Show statistics and exit
    #[arg(long)]
    stats: bool,
}

#[tokio::main]
async fn main() -> Result<()> {
    // Parse CLI arguments
    let args = Args::parse();
    
    // Initialize logging
    init_logging(&args.log_level)?;
    
    // Banner
    print_banner();
    
    // Load configuration
    info!("Loading configuration...");
    let mut config = Config::load().context("Failed to load configuration")?;
    
    // Override from CLI arguments
    if args.dry_run {
        config.development.dry_run = true;
    }
    if args.testnet {
        config.development.test_mode = true;
    }
    
    // Display configuration
    config.display_summary();
    
    // Initialize database
    info!("Initializing database...");
    let database = Database::new(&config.database.database_path)
        .await
        .context("Failed to initialize database")?;
    let database = Arc::new(database);
    
    // === NEW: Load creator reputation stats on startup ===
    match database.get_creator_reputation_stats().await {
        Ok((total, blacklisted, good)) => {
            info!("📊 Creator stats: {} total, {} blacklisted, {} good (>=60% WR)", total, blacklisted, good);
        }
        Err(e) => {
            warn!("Could not load creator stats: {}", e);
        }
    }
    
    // Load blacklisted creators
    match database.get_blacklisted_creators().await {
        Ok(blacklisted) => {
            if !blacklisted.is_empty() {
                info!("🚫 Loaded {} blacklisted creators:", blacklisted.len());
                for creator in blacklisted.iter().take(10) {
                    info!("  - {}... ({})", 
                        &creator.creator_address[..8.min(creator.creator_address.len())],
                        creator.blacklist_reason.as_deref().unwrap_or("no reason")
                    );
                }
                if blacklisted.len() > 10 {
                    info!("  ... and {} more", blacklisted.len() - 10);
                }
            }
        }
        Err(e) => {
            warn!("Could not load blacklisted creators: {}", e);
        }
    }
    // === END NEW ===
    
    // If export CSV
    if let Some(csv_path) = args.export_csv {
        info!("Exporting trades to CSV: {}", csv_path);
        database.export_to_csv(std::path::Path::new(&csv_path)).await?;
        return Ok(());
    }
    
    // If only statistics
    if args.stats {
        let stats = database.get_overall_stats().await?;
        println!("\n{}", stats);
        return Ok(());
    }
    
    // Risk warning
    print_risk_warning();
    
    // Check if dry run
    if config.development.dry_run {
        warn!("DRY RUN MODE - No real transactions will be executed!");
    }
    
    // Check if testnet
    if config.development.test_mode {
        warn!("TESTNET MODE - Using Solana Devnet!");
    }
    
    // Initialize RPC client with PROCESSED commitment for faster data availability
    let rpc_url = config.effective_rpc_url();
    info!("Connecting to RPC: {}", rpc_url);
    let rpc_client = Arc::new(RpcClient::new_with_timeout_and_commitment(
        rpc_url.to_string(),
        Duration::from_secs(30),
        CommitmentConfig::processed(),
    ));
    
    // Check connection
    match rpc_client.get_version() {
        Ok(version) => info!("Connected to Solana: {:?}", version),
        Err(e) => {
            error!("Failed to connect to RPC: {:?}", e);
            return Err(e.into());
        }
    }
    
    let config = Arc::new(config);
    
    // Initialize components
    info!("Initializing components...");


    
    // Trader
    let trader = Arc::new(
        Trader::new(
            Arc::clone(&config), 
            Arc::clone(&rpc_client),
            Arc::clone(&database)
        ).context("Failed to initialize trader")?,
    );
    
    // Check balance
    let balance = trader.get_sol_balance().await?;
    info!("Wallet balance: {:.6} SOL", balance);
    
    // STARTUP SUMMARY
    info!("==================================================");
    info!("🚀 PUMP.FUN SNIPER BOT CONFIGURATION");
    info!("==================================================");
    info!("💰 Bet Size:      {} SOL", config.trading.bet_size_sol);
    info!("🛑 Stop Loss:     {}%", config.trading.stop_loss_percent);
    info!("🎯 Take Profit:   {}%", config.trading.take_profit_percent);
    info!("⚡ Priority Fee:  {} micro-lamports", config.pump_fun.priority_fee_lamports);
    info!("🛡️  Min Liquid:    {} SOL", config.filtering.min_liquidity_sol);
    info!("🔍 Rug Check:     {}", if config.filtering.enable_rug_check { "ENABLED" } else { "DISABLED" });
    info!("==================================================");
    
    if balance < 0.01 {
        warn!("Low wallet balance! You need at least 0.01 SOL for transaction fees.");
    }
    
    // Load existing positions from database
    info!("📂 Restoring positions from database...");
    let restored_count = match trader.load_positions_from_database(&database).await {
        Ok(count) => {
            if count > 0 {
                info!("✅ Restored {} positions from database", count);
            }
            count
        }
        Err(e) => {
            warn!("Failed to load positions from database: {:?}", e);
            0
        }
    };
    
    // Scan wallet for any positions not in database
    info!("🔍 Scanning wallet for existing tokens...");
    match trader.scan_wallet_for_positions().await {
        Ok(count) => {
            if count > 0 {
                info!("✅ Found {} additional positions in wallet", count);
            } else {
                info!("No additional positions found in wallet");
            }
        }
        Err(e) => {
            warn!("Failed to scan wallet: {:?}", e);
        }
    }
    
    // === NEW: Load Creator Reputation Cache ===
    info!("📊 Loading creator reputation cache from database...");
    match trader.load_creator_reputations(&database).await {
        Ok(count) => {
            let (total, blacklisted, good) = trader.get_creator_cache_stats().await;
            info!(
                "✅ Creator cache loaded: {} total, {} blacklisted, {} high-quality (>60% WR)",
                total, blacklisted, good
            );
        }
        Err(e) => {
            warn!("Failed to load creator reputations: {:?} (starting with empty cache)", e);
        }
    }
    
    // Communication channels
    let (token_tx, mut token_rx) = mpsc::channel::<NewToken>(100);
    let (monitor_event_tx, monitor_event_rx) = mpsc::channel(100);
    
    // Clone token_tx for webhook and detector
    let webhook_token_tx = token_tx.clone();
    let detector_token_tx = token_tx.clone();
    
    // Filter (with database for creator reputation)
    let filter = Arc::new(TokenFilter::new(Arc::clone(&config), Arc::clone(&database)));
    
    // Detector
    let detector = Arc::new(TokenDetector::new(
        Arc::clone(&config),
        Arc::clone(&rpc_client),
        detector_token_tx,
    ));

    // V5.1: ML Predictor Integration with Adaptive Weights & Q-Learning
    // Initialize before Monitor so we can pass it for feedback loop
    let mut ml_predictor_opt: Option<Arc<pump_sniper::ml_predictor::MLPredictor>> = None;
    
    if config.ml.enabled {
        use pump_sniper::ml_predictor::{MLPredictor, MLPredictorConfig};
        
        let ml_config = MLPredictorConfig {
            external_ml_service_url: config.ml.service_url.clone(),
            use_builtin_heuristics: true,
            min_ml_confidence: config.ml.min_confidence,
            ml_service_timeout_ms: 3000,
            ml_weight_in_final_score: config.ml.weight,
            rug_hard_skip_threshold: 0.4, // V5.1: Hard skip if rug_prob > 40%
            enable_adaptive_weights: true, // V5.1: Online weight learning
            enable_q_learning: true, // V5.1: Q-Learning RL agent
        };
        
        let predictor = Arc::new(MLPredictor::new(ml_config));
        ml_predictor_opt = Some(predictor);
        info!("🧠 ML V5.1 Predictor enabled (weight: {:.1}%, adaptive=true, q_learning=true)", 
              config.ml.weight * 100.0);
    }
    
    // Monitor
    let monitor = Arc::new(PriceMonitor::new(
        Arc::clone(&config),
        Arc::clone(&database),
        Arc::clone(&rpc_client),
        Arc::clone(&trader),
        monitor_event_tx,
        ml_predictor_opt.clone(),
    ));
    
    // Add restored positions to monitor
    if restored_count > 0 {
        info!("📊 Adding {} restored positions to price monitor...", restored_count);
        let positions = trader.get_open_positions().await;
        for position in &positions {
            if let Err(e) = monitor.add_position(position).await {
                warn!("Failed to add position {} to monitor: {:?}", position.mint_address, e);
            } else {
                let age_minutes = (chrono::Utc::now() - position.opened_at).num_seconds() / 60;
                info!("  ✅ {} | {} | Age: {}m | Entry: {:.10}", 
                    position.mint_address, 
                    position.symbol.as_deref().unwrap_or("Unknown"),
                    age_minutes,
                    position.entry_price
                );
            }
        }
        info!("📊 Monitor now tracking {} positions", positions.len());
    }
    
    // Notifier
    let mut notifier = Notifier::new(Arc::clone(&config))
        .with_event_receiver(monitor_event_rx);
    
    // === NEW V2: Initialize Advanced Components ===
    
    // Jito Bundle Manager (for priority transaction landing)
    let jito_manager = Arc::new(JitoBundleManager::new(
        trader.get_keypair().clone()
    ));
    info!("✅ Jito Bundle Manager initialized (Frankfurt endpoint)");
    
    // Social Checker (Twitter/X hype detection)
    let social_checker = if let Some(twitter_key) = config.twitter_api_key.as_ref() {
        let checker = Arc::new(SocialChecker::new(twitter_key.clone()));
        info!("✅ Social Checker initialized (Twitter API)");
        Some(checker)
    } else {
        warn!("⚠️ Twitter API key not configured - social signals disabled");
        None
    };
    
    // === V5.0 EXTREME MODE INITIALIZATION ===
    
    // Flash Loan Manager (10-50x leverage)
    let flash_loan_manager = if config.flash_loan.enabled {
        let mgr = FlashLoanManager::new(
            config.flash_loan.clone(),
            config.effective_rpc_url().to_string(),
            trader.get_keypair().clone(),
        );
        info!("⚡ Flash Loan Manager initialized (max leverage: {}x)", config.flash_loan.max_leverage);
        Some(Arc::new(mgr))
    } else {
        None
    };

    // Launch Swarm Manager
    let launch_swarm_manager = if config.launch_swarm.enabled {
        info!("🤖 Launch Swarm Manager initialized (Auto-Launch enabled)");
        let mgr = LaunchSwarmManager::new(
            config.launch_swarm.clone(),
            config.effective_rpc_url().to_string(),
            vec![], // TODO: Load swarm wallets from secure storage
            vec![], // TODO: Load inject wallets from secure storage
        );
        Some(Arc::new(mgr))
    } else {
        None
    };

    // Fake Shill Manager
    let fake_shill_manager = if config.fake_shill.enabled {
        info!("🎭 Fake Shill Manager initialized (AI Influencer mode)");
        let mgr = FakeShillManager::new(config.fake_shill.clone());
        Some(Arc::new(mgr))
    } else {
        None
    };

    // Wormhole Bridge Manager
    let wormhole_manager = if config.wormhole_bridge.enabled {
        info!("🌉 Wormhole Bridge Manager initialized (Cross-Chain Arb)");
        let mgr = WormholeBridgeManager::new(
            config.wormhole_bridge.clone(),
            config.effective_rpc_url().to_string(),
            trader.get_keypair().clone(),
        );
        Some(Arc::new(mgr))
    } else {
        None
    };

    // Dev Watcher
    let dev_watcher = if config.dev_watcher.enabled {
        info!("👁️ Dev Wallet Watcher initialized (Frontrunning enabled)");
        let mgr = DevWalletWatcher::new(
            config.dev_watcher.clone(),
            config.effective_rpc_url().to_string(),
            trader.get_keypair().clone(),
        );
        Some(Arc::new(mgr))
    } else {
        None
    };

    // Strategy Engine (confidence-based trading)
    let bet_size_f64 = config.trading.bet_size_sol.to_string().parse::<f64>().unwrap_or(0.02);
    let mut strategy_builder = StrategyEngine::new(
        Arc::clone(&config),
        Arc::clone(&trader),
        Arc::clone(&filter),
        bet_size_f64,
    );
    
    if let Some(ref checker) = social_checker {
        strategy_builder = strategy_builder.with_social_checker(Arc::clone(checker));
    }
    strategy_builder = strategy_builder.with_jito_manager(Arc::clone(&jito_manager));
    
    // V5.1: ML Predictor Integration (already initialized)
    if let Some(ml_predictor) = ml_predictor_opt {
        strategy_builder = strategy_builder.with_ml_predictor(ml_predictor);
    }

    // === V5.0 EXTREME MODE INTEGRATION ===
    if let Some(mgr) = flash_loan_manager {
        strategy_builder = strategy_builder.with_flash_loan(mgr);
    }
    if let Some(mgr) = wormhole_manager {
        strategy_builder = strategy_builder.with_bridge(mgr);
    }
    if let Some(mgr) = dev_watcher.clone() {
        strategy_builder = strategy_builder.with_dev_watcher(mgr);
    }
    
    // 2026 NEW: Multi-Bundle Manager Integration
    if config.multi_bundle.enable_nozomi || config.multi_bundle.enable_fastlanes {
        use pump_sniper::multi_bundle::{MultiBundleManager, MultiBundleConfig as MBConfig};
        
        let mb_config = MBConfig {
            jito_enabled: true,  // Always use Jito as primary
            nozomi_enabled: config.multi_bundle.enable_nozomi,
            fastlanes_enabled: config.multi_bundle.enable_fastlanes,
            default_tip_lamports: config.multi_bundle.max_tip_lamports / 2,
            max_tip_lamports: config.multi_bundle.max_tip_lamports,
            provider_timeout_ms: 5000,
            simulate_before_send: config.multi_bundle.bundle_simulate,
            sandwich_protection: config.multi_bundle.sandwich_protection,
            preferred_region: "frankfurt".to_string(),
            max_retries: 2,
        };
        
        let multi_bundle = Arc::new(MultiBundleManager::new(trader.get_keypair(), mb_config));
        strategy_builder = strategy_builder.with_multi_bundle(multi_bundle);
        info!("🚀 Multi-Bundle enabled (Jito + {} + {})", 
              if config.multi_bundle.enable_nozomi { "Nozomi" } else { "-" },
              if config.multi_bundle.enable_fastlanes { "FastLanes" } else { "-" });
    }
    
    let strategy = Arc::new(strategy_builder);
    info!("✅ Strategy Engine initialized (confidence scoring enabled)");
    
    // Scaled Exit Configuration
    let exit_config = ScaledExitConfig::default();
    info!("📊 Exit Strategy: Partial TP at +{:.0}% (sell {:.0}%), Trailing Stop: -{:.0}%",
        exit_config.first_tp.0, exit_config.first_tp.1, exit_config.trailing_stop_offset);
    
    // Uruchom komponenty w osobnych taskach
    info!("Starting bot components...");
    
    // Task: Dev Watcher (Background monitoring of dev wallets)
    let _dev_watcher_log_handle = if let Some(watcher) = dev_watcher {
        let watcher_clone = Arc::clone(&watcher);
        Some(tokio::spawn(async move {
            info!("👁️ Starting Dev Watcher background task...");
            if let Err(e) = watcher_clone.start_websocket_watcher().await {
               error!("Dev Watcher error: {:?}", e);
            }
        }))
    } else {
        None
    };
    
    // Task: Webhook Receiver (Helius webhooks via Cloudflare - additional detection method)
    let _webhook_handle = tokio::spawn(async move {
        let receiver = WebhookReceiver::new(webhook_token_tx).with_port(8080);
        if let Err(e) = receiver.start().await {
            error!("Webhook receiver error: {:?}", e);
        }
    });
    
    // === NEW V2: gRPC Detector (Helius Yellowstone - Ultra Fast) ===
    let grpc_token_tx = token_tx.clone();
    let grpc_detector_handle = if config.rpc.helius_api_key.is_some() {
        let grpc_detector = GeyserDetector::new(
            Arc::clone(&config),
            grpc_token_tx,
        );
        
        match grpc_detector {
            Ok(detector) => {
                info!("🚀 Detection mode: gRPC + WebSocket + Webhook (triple detection)");
                info!("⚡ Helius gRPC detector enabled (<30ms latency)");
                
                let handle = tokio::spawn(async move {
                    if let Err(e) = detector.start().await {
                        error!("gRPC Detector error: {:?}", e);
                    }
                });
                Some(handle)
            }
            Err(e) => {
                warn!("Failed to initialize gRPC detector: {:?}", e);
                None
            }
        }
    } else {
        info!("⚠️ Helius API key not configured - gRPC detection disabled");
        None
    };
    
    // WebSocket Detector - SECONDARY DETECTION METHOD
    info!("📡 Starting WebSocket token detector...");
    
    let detector_handle = tokio::spawn({
        let detector = Arc::clone(&detector);
        async move {
            if let Err(e) = detector.start().await {
                error!("Detector error: {:?}", e);
            }
        }
    });
    
    // Task: Monitor
    let monitor_clone: Arc<PriceMonitor> = Arc::clone(&monitor);
    let monitor_handle = tokio::spawn(async move {
        if let Err(e) = monitor_clone.start().await {
            error!("Monitor error: {:?}", e);
        }
    });
    
    // Task: Notifier
    let notifier_handle = tokio::spawn(async move {
        if let Err(e) = notifier.start().await {
            error!("Notifier error: {:?}", e);
        }
    });
    
    // === NEW: Task: Creator Reputation Sync (every 5 minutes) ===
    let creator_sync_handle = tokio::spawn({
        let trader: Arc<Trader> = Arc::clone(&trader);
        let database: Arc<Database> = Arc::clone(&database);
        
        async move {
            info!("Creator reputation sync task started (5min intervals)");
            let mut interval = tokio::time::interval(Duration::from_secs(300)); // 5 minutes
            
            loop {
                interval.tick().await;
                
                // Get all creators from cache
                let creator_cache = trader.get_creator_cache();
                let cache = creator_cache.read().await;
                let creators: Vec<_> = cache.values().cloned().collect();
                drop(cache);
                
                if creators.is_empty() {
                    debug!("No creator reputations to sync");
                    continue;
                }
                
                let total_creators = creators.len();
                info!("💾 Syncing {} creator reputations to database...", total_creators);
                
                let mut synced = 0;
                for rep in creators {
                    if let Err(e) = database.save_creator_reputation(&rep).await {
                        warn!("Failed to save creator {}: {}", rep.creator_address, e);
                    } else {
                        synced += 1;
                    }
                }
                
                let (total, blacklisted, good) = trader.get_creator_cache_stats().await;
                info!(
                    "✅ Synced {}/{} creators to DB (total: {}, blacklisted: {}, high-quality: {})",
                    synced, total_creators, total, blacklisted, good
                );
            }
        }
    });
    
    // Task: Proactive blockhash refresh (every 50s to stay ahead of 60s expiry)
    tokio::spawn({
        let trader: Arc<Trader> = Arc::clone(&trader);
        async move {
            info!("🔄 Blockhash refresh task started (50s intervals)");
            let mut interval = tokio::time::interval(Duration::from_secs(50));
            loop {
                interval.tick().await;
                if let Err(e) = trader.refresh_blockhash().await {
                    warn!("Failed to refresh blockhash: {:?}", e);
                } else {
                    debug!("✅ Blockhash refreshed proactively");
                }
            }
        }
    });
    
    // Task: Balance cache refresh (every 5s for accurate parallel trading)
    tokio::spawn({
        let trader: Arc<Trader> = Arc::clone(&trader);
        async move {
            info!("💰 Balance cache refresh task started (5s intervals)");
            let mut interval = tokio::time::interval(Duration::from_secs(5));
            loop {
                interval.tick().await;
                if let Err(e) = trader.refresh_balance_cache().await {
                    warn!("Failed to refresh balance cache: {:?}", e);
                } else {
                    let cached_balance = trader.get_cached_balance();
                    let balance = *cached_balance.read().await;
                    debug!("✅ Balance cache: {:.4} SOL", balance);
                }
            }
        }
    });
    
    // Task: Main trading loop (PARALLEL PROCESSING + STRATEGY ENGINE)
    let main_loop_handle = tokio::spawn({
        let config: Arc<Config> = Arc::clone(&config);
        let trader: Arc<Trader> = Arc::clone(&trader);
        let filter: Arc<TokenFilter> = Arc::clone(&filter);
        let monitor: Arc<PriceMonitor> = Arc::clone(&monitor);
        let database: Arc<Database> = Arc::clone(&database);
        let strategy: Arc<StrategyEngine> = Arc::clone(&strategy);
        let jito_manager: Arc<JitoBundleManager> = Arc::clone(&jito_manager);
        let social_checker_opt = social_checker.clone();
        
        async move {
            info!("🚀 Main trading loop started! (PARALLEL AGGRESSIVE SNIPE MODE)");
            info!("📊 Max concurrent positions: {}", config.trading.max_concurrent_positions);
            
            loop {
                // Receive new token
                if let Some(new_token) = token_rx.recv().await {
                    // Clone Arc's for spawned task
                    let trader_clone = Arc::clone(&trader);
                    let filter_clone = Arc::clone(&filter);
                    let monitor_clone = Arc::clone(&monitor);
                    let database_clone = Arc::clone(&database);
                    let config_clone = Arc::clone(&config);
                    let strategy_clone = Arc::clone(&strategy);
                    let jito_clone = Arc::clone(&jito_manager);
                    let social_clone = social_checker_opt.clone();
                    
                    // === SPAWN PARALLEL TASK FOR EACH TOKEN ===
                    // This allows processing multiple tokens simultaneously
                    // without blocking on individual buy operations
                    tokio::spawn(async move {
                        // RE-CHECK TOKEN AGE: Time has passed since webhook detection!
                        // Strict 3s limit - tokens older than this have no first-buyer edge
                        let age_now = chrono::Utc::now().timestamp() - new_token.detected_at.timestamp();
                        if age_now >= 10 {
                            warn!("⏰ REJECTED: {} is now {}s old (aged in queue)",
                                new_token.mint_address, age_now);
                            return;
                        }

                        info!(
                            "🎯 SNIPING: {} ({})",
                            new_token.symbol.as_deref().unwrap_or("Unknown"),
                            new_token.mint_address
                        );
                        
                        // === ANALYSIS FIRST (before trading check) ===
                        // This ensures we always see analysis logs even when trading is paused
                        
                        // Get creator reputation for scoring
                        let creator_wr = trader_clone.get_creator_win_rate(&new_token.creator).await;
                        
                        // Log when we find a KNOWN creator (not 50% default)
                        if let Some(wr) = creator_wr {
                            info!("👤 Creator {}: {} trades, {:.1}% WR, priority {:.1}, score {:.2}",
                                  &new_token.creator[..8.min(new_token.creator.len())],
                                  1, // We know they have at least 1 trade
                                  wr * 100.0,
                                  if wr > 0.6 { 100.0 + wr * 10.0 } else { 50.0 },
                                  wr
                            );
                        }
                        
                        // Calculate velocity (SOL pumped / time)
                        let age_secs = age_now.max(1) as f64;
                        let velocity = new_token.sol_pumped_before_us / age_secs;
                        
                        // Full strategy analysis (ALWAYS run, even if trading paused)
                        let analysis = match strategy_clone.analyze_token(
                            &new_token,
                            creator_wr,
                            velocity,
                        ).await {
                            Ok(a) => a,
                            Err(e) => {
                                info!("📊 Analysis failed for {}: {:?}", new_token.mint_address, e);
                                return;
                            }
                        };
                        
                        // Log analysis results BEFORE trading check
                        info!(
                            "📊 ANALYSIS: {} | Score: {:.1} | Conf: {:?} | ML: {} | Social: {} | Creator: {:.0}% | Velocity: {:.2}",
                            new_token.mint_address.chars().take(8).collect::<String>(),
                            analysis.final_score,
                            analysis.confidence,
                            analysis.ml_prediction.as_ref().map(|m| m.recommendation.as_str()).unwrap_or("N/A"),
                            analysis.social_score.as_ref().map(|s| format!("{:.0}", s.social_score * 100.0)).unwrap_or("N/A".to_string()),
                            analysis.creator_score,
                            velocity
                        );
                        
                        // NOW check if we can trade (AFTER analysis logging)
                        match trader_clone.can_trade().await {
                            Ok(true) => {}
                            Ok(false) => {
                                info!("⏸️ Trading paused (limits reached) - analysis logged above for {}", new_token.mint_address);
                                return;
                            }
                            Err(e) => {
                                error!("Error checking trade status: {:?}", e);
                                return;
                            }
                        }
                        
                        // Check if we should buy based on strategy
                        if !analysis.should_buy {
                            info!("⏭️ SKIP: {} | {}", new_token.mint_address, analysis.decision_reason);
                            return;
                        }
                        
                        // ============ V5.0 ANTI-DEV-DUMP: 12s DELAY + RE-VALIDATION ============
                        // Wait 12s to let dev dumps happen before we commit capital
                        // Extended from 5s - most dev dumps happen in 5-10s window
                        let initial_sol = new_token.sol_pumped_before_us;
                        info!("⏳ V5.0 DELAY: Waiting 12s for {} (initial SOL: {:.4}, ultra-quality mode)...", 
                              new_token.mint_address.chars().take(8).collect::<String>(),
                              initial_sol);
                        tokio::time::sleep(Duration::from_secs(12)).await;
                        
                        // Re-fetch bonding curve to check for dev dump
                        let post_delay_check = match trader_clone.check_bonding_curve_health(&new_token.mint_address).await {
                            Ok(health) => health,
                            Err(e) => {
                                warn!("❌ POST-DELAY CHECK FAILED for {}: {:?}", new_token.mint_address, e);
                                return;
                            }
                        };
                        
                        // Calculate SOL drop from initial (dev dump detection)
                        let sol_dropped_percent = if initial_sol > 0.1 {
                            ((initial_sol - post_delay_check.current_sol_pumped) / initial_sol * 100.0).max(0.0)
                        } else {
                            0.0  // Can't calculate drop if initial was ~0
                        };
                        
                        // Calculate growth (positive = good)
                        let growth_percent = if initial_sol > 0.0 {
                            ((post_delay_check.current_sol_pumped - initial_sol) / initial_sol.max(0.1)) * 100.0
                        } else {
                            post_delay_check.current_sol_pumped * 100.0  // Treat as growth from 0
                        };
                        
                        // Check if SOL dropped significantly (dev dump indicator)
                        if sol_dropped_percent > 30.0 {
                            warn!("🚨 DEV DUMP DETECTED (pre-buy): {} - SOL dropped {:.1}% in 12s ({:.4} -> {:.4}), SKIPPING",
                                  new_token.mint_address.chars().take(8).collect::<String>(),
                                  sol_dropped_percent, initial_sol, post_delay_check.current_sol_pumped);
                            return;
                        }
                        
                        // Calculate REAL velocity after delay (much more accurate)
                        let age_after_delay = (age_now + 12).max(1) as f64;
                        let real_velocity = post_delay_check.current_sol_pumped / age_after_delay;
                        
                        // Log updated velocity
                        info!("📊 POST-DELAY: {} | SOL: {:.4} | Velocity: {:.4} SOL/s | Growth: {:.1}%",
                              new_token.mint_address.chars().take(8).collect::<String>(),
                              post_delay_check.current_sol_pumped,
                              real_velocity,
                              growth_percent);
                        
                        // Skip if velocity is too low (no real traction) AND not growing
                        if real_velocity < 0.05 && post_delay_check.current_sol_pumped < 1.0 && growth_percent < 50.0 {
                            info!("⏭️ SKIP (low velocity): {} | Velocity: {:.4} < 0.05, SOL: {:.2}, Growth: {:.1}%",
                                  new_token.mint_address.chars().take(8).collect::<String>(),
                                  real_velocity, post_delay_check.current_sol_pumped, growth_percent);
                            return;
                        }
                        // ============ END V5.0 ANTI-DEV-DUMP ============
                        
                        // Log confidence and decision
                        info!(
                            "🎯 BUY SIGNAL: {} | Score: {:.1} | Confidence: {:?} | Size: {:.4} SOL | RealVelocity: {:.4}",
                            new_token.mint_address,
                            analysis.final_score,
                            analysis.confidence,
                            analysis.recommended_size_sol,
                            real_velocity
                        );
                        
                        // V5.0 EXTREME: Try Flash Loan first if conditions met
                        if let Ok(Some(fl_result)) = strategy_clone.execute_flash_loan_swarm(&new_token, &analysis).await {
                            info!("⚡ FLASH LOAN SUCCESS: {} profit", fl_result.net_profit_sol);
                            return; // Flash loan handled the trade
                        }

                        // Determine Jito tip priority based on confidence
                        let tip_priority = analysis.confidence.jito_tip_priority();
                        debug!("Jito tip priority: {:?}", tip_priority);
                        
                        // Execute buy (size is from config, strategy only recommends)
                        // TODO: In future, pass recommended_size_sol to a custom buy method
                        match trader_clone.fast_buy(&new_token, None).await {
                            Ok(position) => {
                                info!(
                                    "✅ SNIPED: {} at {:.10}",
                                    position.mint_address, position.entry_price
                                );
                                
                                // Save to database
                                if let Err(e) = database_clone.save_trade(&position).await {
                                    error!("Failed to save trade: {:?}", e);
                                }
                                
                                // Add to monitor
                                if let Err(e) = monitor_clone.add_position(&position).await {
                                    error!("Failed to add to monitor: {:?}", e);
                                }
                            }
                            Err(e) => {
                                error!("❌ BUY FAILED for {}: {:?}", new_token.mint_address, e);
                            }
                        }
                        
                        // Optional cooldown (usually 0 in aggressive mode)
                        let cooldown = config_clone.trading.trade_cooldown_seconds;
                        if cooldown > 0 {
                            tokio::time::sleep(Duration::from_secs(cooldown)).await;
                        }
                    });
                    
                    // No sleep here - immediately ready to spawn next task
                }
            }
        }
    });
    
    // Handle Ctrl+C
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {
            info!("Shutting down...");
        }
        _ = detector_handle => {
            error!("Detector task ended unexpectedly");
        }
        _ = monitor_handle => {
            error!("Monitor task ended unexpectedly");
        }
        _ = main_loop_handle => {
            error!("Main loop ended unexpectedly");
        }
    }
    
    // Graceful shutdown
    info!("Final statistics:");
    let stats = trader.get_daily_stats().await;
    println!(
        "  Trades: {} | Wins: {} | Losses: {} | P&L: {:.6} SOL",
        stats.trade_count, stats.wins, stats.losses, stats.total_pnl_sol
    );
    
    // Save statistics
    database.update_daily_stats(&stats).await?;
    
    info!("Goodbye!");
    Ok(())
}

/// Initializes logging
fn init_logging(level: &str) -> Result<()> {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new(level));
    
    tracing_subscriber::registry()
        .with(fmt::layer().with_target(false))
        .with(filter)
        .init();
    
    Ok(())
}

/// Displays banner
fn print_banner() {
    println!(
        r#"
╔══════════════════════════════════════════════════════════════════╗
║                                                                  ║
║   ██████╗ ██╗   ██╗███╗   ███╗██████╗    ███████╗██╗   ██╗███╗  ║
║   ██╔══██╗██║   ██║████╗ ████║██╔══██╗   ██╔════╝██║   ██║████╗ ║
║   ██████╔╝██║   ██║██╔████╔██║██████╔╝   █████╗  ██║   ██║██╔██╗║
║   ██╔═══╝ ██║   ██║██║╚██╔╝██║██╔═══╝    ██╔══╝  ██║   ██║██║╚█║║
║   ██║     ╚██████╔╝██║ ╚═╝ ██║██║        ██║     ╚██████╔╝██║ ╚║║
║   ╚═╝      ╚═════╝ ╚═╝     ╚═╝╚═╝        ╚═╝      ╚═════╝ ╚═╝  ╚║
║                                                                  ║
║              🎯 SNIPER BOT FOR PUMP.FUN TOKENS 🎯               ║
║                                                                  ║
╚══════════════════════════════════════════════════════════════════╝
"#
    );
}

/// Displays risk warning
fn print_risk_warning() {
    println!(
        r#"
╔══════════════════════════════════════════════════════════════════╗
║                     ⚠️  RISK WARNING  ⚠️                         ║
╠══════════════════════════════════════════════════════════════════╣
║                                                                  ║
║  Trading memecoinów jest EKSTREMALNIE RYZYKOWNE!                 ║
║                                                                  ║
║  • Większość tokenów kończy jako rug-pulls lub scamy             ║
║  • Możesz stracić 100% zainwestowanych środków                   ║
║  • Boty sniperowe nie gwarantują zysku                           ║
║  • Używaj tylko środków, które możesz stracić                    ║
║                                                                  ║
║  Kontynuując, akceptujesz pełną odpowiedzialność za straty.      ║
║                                                                  ║
╚══════════════════════════════════════════════════════════════════╝
"#
    );
    
    // Daj użytkownikowi czas na przeczytanie
    std::thread::sleep(Duration::from_secs(2));
}
