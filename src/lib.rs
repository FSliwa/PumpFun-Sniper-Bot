//! # Pump.fun Sniper Bot
//! 
//! Automatic trading bot for tokens on the Pump.fun platform (Solana).
//! 
//! ## Features:
//! - Real-time detection of new tokens (WebSocket + gRPC)
//! - Filtering and safety analysis (rug-pull detection)
//! - Social signals (Twitter/X hype detection)
//! - Automatic buy/sell with TP/SL
//! - Jito Bundles for priority landing
//! - Price monitoring and trailing stop loss
//! - Telegram notifications
//! - Database logging
//! - Strategy backtesting
//! 
//! ## Usage:
//! ```bash
//! cargo run --release
//! ```
//! 
//! ## Warning:
//! Trading memecoins is EXTREMELY RISKY!
//! Only use funds you can afford to lose.

pub mod backtest;
pub mod config;
pub mod database;
pub mod detector;
pub mod dexscreener;     // NEW: DexScreener Integration (2026)
pub mod filter;
pub mod geyser;
pub mod jito;
pub mod ml_predictor;      // NEW: AI/ML Predictive Scoring (2026)
pub mod monitor;
pub mod multi_bundle;      // NEW: Multi-Provider Anti-MEV (2026)
pub mod notifier;
pub mod safety;
pub mod social;
pub mod strategy;
pub mod trader;
pub mod webhook;
pub mod zerocopy;
pub mod jupiter;

// V5.0 EXTREME MODE MODULES
pub mod flash_loan;        // Flash Loan All-In Swarm
pub mod launch_swarm;      // Own Launch Swarm
pub mod fake_shill;        // AI KOL Impersonation
pub mod wormhole_bridge;   // Cross-Chain Bridge
pub mod dev_watcher;       // Dev Wallet Zero-Day Edge

pub use backtest::{BacktestEngine, BacktestParams, BacktestResult};
pub use config::Config;
pub use database::Database;
pub use detector::{NewToken, TokenDetector};
pub use filter::{TokenAnalysis, TokenFilter};
pub use geyser::{GeyserDetector, GeyserMonitor};
pub use jito::{JitoBundleManager, TipPriority};
pub use ml_predictor::{MLPredictor, MLPredictorConfig, MLPrediction, FeatureScores};  // NEW
pub use monitor::{MonitorEvent, PriceMonitor};
pub use multi_bundle::{MultiBundleManager, MultiBundleConfig, BundleProvider, BundleResult};  // NEW
pub use notifier::Notifier;
pub use safety::{SafetyChecker, SafetyCheckResult};
pub use social::{SocialChecker, SocialSignal, TokenScore};
pub use strategy::{ConfidenceLevel, CompleteTokenAnalysis, ScaledExitConfig, StrategyEngine};
pub use trader::{Position, PositionStatus, Trader};
pub use webhook::WebhookReceiver;
pub use zerocopy::{BondingCurveRaw, ParsedBondingCurve, parse_price_only};

// V5.0 EXTREME MODE EXPORTS
pub use flash_loan::{FlashLoanManager, FlashLoanResult, WalletArmy};
pub use launch_swarm::{LaunchSwarmManager, LaunchedToken, AIMemeGenerator, MemeMetadata};
pub use fake_shill::{FakeShillManager, TweetGenerator, FakeTweet};
pub use wormhole_bridge::{WormholeBridgeManager, DestinationChain, BridgeTransfer};
pub use dev_watcher::{DevWalletWatcher, DevProfile, FrontrunOpportunity};
