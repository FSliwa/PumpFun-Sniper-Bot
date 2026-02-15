//! # Pump.fun Sniper Bot - Configuration Module
//!

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::env;
use std::path::PathBuf;
use thiserror::Error;

/// Configuration errors
#[derive(Error, Debug)]
pub enum ConfigError {
    #[error("Missing environment variable: {0}")]
    MissingEnvVar(String),
    
    #[error("Invalid value for {key}: {message}")]
    InvalidValue { key: String, message: String },
    
    #[error("Failed to parse {key}: {source}")]
    ParseError {
        key: String,
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },
    
    #[error("Configuration validation failed: {0}")]
    ValidationError(String),
}

/// Main configuration structure for the bot
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    /// Wallet configuration
    pub wallet: WalletConfig,
    
    /// RPC configuration
    pub rpc: RpcConfig,
    
    /// Trading parameters
    pub trading: TradingConfig,
    
    /// Token filtering parameters
    pub filtering: FilteringConfig,
    
    /// Email configuration (Resend)
    pub email: EmailConfig,
    
    /// Logging configuration
    pub logging: LoggingConfig,
    
    /// Pump.fun configuration
    pub pump_fun: PumpFunConfig,
    
    /// Safety limits
    pub safety: SafetyConfig,
    
    /// Database configuration
    pub database: DatabaseConfig,
    
    /// Development mode
    pub development: DevelopmentConfig,
    
    /// Twitter API key for social signals
    pub twitter_api_key: Option<String>,
    
    /// Jito tip multiplier (1.0 = default, 2.0 = double tips)
    pub jito_tip_multiplier: Option<f64>,
    
    /// ML Predictor configuration (2026 NEW)
    pub ml: MLBotConfig,
    
    /// Multi-Bundle configuration (2026 NEW)
    pub multi_bundle: MultiBundleBotConfig,

    // === V5.0 EXTREME MODE ===
    
    /// Flash Loan configuration
    #[serde(default)]
    pub flash_loan: FlashLoanConfig,
    
    /// Launch Swarm configuration
    #[serde(default)]
    pub launch_swarm: LaunchSwarmConfig,
    
    /// Fake Shill configuration
    #[serde(default)]
    pub fake_shill: FakeShillConfig,
    
    /// Wormhole Bridge configuration
    #[serde(default)]
    pub wormhole_bridge: WormholeBridgeConfig,
    
    /// Dev Watcher configuration
    #[serde(default)]
    pub dev_watcher: DevWatcherConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WalletConfig {
    /// Private key (base58)
    pub private_key: String,
    
    /// Public address
    pub wallet_address: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpcConfig {
    /// Main RPC URL
    pub rpc_url: String,
    
    /// WebSocket URL
    pub ws_url: String,
    
    /// Backup RPC URL
    pub backup_url: Option<String>,
    
    /// Helius API Key
    pub helius_api_key: Option<String>,
    
    /// gRPC URL for Helius/Geyser
    pub grpc_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradingConfig {
    /// Take Profit w %
    pub take_profit_percent: Decimal,
    
    /// Stop Loss w %
    pub stop_loss_percent: Decimal,
    
    /// Position size in SOL
    pub bet_size_sol: Decimal,
    
    /// Maximum daily spend in SOL
    pub max_daily_spend_sol: Decimal,
    
    /// Cooldown between trades (seconds)
    pub trade_cooldown_seconds: u64,
    
    /// Maximum number of active positions
    pub max_concurrent_positions: usize,
    
    /// Position timeout in minutes (auto-close if TP/SL not hit)
    pub position_timeout_minutes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilteringConfig {
    /// Minimum liquidity in SOL
    pub min_liquidity_sol: Decimal,
    
    /// Minimum number of transactions
    pub min_transactions: u32,
    
    /// Minimum token age (seconds)
    pub min_token_age_seconds: u64,
    
    /// Maximum token age (seconds)
    pub max_token_age_seconds: u64,
    
    /// Enable rug-pull check
    pub enable_rug_check: bool,
    
    /// Minimum rug-check score (0.0 - 1.0)
    pub min_rug_check_score: f64,
    
    /// Enable safety checks (honeypot, authority, tax)
    pub enable_safety_checks: bool,
    
    /// Minimum transaction velocity (tx/window)
    #[serde(default)]
    pub min_tx_velocity: Option<u32>,
    
    /// Velocity window in seconds
    #[serde(default)]
    pub velocity_window_seconds: Option<u32>,
    
    /// Maximum SOL pumped (to filter early entry)
    #[serde(default)]
    pub max_sol_pumped: Option<Decimal>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmailConfig {
    /// Resend API Key
    pub resend_api_key: Option<String>,
    
    /// Recipient email address
    pub to_email: Option<String>,
    
    /// Enabled
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoggingConfig {
    /// Log level
    pub log_level: String,
    
    /// Path to log file
    pub log_file: PathBuf,
    
    /// Enable Sentry
    pub enable_sentry: bool,
    
    /// Sentry DSN
    pub sentry_dsn: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PumpFunConfig {
    /// Program ID Pump.fun
    pub program_id: String,
    
    /// Slippage tolerance w %
    pub slippage_percent: Decimal,
    
    /// Priority fee w lamports
    pub priority_fee_lamports: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SafetyConfig {
    /// Daily loss limit in %
    pub daily_loss_limit_percent: Decimal,
    
    /// Maximum number of consecutive losses
    pub max_consecutive_losses: u32,
    
    /// Pause after a series of losses (minutes)
    pub loss_pause_minutes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatabaseConfig {
    /// Path to the database file
    pub database_path: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DevelopmentConfig {
    /// Test mode (uses devnet)
    pub test_mode: bool,
    
    /// Devnet RPC URL
    pub devnet_rpc_url: String,
    
    /// Dry run (simulation without real transactions)
    pub dry_run: bool,
}

/// ML Predictor Configuration (2026 NEW)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MLBotConfig {
    /// Enable ML predictor
    pub enabled: bool,
    
    /// External ML service URL (optional - uses builtin if empty)
    pub service_url: Option<String>,
    
    /// Weight of ML score in final decision (0.0-1.0)
    pub weight: f64,
    
    /// Minimum confidence to trust ML prediction
    pub min_confidence: f64,
}

/// Multi-Bundle Configuration (2026 NEW)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MultiBundleBotConfig {
    /// Enable Nozomi provider
    pub enable_nozomi: bool,
    
    /// Enable FastLanes provider
    pub enable_fastlanes: bool,
    
    /// Maximum tip in lamports
    pub max_tip_lamports: u64,
    
    /// Simulate bundle before sending
    pub bundle_simulate: bool,
    
    /// Sandwich protection (randomize compute budget)
    pub sandwich_protection: bool,
}

// ============================================================
// V5.0 EXTREME MODE CONFIGURATIONS
// ============================================================

/// Flash Loan Configuration (V5.0 Extreme)
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FlashLoanConfig {
    /// Enable flash loans (EXTREME RISK)
    pub enabled: bool,
    
    /// Maximum leverage (10-50x)
    pub max_leverage: u32,
    
    /// Minimum ML confidence to trigger (0.90-0.99)
    pub min_ml_confidence: f64,
    
    /// Maximum borrow amount in SOL
    pub max_borrow_sol: f64,
    
    /// Preferred provider (kamino/marginfi)
    pub preferred_provider: String,
    
    /// Enable multi-wallet army
    pub enable_army: bool,
    
    /// Number of wallets in army
    pub army_size: usize,
}

/// Launch Swarm Configuration (V5.0 Extreme)
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LaunchSwarmConfig {
    /// Enable launch swarm
    pub enabled: bool,
    
    /// Number of tokens to launch per hour
    pub launches_per_hour: u32,
    
    /// SOL to add as initial liquidity
    pub initial_liquidity_sol: f64,
    
    /// Volume injection amount per wallet
    pub volume_inject_sol: f64,
    
    /// Number of fake buys to create
    pub fake_buy_count: u32,
    
    /// Grok API key for AI meme generation
    pub grok_api_key: Option<String>,
    
    /// Sell threshold (% gain)
    pub sell_threshold_percent: f64,
    
    /// Maximum hold time (minutes)
    pub max_hold_minutes: u64,
    
    /// Enable Telegram shilling
    pub enable_tg_shill: bool,
    
    /// Telegram bot token
    pub tg_bot_token: Option<String>,
}

/// Fake Shill Configuration (V5.0 Extreme)
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FakeShillConfig {
    /// Enable fake shilling (WARNING: May be illegal)
    pub enabled: bool,
    
    /// Grok API Key (for content gen)
    pub grok_api_key: Option<String>,
    
    /// Twitter API Key (for posting)
    pub twitter_api_key: Option<String>,
    pub twitter_api_secret: Option<String>,
    pub twitter_access_token: Option<String>,
    pub twitter_access_secret: Option<String>,
    
    /// Number of fake tweets per token
    pub tweets_per_token: u32,
    
    /// Number of fake accounts to use
    pub fake_account_count: u32,
    
    /// Tweet delay (seconds)
    pub tweet_delay_seconds: u64,
    
    /// Enable fake engagement
    pub enable_fake_engagement: bool,
    
    /// KOLs to impersonate
    pub target_kols: Vec<String>,
}

/// Wormhole Bridge Configuration (V5.0 Extreme)
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WormholeBridgeConfig {
    /// Enable cross-chain bridging
    pub enabled: bool,
    
    /// Default destination chain
    pub default_destination: String,
    
    /// Minimum SOL value to bridge
    pub min_bridge_value_sol: f64,
    
    /// Maximum bridge fee (%)
    pub max_bridge_fee_percent: f64,
    
    /// Enable automatic listing on destination DEX
    pub auto_list_on_dex: bool,
    
    /// Enable arbitrage mode
    pub enable_arbitrage: bool,
    
    /// Arbitrage profit threshold (%)
    pub arb_threshold_percent: f64,
    
    /// EVM wallet address
    pub evm_wallet: Option<String>,
    
    /// EVM private key (for auto operations)
    pub evm_private_key: Option<String>,
}

/// Dev Watcher Configuration (V5.0 Extreme)
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DevWatcherConfig {
    /// Enable dev wallet watching
    pub enabled: bool,
    
    /// Helius API key for gRPC/WebSocket
    pub helius_api_key: Option<String>,
    
    /// gRPC endpoint for ultra-fast detection
    pub grpc_endpoint: Option<String>,
    
    /// Minimum dev success rate to track (0-1)
    pub min_success_rate: f64,
    
    /// Frontrun delay (ms)
    pub frontrun_delay_ms: u64,
    
    /// Auto-buy on dev token creation
    pub auto_buy_on_create: bool,
    
    /// Max SOL to spend on frontrun
    pub max_frontrun_sol: f64,
    
    /// Monitor leaked wallets
    pub monitor_leaked_wallets: bool,
    
    /// Custom dev wallets to watch
    pub custom_dev_wallets: Vec<String>,
}

impl Config {
    /// Loads configuration from the .env file
    pub fn load() -> Result<Self, ConfigError> {
        dotenv::dotenv().ok();
        
        let config = Config {
            wallet: WalletConfig {
                private_key: get_env("PRIVATE_KEY")?,
                wallet_address: get_env("WALLET_ADDRESS")?,
            },
            rpc: RpcConfig {
                rpc_url: get_env_or("RPC_URL", "https://api.mainnet-beta.solana.com"),
                ws_url: get_env_or("WS_URL", "wss://api.mainnet-beta.solana.com"),
                backup_url: get_env_opt("RPC_BACKUP_URL"),
                helius_api_key: get_env_opt("HELIUS_API_KEY"),
                grpc_url: get_env_opt("GRPC_URL"),
            },
            trading: TradingConfig {
                take_profit_percent: parse_decimal("TAKE_PROFIT_PERCENT", "100")?,
                stop_loss_percent: parse_decimal("STOP_LOSS_PERCENT", "50")?,
                bet_size_sol: parse_decimal("BET_SIZE_SOL", "0.15")?,  // Min bet size 0.15 SOL
                max_daily_spend_sol: parse_decimal("MAX_DAILY_SPEND_SOL", "1.0")?,
                trade_cooldown_seconds: parse_u64("TRADE_COOLDOWN_SECONDS", "10")?,
                max_concurrent_positions: parse_usize("MAX_CONCURRENT_POSITIONS", "3")?,
                position_timeout_minutes: parse_u64("POSITION_TIMEOUT_MINUTES", "30")?,
            },
            filtering: FilteringConfig {
                min_liquidity_sol: parse_decimal("MIN_LIQUIDITY_SOL", "0.5")?,
                min_transactions: parse_u32("MIN_TRANSACTIONS", "5")?,
                min_token_age_seconds: parse_u64("MIN_TOKEN_AGE_SECONDS", "10")?,
                max_token_age_seconds: parse_u64("MAX_TOKEN_AGE_SECONDS", "300")?,
                enable_rug_check: parse_bool("ENABLE_RUG_CHECK", "true")?,
                min_rug_check_score: parse_f64("MIN_RUG_CHECK_SCORE", "0.7")?,
                enable_safety_checks: parse_bool("ENABLE_SAFETY_CHECKS", "true")?,
                min_tx_velocity: None,
                velocity_window_seconds: None,
                max_sol_pumped: None,
            },
            email: EmailConfig {
                resend_api_key: get_env_opt("RESEND_API_KEY"),
                to_email: get_env_opt("EMAIL_TO"),
                enabled: parse_bool("ENABLE_EMAIL", "true")?,
            },
            logging: LoggingConfig {
                log_level: get_env_or("LOG_LEVEL", "info"),
                log_file: PathBuf::from(get_env_or("LOG_FILE", "./logs/bot.log")),
                enable_sentry: parse_bool("ENABLE_SENTRY", "false")?,
                sentry_dsn: get_env_opt("SENTRY_DSN"),
            },
            pump_fun: PumpFunConfig {
                program_id: get_env_or(
                    "PUMP_FUN_PROGRAM_ID",
                    "6EF8rrecthR5Dkzon8Nwu78hRvfCKubJ14M5uBEwF6P",
                ),
                slippage_percent: parse_decimal("SLIPPAGE_PERCENT", "10")?,
                priority_fee_lamports: parse_u64("PRIORITY_FEE_LAMPORTS", "100000")?,
            },
            safety: SafetyConfig {
                daily_loss_limit_percent: parse_decimal("DAILY_LOSS_LIMIT_PERCENT", "20")?,
                max_consecutive_losses: parse_u32("MAX_CONSECUTIVE_LOSSES", "5")?,
                loss_pause_minutes: parse_u64("LOSS_PAUSE_MINUTES", "30")?,
            },
            database: DatabaseConfig {
                database_path: PathBuf::from(get_env_or("DATABASE_PATH", "./data/trades.db")),
            },
            development: DevelopmentConfig {
                test_mode: parse_bool("TEST_MODE", "false")?,
                devnet_rpc_url: get_env_or("DEVNET_RPC_URL", "https://api.devnet.solana.com"),
                dry_run: parse_bool("DRY_RUN", "false")?,
            },
            // NEW V2: Twitter API for social signals
            twitter_api_key: get_env_opt("TWITTER_API_KEY"),
            // NEW V2: Jito tip multiplier
            jito_tip_multiplier: get_env_opt("JITO_TIP_MULTIPLIER").and_then(|s| s.parse().ok()),
            // 2026 NEW: ML Predictor
            ml: MLBotConfig {
                enabled: parse_bool("ENABLE_ML_PREDICTOR", "false")?,
                service_url: get_env_opt("ML_SERVICE_URL"),
                weight: parse_f64("ML_WEIGHT", "0.25")?,
                min_confidence: parse_f64("ML_MIN_CONFIDENCE", "0.6")?,
            },
            // 2026 NEW: Multi-Bundle
            multi_bundle: MultiBundleBotConfig {
                enable_nozomi: parse_bool("ENABLE_NOZOMI", "false")?,
                enable_fastlanes: parse_bool("ENABLE_FASTLANES", "false")?,
                max_tip_lamports: parse_u64("MAX_TIP_LAMPORTS", "500000")?,
                bundle_simulate: parse_bool("BUNDLE_SIMULATE", "true")?,
                sandwich_protection: parse_bool("SANDWICH_PROTECTION", "true")?,
            },
            
            // === V5.0 EXTREME MODE ===
            flash_loan: FlashLoanConfig {
                enabled: parse_bool("ENABLE_FLASH_LOANS", "false")?,
                max_leverage: parse_u32("MAX_LEVERAGE", "10")?,
                min_ml_confidence: parse_f64("FLASH_MIN_CONFIDENCE", "0.95")?,
                max_borrow_sol: parse_f64("FLASH_MAX_BORROW", "5.0")?,
                preferred_provider: get_env_or("FLASH_PROVIDER", "kamino"),
                enable_army: parse_bool("FLASH_ARMY_ENABLED", "false")?,
                army_size: parse_usize("FLASH_ARMY_SIZE", "5")?,
            },
            launch_swarm: LaunchSwarmConfig {
                 enabled: parse_bool("ENABLE_LAUNCH_SWARM", "false")?,
                 launches_per_hour: parse_u32("LAUNCHES_PER_HOUR", "1")?,
                 initial_liquidity_sol: parse_f64("INITIAL_LIQUIDITY_SOL", "1.0")?,
                 volume_inject_sol: parse_f64("VOLUME_INJECT_SOL", "0.5")?,
                 fake_buy_count: parse_u32("FAKE_BUY_COUNT", "5")?,
                 grok_api_key: get_env_opt("GROK_API_KEY"),
                 sell_threshold_percent: parse_f64("SELL_THRESHOLD_PERCENT", "100.0")?,
                 max_hold_minutes: parse_u64("MAX_HOLD_MINUTES", "60")?,
                 enable_tg_shill: parse_bool("ENABLE_TG_SHILL", "false")?,
                 tg_bot_token: get_env_opt("TG_BOT_TOKEN"),
            },
            fake_shill: FakeShillConfig {
                 enabled: parse_bool("ENABLE_FAKE_SHILL", "false")?,
                 grok_api_key: get_env_opt("GROK_API_KEY"),
                 twitter_api_key: get_env_opt("TWITTER_API_KEY"),
                 twitter_api_secret: get_env_opt("TWITTER_API_SECRET"),
                 twitter_access_token: get_env_opt("TWITTER_ACCESS_TOKEN"),
                 twitter_access_secret: get_env_opt("TWITTER_ACCESS_SECRET"),
                 tweets_per_token: parse_u32("TWEETS_PER_TOKEN", "3")?,
                 fake_account_count: parse_u32("FAKE_SHILL_ACCOUNTS", "10")?,
                 tweet_delay_seconds: parse_u64("TWEET_DELAY_SECONDS", "300")?,
                 enable_fake_engagement: parse_bool("ENABLE_FAKE_ENGAGEMENT", "false")?,
                 target_kols: vec![], // Populated dynamically or via separate config
            },
            wormhole_bridge: WormholeBridgeConfig {
                 enabled: parse_bool("ENABLE_WORMHOLE_BRIDGE", "false")?,
                 default_destination: get_env_or("BRIDGE_DEST", "ETH"),
                 min_bridge_value_sol: parse_f64("MIN_BRIDGE_SOL", "1.0")?,
                 max_bridge_fee_percent: parse_f64("MAX_BRIDGE_FEE_PERCENT", "0.5")?,
                 auto_list_on_dex: parse_bool("BRIDGE_AUTO_LIST", "false")?,
                 enable_arbitrage: parse_bool("ENABLE_BRIDGE_ARB", "true")?,
                 arb_threshold_percent: parse_f64("BRIDGE_ARB_THRESHOLD", "2.0")?,
                 evm_wallet: get_env_opt("EVM_WALLET_ADDRESS"),
                 evm_private_key: get_env_opt("EVM_PRIVATE_KEY"),
            },
            dev_watcher: DevWatcherConfig {
                 enabled: parse_bool("ENABLE_DEV_WATCHER", "false")?,
                 helius_api_key: get_env_opt("HELIUS_API_KEY"),
                 grpc_endpoint: get_env_opt("GRPC_URL"),
                 min_success_rate: parse_f64("DEV_MIN_WINRATE", "0.6")?,
                 frontrun_delay_ms: parse_u64("DEV_FRONTRUN_DELAY", "500")?,
                 auto_buy_on_create: parse_bool("DEV_AUTO_BUY", "false")?,
                 max_frontrun_sol: parse_f64("DEV_FRONTRUN_MAX_SOL", "0.5")?,
                 monitor_leaked_wallets: parse_bool("DEV_MONITOR_LEAKED", "true")?,
                 custom_dev_wallets: vec![], // TODO: Load from env if needed
            },
        };
        
        config.validate()?;
        Ok(config)
    }
    
    /// Validates the configuration
    fn validate(&self) -> Result<(), ConfigError> {
        // Validate private key
        if self.wallet.private_key.is_empty() || self.wallet.private_key == "your_base58_private_key_here" {
            return Err(ConfigError::ValidationError(
                "Private key is not configured. Please set PRIVATE_KEY in .env".to_string(),
            ));
        }
        
        // Validate trading parameters
        if self.trading.bet_size_sol <= Decimal::ZERO {
            return Err(ConfigError::ValidationError(
                "Bet size must be positive".to_string(),
            ));
        }
        
        if self.trading.take_profit_percent <= Decimal::ZERO {
            return Err(ConfigError::ValidationError(
                "Take profit must be positive".to_string(),
            ));
        }
        
        if self.trading.stop_loss_percent <= Decimal::ZERO || self.trading.stop_loss_percent > Decimal::from(100) {
            return Err(ConfigError::ValidationError(
                "Stop loss must be between 0 and 100%".to_string(),
            ));
        }
        
        // Validate rug check score
        if self.filtering.min_rug_check_score < 0.0 || self.filtering.min_rug_check_score > 1.0 {
            return Err(ConfigError::ValidationError(
                "Rug check score must be between 0.0 and 1.0".to_string(),
            ));
        }
        
        // Validate Email
        if self.email.enabled {
            if self.email.resend_api_key.is_none() || self.email.to_email.is_none() {
                return Err(ConfigError::ValidationError(
                    "Email is enabled but resend_api_key or to_email is missing".to_string(),
                ));
            }
        }
        
        Ok(())
    }
    
    /// Returns the effective RPC URL (considering test mode)
    pub fn effective_rpc_url(&self) -> &str {
        if self.development.test_mode {
            &self.development.devnet_rpc_url
        } else {
            &self.rpc.rpc_url
        }
    }
    
    /// Displays a summary of the configuration (excluding sensitive data)
    pub fn display_summary(&self) {
        println!("╔══════════════════════════════════════════════════════════╗");
        println!("║           PUMP.FUN SNIPER BOT - CONFIGURATION            ║");
        println!("╠══════════════════════════════════════════════════════════╣");
        println!("║ Mode: {:^52} ║", if self.development.test_mode { "TESTNET" } else { "MAINNET" });
        println!("║ Dry Run: {:^49} ║", if self.development.dry_run { "YES" } else { "NO" });
        println!("╠══════════════════════════════════════════════════════════╣");
        println!("║ Trading Parameters:                                      ║");
        println!("║   Take Profit: {:>42}% ║", self.trading.take_profit_percent);
        println!("║   Stop Loss: {:>44}% ║", self.trading.stop_loss_percent);
        println!("║   Position Timeout: {:>36} min ║", self.trading.position_timeout_minutes);
        println!("║   Bet Size: {:>42} SOL ║", self.trading.bet_size_sol);
        println!("║   Max Daily Spend: {:>36} SOL ║", self.trading.max_daily_spend_sol);
        println!("║   Max Positions: {:>41} ║", self.trading.max_concurrent_positions);
        println!("╠══════════════════════════════════════════════════════════╣");
        println!("║ Filtering:                                               ║");
        println!("║   Min Liquidity: {:>38} SOL ║", self.filtering.min_liquidity_sol);
        println!("║   Min Transactions: {:>38} ║", self.filtering.min_transactions);
        println!("║   Rug Check: {:>45} ║", if self.filtering.enable_rug_check { "ENABLED" } else { "DISABLED" });
        println!("╠══════════════════════════════════════════════════════════╣");
        println!("║ Safety Limits:                                           ║");
        println!("║   Daily Loss Limit: {:>37}% ║", self.safety.daily_loss_limit_percent);
        println!("║   Max Consecutive Losses: {:>32} ║", self.safety.max_consecutive_losses);
        println!("╠══════════════════════════════════════════════════════════╣");
        println!("║ Notifications: {:>43} ║", if self.email.enabled { "EMAIL (Resend)" } else { "DISABLED" });
        println!("╚══════════════════════════════════════════════════════════╝");
    }
}

// Helper functions

fn get_env(key: &str) -> Result<String, ConfigError> {
    env::var(key).map_err(|_| ConfigError::MissingEnvVar(key.to_string()))
}

fn get_env_or(key: &str, default: &str) -> String {
    env::var(key).unwrap_or_else(|_| default.to_string())
}

fn get_env_opt(key: &str) -> Option<String> {
    env::var(key).ok().filter(|s| !s.is_empty())
}

fn parse_decimal(key: &str, default: &str) -> Result<Decimal, ConfigError> {
    let value = get_env_or(key, default);
    value.parse::<Decimal>().map_err(|e| ConfigError::ParseError {
        key: key.to_string(),
        source: Box::new(e),
    })
}

fn parse_u64(key: &str, default: &str) -> Result<u64, ConfigError> {
    let value = get_env_or(key, default);
    value.parse::<u64>().map_err(|e| ConfigError::ParseError {
        key: key.to_string(),
        source: Box::new(e),
    })
}

fn parse_u32(key: &str, default: &str) -> Result<u32, ConfigError> {
    let value = get_env_or(key, default);
    value.parse::<u32>().map_err(|e| ConfigError::ParseError {
        key: key.to_string(),
        source: Box::new(e),
    })
}

fn parse_usize(key: &str, default: &str) -> Result<usize, ConfigError> {
    let value = get_env_or(key, default);
    value.parse::<usize>().map_err(|e| ConfigError::ParseError {
        key: key.to_string(),
        source: Box::new(e),
    })
}

fn parse_f64(key: &str, default: &str) -> Result<f64, ConfigError> {
    let value = get_env_or(key, default);
    value.parse::<f64>().map_err(|e| ConfigError::ParseError {
        key: key.to_string(),
        source: Box::new(e),
    })
}

fn parse_bool(key: &str, default: &str) -> Result<bool, ConfigError> {
    let value = get_env_or(key, default).to_lowercase();
    match value.as_str() {
        "true" | "1" | "yes" | "on" => Ok(true),
        "false" | "0" | "no" | "off" => Ok(false),
        _ => Err(ConfigError::InvalidValue {
            key: key.to_string(),
            message: format!("Expected boolean, got: {}", value),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_parse_bool() {
        assert!(parse_bool("TEST", "true").unwrap());
        assert!(!parse_bool("TEST", "false").unwrap());
        assert!(parse_bool("TEST", "1").unwrap());
        assert!(!parse_bool("TEST", "0").unwrap());
    }
    
    #[test]
    fn test_parse_decimal() {
        let result = parse_decimal("TEST", "0.1").unwrap();
        assert_eq!(result, Decimal::from_str_exact("0.1").unwrap());
    }
}
