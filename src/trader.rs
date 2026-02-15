//! # Trader Module

use crate::config::Config;
use crate::detector::{BondingCurveData, NewToken};
use crate::database::{CreatorReputation, Database};
use crate::safety::SafetyChecker;
use crate::jito::{JitoBundleManager, TipPriority};
use crate::multi_bundle::{MultiBundleManager, MultiBundleConfig};
use crate::jupiter::JupiterSwapper;
use anyhow::{anyhow, Context, Result};
use chrono::{DateTime, Utc, Local};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use solana_client::rpc_client::RpcClient;
use solana_client::rpc_config::RpcSendTransactionConfig;
use solana_account_decoder::UiAccountData;
use solana_sdk::{
    commitment_config::CommitmentConfig,
    compute_budget::ComputeBudgetInstruction,
    hash::Hash,
    instruction::{AccountMeta, Instruction},
    message::Message,
    pubkey::Pubkey,
    signature::{Keypair, Signature, Signer},
    system_instruction,
    transaction::Transaction,
};
use std::collections::{HashMap, HashSet};
use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{RwLock, Mutex};
use tracing::{debug, error, info, warn};
use uuid::Uuid;
use yellowstone_grpc_client::GeyserGrpcClient;
use yellowstone_grpc_proto::geyser::{SubscribeRequest, SubscribeRequestFilterTransactions, CommitmentLevel, SubscribeUpdateTransactionInfo};
use tonic::transport::Channel;

/// Pump.fun Program ID
const PUMP_FUN_PROGRAM_ID: &str = "6EF8rrecthR5Dkzon8Nwu78hRvfCKubJ14M5uBEwF6P";

/// Fee Program ID (new - for creator fees)
const FEE_PROGRAM_ID: &str = "pfeeUxB6jkeY1Hxd7CsFCAjcbHA9rWtchMGdZ6VojVZ";

/// Token-2022 Program ID
const TOKEN_2022_PROGRAM_ID: &str = "TokenzQdMnRZ612GmcNwD3CyYRX34d90f9jP8Z9e5t";

/// RAII guard for in-flight purchases
/// Automatically removes token from in_flight set when dropped
struct InFlightGuard {
    mint_address: String,
    in_flight: Arc<RwLock<HashSet<String>>>,
}

impl Drop for InFlightGuard {
    fn drop(&mut self) {
        // Schedule async cleanup
        let mint = self.mint_address.clone();
        let in_flight = Arc::clone(&self.in_flight);
        tokio::spawn(async move {
            in_flight.write().await.remove(&mint);
        });
    }
}

/// Global Volume Accumulator PDA (derived from "global_volume_accumulator" seed)
fn get_global_volume_accumulator() -> Pubkey {
    let program_id = Pubkey::from_str(PUMP_FUN_PROGRAM_ID).unwrap();
    let (pda, _bump) = Pubkey::find_program_address(
        &[b"global_volume_accumulator"],
        &program_id,
    );
    pda
}

/// User Volume Accumulator PDA (derived from "user_volume_accumulator" + user pubkey)
fn derive_user_volume_accumulator(user: &Pubkey) -> Pubkey {
    let program_id = Pubkey::from_str(PUMP_FUN_PROGRAM_ID).unwrap();
    let (pda, _bump) = Pubkey::find_program_address(
        &[b"user_volume_accumulator", user.as_ref()],
        &program_id,
    );
    pda
}

/// Creator Vault PDA (derived from "creator-vault" + creator pubkey)
fn derive_creator_vault(creator: &Pubkey) -> Pubkey {
    let program_id = Pubkey::from_str(PUMP_FUN_PROGRAM_ID).unwrap();
    let (pda, _bump) = Pubkey::find_program_address(
        &[b"creator-vault", creator.as_ref()],
        &program_id,
    );
    pda
}

/// Fee Config PDA from fee program
fn derive_fee_config(fee_program: &Pubkey) -> Pubkey {
    // The fee config uses a specific config pubkey as seed
    // Config pubkey bytes from IDL: [1, 86, 224, 246, 147, 102, 90, 207, 68, 219, 21, 104, 191, 23, 91, 170, 81, 137, 203, 151, 245, 210, 255, 59, 101, 93, 43, 182, 253, 109, 24, 176]
    let config_bytes: [u8; 32] = [1, 86, 224, 246, 147, 102, 90, 207, 68, 219, 21, 104, 191, 23, 91, 170, 81, 137, 203, 151, 245, 210, 255, 59, 101, 93, 43, 182, 253, 109, 24, 176];
    let (pda, _bump) = Pubkey::find_program_address(
        &[b"fee_config", &config_bytes],
        fee_program,
    );
    pda
}

/// Position Status
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum PositionStatus {
    /// Position open
    Open,
    /// Closed with profit
    ClosedProfit,
    /// Closed with loss    
    ClosedLoss,
    /// Closed due to timeout (TP/SL not hit within time limit)
    ClosedTimeout,
    /// Closed manually
    ClosedManual,
    /// Error during closing
    Error(String),
}

/// Bonding Curve Health Check Result (for anti-dev-dump)
#[derive(Debug, Clone)]
pub struct BondingCurveHealth {
    /// Current SOL in bonding curve
    pub current_sol_pumped: f64,
    /// SOL drop since initial detection (%)
    pub sol_dropped_percent: f64,
    /// Growth since detection (%)
    pub growth_percent: f64,
    /// Is healthy (no dump detected)
    pub is_healthy: bool,
}

/// Represents an open position
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Position {
    /// Unique position ID
    pub id: Uuid,
    
    /// Token mint address
    pub mint_address: String,
    
    /// Token symbol
    pub symbol: Option<String>,
    
    /// Token creator address (needed for sell)
    pub creator: String,
    
    /// Amount of tokens purchased
    pub amount_tokens: u64,
    
    /// Amount of SOL spent (in lamports)
    pub amount_sol_lamports: u64,
    
    /// Entry price (SOL per token)
    pub entry_price: f64,
    
    /// Current price
    pub current_price: f64,
    
    /// Time opened
    pub opened_at: DateTime<Utc>,
    
    /// Time closed
    pub closed_at: Option<DateTime<Utc>>,
    
    /// Position status
    pub status: PositionStatus,
    
    /// Buy transaction signature   
    pub buy_signature: String,
    
    /// Sell transaction signature
    pub sell_signature: Option<String>,
    
    /// Realized P&L (in SOL)
    pub realized_pnl_sol: Option<f64>,
    
    /// Take Profit level (in %)
    pub take_profit_percent: Decimal,
    
    /// Stop Loss level (in %)
    pub stop_loss_percent: Decimal,
}

impl Position {
    /// Calculates unrealized P&L in %
    pub fn unrealized_pnl_percent(&self) -> f64 {
        if self.entry_price == 0.0 {
            return 0.0;
        }
        ((self.current_price - self.entry_price) / self.entry_price) * 100.0
    }
    
    /// Calculates unrealized P&L in SOL
    pub fn unrealized_pnl_sol(&self) -> f64 {
        // Use price ratio to calculate P&L (avoids token decimal issues)
        let entry_value = self.amount_sol_lamports as f64 / 1_000_000_000.0;
        let price_ratio = if self.entry_price > 0.0 {
            self.current_price / self.entry_price
        } else {
            1.0
        };
        let current_value = entry_value * price_ratio;
        current_value - entry_value
    }
    
    /// Checks if the position should be closed (TP or SL)
    pub fn should_close(&self) -> Option<PositionStatus> {
        let pnl_percent = self.unrealized_pnl_percent();
        let tp = self.take_profit_percent.to_string().parse::<f64>().unwrap_or(300.0);
        let sl = self.stop_loss_percent.to_string().parse::<f64>().unwrap_or(50.0);
        
        if pnl_percent >= tp {
            Some(PositionStatus::ClosedProfit)
        } else if pnl_percent <= -sl {
            Some(PositionStatus::ClosedLoss)
        } else {
            None
        }
    }
}

/// Trader - executes trades
pub struct Trader {
    /// Configuration
    config: Arc<Config>,
    
    /// RPC client
    rpc_client: Arc<RpcClient>,
    
    /// Database
    database: Arc<Database>,
    
    /// Keypair for signing transactions
    keypair: Arc<Keypair>,
    
    /// Active positions
    positions: Arc<RwLock<Vec<Position>>>,
    
    /// Daily statistics
    daily_stats: Arc<RwLock<DailyStats>>,
    
    /// Cached recent blockhash (refreshed every 30s for speed)
    cached_blockhash: Arc<RwLock<(solana_sdk::hash::Hash, std::time::Instant)>>,
    
    /// In-memory Creator Reputation Cache (0ms lookup)
    creator_cache: Arc<RwLock<HashMap<String, CreatorReputation>>>,
    
    /// In-flight purchases (prevents race condition duplicates)
    in_flight_purchases: Arc<RwLock<HashSet<String>>>,
    
    /// Cached SOL balance (prevents race condition in parallel buys)
    cached_balance: Arc<RwLock<f64>>,
    
    /// Last balance check timestamp
    last_balance_check: Arc<RwLock<chrono::DateTime<chrono::Utc>>>,
    
    /// Jito Bundle Manager for priority transactions

    /// Multi-Provider Bundle Manager (Jito + Nozomi + FastLanes)
    multi_bundle: Option<Arc<MultiBundleManager>>,
    jito_manager: Option<Arc<JitoBundleManager>>,
    
    /// Whether to use Jito bundles
    use_jito: bool,
    
    /// Jupiter swapper for fallback sells (when token migrated to Raydium)
    jupiter_swapper: Option<Arc<JupiterSwapper>>,
    
    /// Whether to use Jupiter fallback for failed sells
    enable_raydium_fallback: bool,
}

/// Daily trading statistics
#[derive(Debug, Clone, Default)]
pub struct DailyStats {
    /// Number of trades
    pub trade_count: u32,
    
    /// Total P&L in SOL
    pub total_pnl_sol: f64,
    
    /// Spent SOL
    pub spent_sol: f64,
    
    /// Number of wins
    pub wins: u32,
    
    /// Number of losses
    pub losses: u32,
    
    /// Consecutive losses
    pub consecutive_losses: u32,
    
    /// Last reset date
    pub last_reset: DateTime<Utc>,
    
    /// Sum of all winning trade P&L percentages (for calculating average)
    pub total_win_pct: f64,
    
    /// Sum of all losing trade P&L percentages (absolute value)
    pub total_loss_pct: f64,
}

impl DailyStats {
    /// Resets statistics if a new day has started (00:00 Local Time)
    pub fn maybe_reset(&mut self) {
        let now = Local::now();
        let today = now.date_naive();
        
        let last_reset_local = self.last_reset.with_timezone(&Local).date_naive();

        if last_reset_local != today {
            info!("📅 New day detected! Resetting daily stats. Previous: {} trades, {:.4} SOL P&L", 
                self.trade_count, self.total_pnl_sol);
            
            *self = DailyStats {
                last_reset: Utc::now(),
                ..Default::default()
            };
        }
    }
    
    /// Calculate win rate (0.0 - 1.0)
    pub fn win_rate_decimal(&self) -> f64 {
        if self.trade_count == 0 {
            return 0.15; // Default assumption: 15% win rate
        }
        self.wins as f64 / self.trade_count as f64
    }
    
    /// Calculate Kelly Criterion position size
    /// Kelly = (win_rate * avg_win - loss_rate * avg_loss) / avg_win
    /// Uses REAL historical averages, not TP/SL targets!
    /// With half-Kelly for safety
    pub fn kelly_fraction(&self, tp_fallback: f64, sl_fallback: f64) -> f64 {
        let win_rate = self.win_rate_decimal();
        let loss_rate = 1.0 - win_rate;
        
        // Calculate REAL average win/loss from historical data
        let avg_win_pct = if self.wins > 0 {
            (self.total_win_pct / self.wins as f64).max(10.0) // Min 10% to avoid division issues
        } else {
            tp_fallback // Fallback to TP target if no wins yet
        };
        
        let avg_loss_pct = if self.losses > 0 {
            (self.total_loss_pct / self.losses as f64).max(10.0) // Min 10%
        } else {
            sl_fallback // Fallback to SL target if no losses yet
        };
        
        let avg_win = avg_win_pct / 100.0; // Convert % to decimal
        let avg_loss = avg_loss_pct / 100.0;
        
        if avg_win <= 0.0 {
            return 0.01; // Minimum 1% of bankroll
        }
        
        // CORRECT Kelly formula: (p*W - q*L) / W where p=win_rate, q=loss_rate
        let kelly = (win_rate * avg_win - loss_rate * avg_loss) / avg_win;
        
        // Half-Kelly for safety (conservative), with dynamic cap
        let half_kelly = (kelly * 0.5).max(0.0); // Never negative
        
        // Dynamic max Kelly based on sample size and win rate
        let max_kelly = if self.trade_count >= 50 && win_rate > 0.8 {
            0.15 // 15% at high confidence (80%+ WR, 50+ trades)
        } else if self.trade_count >= 30 && win_rate > 0.7 {
            0.12 // 12% at medium confidence (70%+ WR, 30+ trades)
        } else if self.trade_count >= 10 {
            0.10 // 10% with some history (10+ trades)
        } else {
            0.05 // 5% conservative for new bots (<10 trades)
        };
        
        let final_kelly = half_kelly.clamp(0.01, max_kelly);
        
        // Log Kelly calculation for debugging
        if self.trade_count > 0 {
            tracing::debug!(
                "📊 Kelly: WR={:.1}%, AvgWin={:.1}%, AvgLoss={:.1}%, Kelly={:.3}, Half={:.3}, Final={:.3} ({:.1}% bankroll)",
                win_rate * 100.0, avg_win_pct, avg_loss_pct, kelly, half_kelly, final_kelly, final_kelly * 100.0
            );
        }
        
        final_kelly
    }
    
    /// Records a trade result with P&L percentage for Kelly Criterion
    pub fn record_trade(&mut self, pnl_sol: f64, pnl_pct: f64, is_win: bool) {
        self.trade_count += 1;
        self.total_pnl_sol += pnl_sol;
        
        if is_win {
            self.wins += 1;
            self.consecutive_losses = 0;
            self.total_win_pct += pnl_pct.abs(); // Accumulate winning %
        } else {
            self.losses += 1;
            self.consecutive_losses += 1;
            self.total_loss_pct += pnl_pct.abs(); // Accumulate losing % (absolute)
        }
    }
    
    /// Win rate in %
    pub fn win_rate(&self) -> f64 {
        if self.trade_count == 0 {
            return 0.0;
        }
        (self.wins as f64 / self.trade_count as f64) * 100.0
    }
}

impl Trader {
    /// Creates a new trader instance   
    pub fn new(config: Arc<Config>, rpc_client: Arc<RpcClient>, database: Arc<Database>) -> Result<Self> {
        // Use from_base58_string - the simplest solution
        // Detect key format (JSON array of bytes vs Base58 string)
        let private_key = &config.wallet.private_key.trim();
        let keypair = if private_key.starts_with('[') {
            info!("🔑 Detected JSON format for private key");
            let cleaned = private_key.replace(['[', ']', '"', '\'', '\n', '\r'], "");
            let bytes_res: Result<Vec<u8>, _> = cleaned
                .split(',')
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .map(|s| s.parse::<u8>().map_err(|e| anyhow!("Failed to parse token '{}': {}", s, e)))
                .collect();
                
            let bytes = bytes_res?;
            Keypair::from_bytes(&bytes).map_err(|e| anyhow!("Failed to create keypair from bytes: {}", e))?
        } else {
            info!("🔑 Detected Base58 format for private key");
            Keypair::from_base58_string(private_key)
        };
        
        info!("🔑 Keypair loaded successfully, pubkey: {}", keypair.pubkey());
        
        // Pre-fetch initial blockhash
        let initial_blockhash = rpc_client.get_latest_blockhash().unwrap_or_default();
        
        // Load daily stats from DB (synchronously block to ensure consistency on startup)
        let daily_stats = tokio::task::block_in_place(|| {
            tokio::runtime::Handle::current().block_on(async {
                match database.get_today_stats().await {
                    Ok(Some(record)) => {
                        info!("📊 Loaded daily stats for {}: {} trades, {:.4} SOL P&L", 
                            record.date, record.trade_count, record.total_pnl_sol);
                        
                        DailyStats {
                            trade_count: record.trade_count as u32,
                            wins: record.wins as u32,
                            losses: record.losses as u32,
                            total_pnl_sol: record.total_pnl_sol,
                            spent_sol: record.spent_sol,
                            consecutive_losses: record.consecutive_losses as u32,
                            last_reset: Utc::now(), // Assume loaded is valid for now
                            total_win_pct: 0.0, // Historical P&L % not stored in simple daily table
                            total_loss_pct: 0.0,
                        }
                    },
                    Ok(None) => {
                        info!("📊 No stats for today, starting fresh.");
                        DailyStats {
                            last_reset: Utc::now(),
                            ..Default::default()
                        }
                    },
                    Err(e) => {
                        error!("❌ Failed to load daily stats: {:?}", e);
                        DailyStats::default()
                    }
                }
            })
        });

        // Initialize Jito Bundle Manager BEFORE moving keypair
        let use_jito = std::env::var("USE_JITO_BUNDLES")
            .map(|v| v.to_lowercase() == "true")
            .unwrap_or(false);
        
        let jito_manager = if use_jito {
            let tip = std::env::var("JITO_TIP_LAMPORTS")
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(100_000u64);
            info!("🚀 Jito Bundles ENABLED with {} lamports tip", tip);
            // Clone keypair BEFORE wrapping in Arc
            Some(Arc::new(JitoBundleManager::new(Arc::new(keypair.insecure_clone())).with_tip_lamports(tip)))
        } else {
            info!("📡 Using standard RPC (Jito disabled)");
            None
        };

        // Initialize Multi-Bundle Manager if enabled
        let enable_multi_bundle = std::env::var("ENABLE_MULTI_BUNDLE")
            .map(|v| v.to_lowercase() == "true")
            .unwrap_or(false);

        let multi_bundle = if enable_multi_bundle {
            info!("🚀 Multi-Bundle System INITIALIZING (Jito + Nozomi + FastLanes)...");
            // Use default config for now
            let mb_config = MultiBundleConfig::default();
            let mb = MultiBundleManager::new(Arc::new(keypair.insecure_clone()), mb_config);
            info!("✅ Multi-Bundle System READY");
            Some(Arc::new(mb))
        } else {
            None
        };
        
        Ok(Self {
            config,
            rpc_client,
            database: Arc::clone(&database),
            keypair: Arc::new(keypair),
            positions: Arc::new(RwLock::new(Vec::new())),
            daily_stats: Arc::new(RwLock::new(daily_stats)),
            cached_blockhash: Arc::new(RwLock::new((initial_blockhash, std::time::Instant::now()))),
            creator_cache: Arc::new(RwLock::new(HashMap::new())),
            in_flight_purchases: Arc::new(RwLock::new(HashSet::new())),
            cached_balance: Arc::new(RwLock::new(0.0)),
            last_balance_check: Arc::new(RwLock::new(chrono::Utc::now())),
            jito_manager,
            multi_bundle,
            use_jito,
            jupiter_swapper: {
                let enable = std::env::var("ENABLE_RAYDIUM_FALLBACK")
                    .map(|v| v.to_lowercase() == "true")
                    .unwrap_or(false);
                if enable {
                    info!("🔄 Jupiter/Raydium fallback ENABLED");
                    // Use cloned keypair for Jupiter (before Arc wrapping in new())
                    None  // Will be initialized lazily when needed
                } else {
                    info!("📡 Jupiter fallback disabled");
                    None
                }
            },
            enable_raydium_fallback: std::env::var("ENABLE_RAYDIUM_FALLBACK")
                .map(|v| v.to_lowercase() == "true")
                .unwrap_or(false),
        })
    }
    
    // ==========================================
    // === CREATOR REPUTATION METHODS ===
    // ==========================================
    
    /// Ładuje reputacje z bazy do in-memory cache
    pub async fn load_creator_reputations(&self, db: &crate::database::Database) -> Result<usize> {
        let reputations = db.get_all_creator_reputations().await?;
        let count = reputations.len();
        
        let mut cache = self.creator_cache.write().await;
        for rep in reputations {
            cache.insert(rep.creator_address.clone(), rep);
        }
        
        info!("📋 Loaded {} creator reputations to in-memory cache", count);
        Ok(count)
    }
    
    /// Sprawdza reputację twórcy (0ms - z cache)
    pub async fn check_creator_reputation(&self, creator_address: &str) -> Option<CreatorReputation> {
        let cache = self.creator_cache.read().await;
        cache.get(creator_address).cloned()
    }
    
    /// Sprawdza czy twórca jest zbanowany (0ms)
    pub async fn is_creator_blacklisted(&self, creator_address: &str) -> bool {
        let cache = self.creator_cache.read().await;
        cache.get(creator_address)
            .map(|rep| rep.is_blacklisted)
            .unwrap_or(false)
    }
    
    /// Pobiera priority score twórcy (0ms)
    pub async fn get_creator_priority(&self, creator_address: &str) -> f64 {
        let cache = self.creator_cache.read().await;
        cache.get(creator_address)
            .map(|rep| rep.priority_score())
            .unwrap_or(50.0) // Neutral dla nieznanych (50.0 = neutralny score, pozwala trading)
    }
    
    /// Aktualizuje reputację po zamkniętej pozycji
    pub async fn update_creator_reputation(
        &self,
        creator_address: &str,
        pnl_sol: f64,
        pnl_percent: f64,
        db: Option<&crate::database::Database>,
    ) -> Result<()> {
        let mut cache = self.creator_cache.write().await;
        
        let rep = cache.entry(creator_address.to_string())
            .or_insert_with(|| CreatorReputation::new(creator_address.to_string()));
        
        rep.update_after_trade(pnl_sol, pnl_percent);
        
        // Log zmian
        if rep.is_blacklisted {
            warn!(
                "⛔ Creator {} auto-blacklisted! {} trades, {:.1}% win rate, {:.4} SOL total P&L",
                creator_address,
                rep.total_trades,
                rep.win_rate() * 100.0,
                rep.total_pnl_sol
            );
        } else {
            info!(
                "📊 Creator {} updated: {} trades, {:.1}% win rate, priority: {:.1}",
                creator_address,
                rep.total_trades,
                rep.win_rate() * 100.0,
                rep.priority_score()
            );
        }
        
        // Zapisz do bazy (opcjonalnie)
        if let Some(db) = db {
            db.save_creator_reputation(rep).await?;
        }
        
        Ok(())
    }
    
    /// Pobiera statystyki creator cache
    pub async fn get_creator_cache_stats(&self) -> (usize, usize, usize) {
        let cache = self.creator_cache.read().await;
        let total = cache.len();
        let blacklisted = cache.values().filter(|r| r.is_blacklisted).count();
        let good = cache.values()
            .filter(|r| r.total_trades >= 3 && r.win_rate() >= 0.6)
            .count();
        (total, blacklisted, good)
    }
    
    /// Getter do creator_cache dla zadań w tle
    pub fn get_creator_cache(&self) -> Arc<RwLock<HashMap<String, CreatorReputation>>> {
        Arc::clone(&self.creator_cache)
    }
    
    /// Getter do cached_balance dla zadań w tle
    pub fn get_cached_balance(&self) -> Arc<RwLock<f64>> {
        Arc::clone(&self.cached_balance)
    }
    
    /// Getter do keypair (dla Jito bundle manager)
    pub fn get_keypair(&self) -> Arc<Keypair> {
        Arc::clone(&self.keypair)
    }
    
    /// Pobiera win rate twórcy (dla strategy engine)
    pub async fn get_creator_win_rate(&self, creator_address: &str) -> Option<f64> {
        let cache = self.creator_cache.read().await;
        cache.get(creator_address)
            .filter(|rep| rep.total_trades >= 1) // Min 1 trade - use any available data
            .map(|rep| rep.win_rate())
    }
    
    /// Get cached blockhash (refreshes if older than 30s)
    async fn get_cached_blockhash(&self) -> Result<solana_sdk::hash::Hash> {
        let cache = self.cached_blockhash.read().await;
        let (hash, timestamp) = *cache;
        
        // Blockhash is valid for ~60s, refresh every 30s to be safe
        if timestamp.elapsed().as_secs() < 30 {
            return Ok(hash);
        }
        drop(cache);
        
        // Refresh blockhash
        self.refresh_blockhash().await
    }
    
    /// Refreshes blockhash cache (can be called proactively from background task)
    pub async fn refresh_blockhash(&self) -> Result<solana_sdk::hash::Hash> {
        let new_hash = self.rpc_client.get_latest_blockhash()?;
        let mut cache = self.cached_blockhash.write().await;
        *cache = (new_hash, std::time::Instant::now());
        Ok(new_hash)
    }
    
    /// Checks if a new trade can be executed
    pub async fn can_trade(&self) -> Result<bool> {
        let mut stats = self.daily_stats.write().await;
        stats.maybe_reset();
        
        let config = &self.config;
        
        // Check daily spend limit
        let max_daily = config.trading.max_daily_spend_sol.to_string().parse::<f64>().unwrap_or(1.0);
        if stats.spent_sol >= max_daily {
            warn!("Daily spend limit reached: {:.4} SOL", stats.spent_sol);
            return Ok(false);
        }
        
        // Check consecutive loss limit
        let max_losses = config.safety.max_consecutive_losses;
        if stats.consecutive_losses >= max_losses {
            warn!(
                "Consecutive loss limit reached: {}",
                stats.consecutive_losses
            );
            return Ok(false);
        }
        
        // Check position limit
        let positions = self.positions.read().await;
        let open_positions = positions.iter().filter(|p| p.status == PositionStatus::Open).count();
        if open_positions >= config.trading.max_concurrent_positions {
            debug!("Max concurrent positions reached: {}", open_positions);
            return Ok(false);
        }
        
        // Check daily loss limit
        let check_start = std::time::Instant::now();
        let daily_loss_limit = config.safety.daily_loss_limit_percent.to_string().parse::<f64>().unwrap_or(20.0);
        let balance = self.get_sol_balance().await.unwrap_or(0.0);
        if balance > 0.0 {
            let starting_balance = balance + stats.spent_sol; // Reconstruct starting balance
            let loss_percent = if starting_balance > 0.0 { (-stats.total_pnl_sol / starting_balance) * 100.0 } else { 0.0 };
            info!("🔍 Daily Loss Check: current_loss={:.2}%, limit={:.2}%, check_time={:.2}ms", 
                  loss_percent, daily_loss_limit, check_start.elapsed().as_secs_f64() * 1000.0);
            if loss_percent >= daily_loss_limit {
                warn!("⛔ Daily loss limit reached: {:.2}% >= {:.2}% (check took {:.2}ms)", 
                      loss_percent, daily_loss_limit, check_start.elapsed().as_secs_f64() * 1000.0);
                return Ok(false);
            }
        }
        
        // Check minimum reserve - dynamic based on bet size
        let min_reserve_sol = config.trading.bet_size_sol.to_string().parse::<f64>().unwrap_or(0.005) * 0.5; // Dynamic: 50% of bet_size as reserve
        let bet_size = config.trading.bet_size_sol.to_string().parse::<f64>().unwrap_or(0.005);
        if balance < min_reserve_sol + bet_size {
            warn!("Insufficient balance: {:.4} SOL (need {:.4} SOL: {:.4} reserve + {:.4} bet)", 
                balance, min_reserve_sol + bet_size, min_reserve_sol, bet_size);
            return Ok(false);
        }
        
        Ok(true)
    }
    
    /// Buys a token
    pub async fn buy(&self, token: &NewToken) -> Result<Position> {
        // Use standard path (will check token program)
        self.fast_buy(token, None).await
    }
    
    /// Fast buy with pre-checked token program (avoids duplicate RPC call)
    pub async fn fast_buy(&self, token: &NewToken, token_program: Option<Pubkey>) -> Result<Position> {
        info!("📈 Buying token: {} ({})", 
            token.symbol.as_deref().unwrap_or("Unknown"), 
            token.mint_address
        );
        
        // === ATOMIC DUPLICATE CHECK WITH RAII GUARD ===
        // Use in_flight_purchases to prevent race condition between parallel tasks
        let _guard = {
            let mut in_flight = self.in_flight_purchases.write().await;
            
            // Check if already processing this token
            if !in_flight.insert(token.mint_address.clone()) {
                warn!("⛔ RACE CONDITION: Another task is already buying {}", token.mint_address);
                return Err(anyhow!("Purchase already in progress"));
            }
            
            // Also check existing positions
            let positions = self.positions.read().await;
            if positions.iter().any(|p| p.mint_address == token.mint_address && p.status == PositionStatus::Open) {
                // Remove from in_flight since we're not proceeding
                in_flight.remove(&token.mint_address);
                warn!("⛔ DUPLICATE: Already have open position for {}", token.mint_address);
                return Err(anyhow!("Already have open position for this token"));
            }
            
            // Create RAII guard that will auto-cleanup on drop (success or error)
            InFlightGuard {
                mint_address: token.mint_address.clone(),
                in_flight: Arc::clone(&self.in_flight_purchases),
            }
        };
        // _guard will automatically remove from in_flight when function exits
        
        // Check if dry run
        if self.config.development.dry_run {
            info!("🧪 DRY RUN - simulating buy");
            return self.simulate_buy(token).await;
        }
        
        // Use pre-calculated bonding curve address from webhook/detector (saves ~5ms PDA calculation)
        let bonding_curve_address = if token.bonding_curve_address.is_empty() {
            let bc = self.calculate_bonding_curve_address(&token.mint_address)?;
            warn!("⚠️ Bonding curve NOT pre-loaded, had to calculate: {}", bc);
            bc
        } else {
            debug!("⚡ Using pre-loaded bonding curve: {}", token.bonding_curve_address);
            token.bonding_curve_address.clone()
        };
        
        // PARALLEL RPC OPTIMIZATION: Fetch bonding curve AND token program simultaneously
        // This saves ~20-40ms by avoiding sequential RPC calls
        let fetch_start = std::time::Instant::now();
        let mint_pubkey = Pubkey::from_str(&token.mint_address)?;
        
        // RETRY LOGIC: Bonding curve might not exist yet (WebSocket arrives before blockchain finalized)
        // Try 10 times with 150ms delay between attempts (1.5s total max wait)
        // This is needed because WebSocket detection is 1-2s faster than blockchain finalization
        let bc_future = async {
            for attempt in 1..=10 {
                match self.get_bonding_curve_data(&bonding_curve_address).await {
                    Ok(bc) => {
                        if attempt > 1 {
                            info!("✅ Bonding curve found on attempt {}/10 for {}", attempt, token.mint_address);
                        }
                        return Ok(bc);
                    }
                    Err(e) if e.to_string().contains("AccountNotFound") && attempt < 10 => {
                        if attempt <= 3 || attempt == 5 {
                            warn!("⏳ Retry {}/10: Bonding curve not found yet for {}, waiting 150ms...", 
                                attempt, token.mint_address);
                        }
                        tokio::time::sleep(tokio::time::Duration::from_millis(150)).await;
                    }
                    Err(e) => return Err(e),
                }
            }
            Err(anyhow!("Bonding curve not found after 10 retries (1.5s)"))
        };
        
        let tp_future = async {
            if token_program.is_some() {
                Ok(token_program.unwrap())
            } else {
                self.get_token_program_for_mint(&mint_pubkey)
            }
        };
        
        let (bonding_curve_result, token_program_result) = tokio::join!(bc_future, tp_future);
        let fetch_duration = fetch_start.elapsed();
        
        // Log critical path latency
        if fetch_duration.as_millis() > 200 {
            warn!("⚠️ SLOW RPC FETCH: {:.2}ms for bonding curve + token program", fetch_duration.as_millis());
        } else {
            debug!("⚡ RPC Fetch: {:.2}ms", fetch_duration.as_millis());
        }

        let bonding_curve = bonding_curve_result?;
        let resolved_token_program = token_program_result?;
        
        // === TOKEN PROGRAM INFO ===
        // Log which token program is used (SPL Token or Token-2022)
        // Pump.fun now supports both - use appropriate instruction format
        let token_2022_program = Pubkey::from_str("TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb").unwrap();
        let is_token_2022 = resolved_token_program == token_2022_program;
        if is_token_2022 {
            info!("🔷 Token-2022 detected: {} - using NEW format (16 accounts)", token.mint_address);
        } else {
            debug!("🔶 SPL Token detected: {} - using OLD format (14 accounts)", token.mint_address);
        }
        
        // === SAFETY CHECKS (Honeypot, Authority, Tax) ===
        // Run quick on-chain safety checks (~30-50ms total)
        if self.config.filtering.enable_safety_checks {
            info!("🛡️ Running safety checks...");
            let safety_start = std::time::Instant::now();
            let safety_checker = SafetyChecker::new(
                Arc::clone(&self.rpc_client),
                Arc::clone(&self.keypair),
            );
            
            match safety_checker.quick_safety_check(&token.mint_address, &bonding_curve_address).await {
                Ok(result) if !result.passed => {
                    let reason = result.rejection_reason.unwrap_or_else(|| "Unknown".to_string());
                    warn!("🚨 SAFETY CHECK FAILED for {}: {}", token.mint_address, reason);
                    return Err(anyhow!("Safety check failed: {}", reason));
                }
                Ok(result) => {
                    let elapsed = safety_start.elapsed();
                    if let Some(fee) = result.transfer_fee_percent {
                        info!("✅ Safety checks passed in {:?} (transfer fee: {}%)", elapsed, fee);
                    } else {
                        info!("✅ Safety checks passed in {:?}", elapsed);
                    }
                }
                Err(e) => {
                    // Log but don't block on safety check errors (token might be too new)
                    warn!("⚠️ Safety check error (continuing): {}", e);
                }
            }
        }
        
        // === CREATOR REPUTATION CHECK (0ms - in-memory) ===
        // Check if the creator is blacklisted based on past trade history
        let step1_start = std::time::Instant::now();
        info!("🔍 Step 1: Checking creator blacklist status... [START]");
        if self.is_creator_blacklisted(&token.creator).await {
            let elapsed_ms = step1_start.elapsed().as_secs_f64() * 1000.0;
            warn!(
                "⛔ CREATOR BLACKLISTED: {} - skipping token {} [check_time={:.3}ms]",
                token.creator, token.mint_address, elapsed_ms
            );
            return Err(anyhow!("Creator {} is blacklisted", token.creator));
        }
        let step1_elapsed = step1_start.elapsed().as_secs_f64() * 1000.0;
        info!("✅ Step 1 complete: Creator not blacklisted [latency={:.3}ms]", step1_elapsed);
        
        // CREATOR PRIORITY ENFORCEMENT: Skip creators with <30% win rate
        let step2_start = std::time::Instant::now();
        info!("🔍 Step 2: Checking creator priority... [START]");
        let creator_priority = self.get_creator_priority(&token.creator).await;
        let step2_fetch_time = step2_start.elapsed().as_secs_f64() * 1000.0;
        info!("📊 Step 2 Data Fetch: priority={:.1}%, db_query_time={:.3}ms", creator_priority, step2_fetch_time);
        
        // Skip bad creators (win rate <20%)
        if creator_priority < 20.0 && creator_priority != 50.0 { // 50.0 = neutral/unknown, lowered from 30%
            warn!(
                "⛔ SKIP BAD CREATOR: {} has {:.1}% win rate (minimum: 20%) [total_time={:.3}ms]",
                token.creator, creator_priority, step2_start.elapsed().as_secs_f64() * 1000.0
            );
            return Err(anyhow!("Creator {} has low win rate: {:.1}%", token.creator, creator_priority));
        }
        
        if creator_priority > 70.0 {
            info!("🌟 HIGH-PRIORITY CREATOR: {} (score: {:.1}%, eval_time={:.3}ms)", 
                  token.creator, creator_priority, step2_start.elapsed().as_secs_f64() * 1000.0);
        } else if creator_priority >= 30.0 && creator_priority != 50.0 {
            info!("✅ ACCEPTABLE CREATOR: {} (score: {:.1}%, eval_time={:.3}ms)", 
                  token.creator, creator_priority, step2_start.elapsed().as_secs_f64() * 1000.0);
        } else {
            info!("❔ NEUTRAL CREATOR: {} (score: {:.1}%, eval_time={:.3}ms)", 
                  token.creator, creator_priority, step2_start.elapsed().as_secs_f64() * 1000.0);
        }
        let step2_elapsed = step2_start.elapsed().as_secs_f64() * 1000.0;
        info!("✅ Step 2 complete: Creator priority = {:.1}, [total_latency={:.3}ms]", creator_priority, step2_elapsed);
        
        // === FIRST-BUYER DETECTION (GRADUAL BET SIZING) ===
        // Check how much SOL has been pumped into this token already
        // Apply gradual bet size reduction based on how late we are:
        // 0-1 SOL:   100% of Kelly bet (we're early! 🎯)
        // 1-3 SOL:   80% of Kelly bet (slightly late ⚠️)
        // 3-5 SOL:   50% of Kelly bet (very late 🐌)
        // >5 SOL:    SKIP (too late ❌)
        let step3_start = std::time::Instant::now();
        info!("🔍 Step 3: Checking SOL pumped (first-buyer detection)... [START]");
        let sol_pumped = bonding_curve.real_sol_reserves as f64 / 1_000_000_000.0;
        let step3_calc_time = step3_start.elapsed().as_secs_f64() * 1000.0;
        info!("✅ Step 3: SOL pumped = {:.4} [calculation_time={:.3}ms]", sol_pumped, step3_calc_time);
        
        // === 2026 TREND: STRICTER ENTRY RULES ===
        // Top strategies: Only <3 SOL pumped, skip moderate/late entirely
        let step4_start = std::time::Instant::now();
        info!("🔍 Step 4: Calculating first_buyer_multiplier (STRICT 2026 rules)... [START]");
        let first_buyer_multiplier = if sol_pumped > 3.0 {
            // >3 SOL: HARD SKIP - too late for profitable entry
            warn!(
                "⛔ STRICT SKIP: {:.4} SOL pumped > 3.0 SOL limit (2026 rules)",
                sol_pumped
            );
            return Err(anyhow!("Too late - {:.4} SOL pumped (strict limit: 3.0 SOL)", sol_pumped));
        } else if sol_pumped > 2.0 {
            // 2-3 SOL: Use 50% of Kelly bet (borderline entry)
            info!("⚠️ BORDERLINE ENTRY: {:.4} SOL pumped → using 50% bet size", sol_pumped);
            0.5
        } else if sol_pumped > 1.0 {
            // 1-2 SOL: Use 80% of Kelly bet (good entry)
            info!("⚡ GOOD ENTRY: {:.4} SOL pumped → using 80% bet size", sol_pumped);
            0.8
        } else {
            // 0-1 SOL: Full Kelly bet - we're early!
            if sol_pumped > 0.0 {
                info!("🎯 EARLY ENTRY: {:.4} SOL pumped → using 100% bet size", sol_pumped);
            } else {
                info!("🏁 FIRST BUYER: 0 SOL pumped → using 100% bet size");
            }
            1.0
        };
        let step4_elapsed = step4_start.elapsed().as_secs_f64() * 1000.0;
        info!("✅ Step 4 complete: first_buyer_multiplier = {:.2}, [decision_time={:.3}ms]", first_buyer_multiplier, step4_elapsed);
        
        // Get creator from bonding curve (more reliable than from transaction parsing)
        let step5_start = std::time::Instant::now();
        info!("🔍 Step 5: Getting creator address... [START]");
        let creator_address = bonding_curve.creator.clone()
            .or_else(|| if !token.creator.is_empty() { Some(token.creator.clone()) } else { None })
            .ok_or_else(|| anyhow!("Could not determine token creator"))?;
        let step5_elapsed = step5_start.elapsed().as_secs_f64() * 1000.0;
        info!("✅ Step 5 complete: creator_address = {} [parse_time={:.3}ms]", creator_address, step5_elapsed);
        
        info!("💰 Bonding curve data: virtual_sol={}, virtual_token={}, creator={}", 
            bonding_curve.virtual_sol_reserves, bonding_curve.virtual_token_reserves, creator_address);
        
        // === KELLY CRITERION POSITION SIZING ===
        // Formula: Kelly = (win_rate * avg_win - (1-win_rate) * avg_loss) / avg_win
        // Rules:
        // 1. Use Half-Kelly for safety: kelly_fraction = kelly * return Err(anyhow!("Too late - {:.4} SOL already pumped (limit: 7.0 SOL)", sol_pumped));
        // 2. Clamp between 1% and 10% of bankroll
        // 3. Multiply by first_buyer_multiplier (1.0, 0.8, or 0.5 based on SOL pumped)
        // 4. Respect balance limits: need 0.15 SOL minimum (0.1 trade + 0.05 fees)
        // 5. Max bet: 100 SOL absolute OR 25% of balance (whichever is smaller)
        // 6. Min bet: base_bet_size from config (typically 0.1 SOL) OR 0.01 SOL
        let base_bet_size = self.config.trading.bet_size_sol.to_string().parse::<f64>().unwrap_or(0.1);
        let tp_pct = self.config.trading.take_profit_percent.to_string().parse::<f64>().unwrap_or(300.0);
        let sl_pct = self.config.trading.stop_loss_percent.to_string().parse::<f64>().unwrap_or(50.0);
        
        // Get current balance and calculate Kelly-adjusted size
        // Use cached balance with atomic reserve to prevent race conditions
        let kelly_start = std::time::Instant::now();
        info!("📊 [KELLY SIZING] Starting position size calculation... [START]");
        let bet_size = match self.reserve_balance_for_trade().await {
            Ok(balance) => {
                let reserve_time = kelly_start.elapsed().as_secs_f64() * 1000.0;
                
                // Dynamic check: Need at least 0.02 SOL reserve + config bet size (reduced for low balance)
                let min_required = 0.02 + base_bet_size;
                
                if balance < min_required {
                     warn!("⚠️ LOW BALANCE: {:.4} SOL - need at least {:.4} SOL (reserve + bet_size)", balance, min_required);
                     return Err(anyhow!("Insufficient balance: {:.4} SOL (need >= {:.4} SOL)", balance, min_required));
                }

                info!("💰 [KELLY SIZING] Balance reserved: {:.4} SOL [reserve_latency={:.3}ms]", balance, reserve_time);
                
                // TEST MODE: 0.08 SOL minimum (0.003 for trade + fees)
                let stats = self.daily_stats.read().await;
                let stats_read_time = kelly_start.elapsed().as_secs_f64() * 1000.0;
                info!("📊 [KELLY SIZING] Stats read completed [cumulative_time={:.3}ms]", stats_read_time);
                
                let kelly_fraction = stats.kelly_fraction(tp_pct, sl_pct);
                let kelly_calc_time = kelly_start.elapsed().as_secs_f64() * 1000.0;
                info!("🧠 [KELLY SIZING] Kelly fraction calculated: {:.4} (tp={:.1}%, sl={:.1}%) [calc_time={:.3}ms]", 
                      kelly_fraction, tp_pct, sl_pct, kelly_calc_time - stats_read_time);
                
                let kelly_size = balance * kelly_fraction;
                
                // Kelly can size up to 100 SOL max, with 50% of balance cap for safety
                // Minimum bet is 0.15 SOL, reserve is 0.05 SOL
                let max_kelly_bet = 100.0_f64;
                let min_reserve = 0.05_f64; // Fixed 0.05 SOL reserve for fees
                let min_kelly_bet = 0.15_f64.max(base_bet_size); // Minimum 0.15 SOL bet
                let max_balance_bet = (balance - min_reserve) * 0.50; // 0.05 SOL fee reserve
                
                // Normal Kelly calculation with min/max bounds
                // Always respect minimum 0.15 SOL even if Kelly suggests less
                let base_final_size = kelly_size.min(max_kelly_bet).min(max_balance_bet).max(min_kelly_bet);
                
                info!("📊 [KELLY SIZING] Base size calculated: {:.4} SOL (raw_kelly={:.4}, max_kelly={:.1}, max_balance_bet={:.4}, min={:.3})",
                      base_final_size, kelly_size, max_kelly_bet, max_balance_bet, min_kelly_bet);
                
                // Apply first-buyer multiplier (1.0 for early, 0.8 for moderate, 0.5 for late)
                let final_size = base_final_size * first_buyer_multiplier;
                let multiplier_calc_time = kelly_start.elapsed().as_secs_f64() * 1000.0;
                
                info!("🎯 [KELLY SIZING] Applied first_buyer_multiplier: {:.0}% -> final_size={:.4} SOL [apply_time={:.3}ms]",
                      first_buyer_multiplier * 100.0, final_size, multiplier_calc_time - kelly_calc_time);
                
                // Final check: ensure position is economically viable (>= 0.15 SOL)
                if final_size < 0.15 {
                    warn!("⚠️ POSITION TOO SMALL: {:.4} SOL (after multiplier {:.0}%) - minimum is 0.15 SOL [total_time={:.3}ms]", 
                          final_size, first_buyer_multiplier * 100.0, kelly_start.elapsed().as_secs_f64() * 1000.0);
                    return Err(anyhow!("Position size {:.4} SOL below minimum 0.15 SOL (late entry penalty too high)", final_size));
                }
                
                let total_kelly_time = kelly_start.elapsed().as_secs_f64() * 1000.0;
                info!("📊 [KELLY SIZING COMPLETE] balance={:.4} SOL, kelly_fraction={:.2}%, base_size={:.4}, first_buyer_mult={:.0}%, final={:.4} [TOTAL_TIME={:.3}ms]",
                    balance, kelly_fraction * 100.0, base_final_size, first_buyer_multiplier * 100.0, final_size, total_kelly_time);
                
                final_size
            }
            Err(e) => {
                error!("Failed to check balance: {}", e);
                return Err(anyhow!("Failed to check balance: {}", e));
            }
        };
        
        let sol_lamports = (bet_size * 1_000_000_000.0) as u64;
        let tokens_to_receive = bonding_curve.calculate_tokens_for_sol(sol_lamports);
        
        // Calculate slippage
        let slippage = self.config.pump_fun.slippage_percent.to_string().parse::<f64>().unwrap_or(10.0);
        let min_tokens = (tokens_to_receive as f64 * (1.0 - slippage / 100.0)) as u64;
        
        info!("🎯 Buy params: {} SOL for ~{} tokens (min: {})", bet_size, tokens_to_receive, min_tokens);
        
        // Create buy transaction (pass pre-fetched token_program from parallel call)
        let tx_create_start = std::time::Instant::now();
        info!("🔨 [TX CREATE] Creating buy transaction... [START]");
        let transaction = match self.create_buy_transaction_fast(
            &token.mint_address,
            &bonding_curve_address,
            &creator_address,
            sol_lamports,
            min_tokens,
            Some(resolved_token_program),
        ).await {
            Ok(tx) => {
                let tx_create_time = tx_create_start.elapsed().as_secs_f64() * 1000.0;
                info!("✅ [TX CREATE] Transaction created successfully [creation_time={:.3}ms]", tx_create_time);
                tx
            }
            Err(e) => {
                let tx_create_time = tx_create_start.elapsed().as_secs_f64() * 1000.0;
                error!("❌ [TX CREATE] FAILED to create transaction: {:?} [failed_after={:.3}ms]", e, tx_create_time);
                return Err(e);
            }
        };
        
        // Send transaction
        let tx_send_start = std::time::Instant::now();
        let send_method = if self.use_jito { "Jito Bundle" } else { "Standard RPC" };
        info!("📡 [TX SEND] Sending transaction via {}... [START]", send_method);
        let signature = match if self.use_jito {
            self.send_transaction_jito(transaction, true).await  // High priority for buy
        } else {
            self.send_transaction(transaction).await
        } {
            Ok(sig) => {
                let tx_send_time = tx_send_start.elapsed().as_secs_f64() * 1000.0;
                info!("✅ [TX SEND] Transaction sent successfully: {} [method={}, network_latency={:.3}ms]", 
                      sig, send_method, tx_send_time);
                sig
            }
            Err(e) => {
                let tx_send_time = tx_send_start.elapsed().as_secs_f64() * 1000.0;
                error!("❌ [TX SEND] FAILED to send transaction: {:?} [method={}, failed_after={:.3}ms]", 
                       e, send_method, tx_send_time);
                return Err(e);
            }
        };
        
        let total_tx_time = tx_send_start.elapsed().as_secs_f64() * 1000.0;
        info!("✅ [BUY COMPLETE] Transaction completed: {} [total_execution_time={:.3}ms]", signature, total_tx_time);
        
        // Create position
        let entry_price = bonding_curve.calculate_price();
        let position = Position {
            id: Uuid::new_v4(),
            mint_address: token.mint_address.clone(),
            symbol: token.symbol.clone(),
            creator: creator_address.clone(),
            amount_tokens: tokens_to_receive,
            amount_sol_lamports: sol_lamports,
            entry_price,
            current_price: entry_price,
            opened_at: Utc::now(),
            closed_at: None,
            status: PositionStatus::Open,
            buy_signature: signature.to_string(),
            sell_signature: None,
            realized_pnl_sol: None,
            take_profit_percent: self.config.trading.take_profit_percent,
            stop_loss_percent: self.config.trading.stop_loss_percent,
        };
        
        // Add to active positions
        {
            let mut positions = self.positions.write().await;
            positions.push(position.clone());
        }
        
        // Decrement cached balance to prevent race conditions in parallel trades
        self.decrement_cached_balance(bet_size).await;
        
        // Update statistics
        {
            let mut stats = self.daily_stats.write().await;
            stats.spent_sol += bet_size;
        }
        
        // Note: _guard auto-cleanup happens here when function returns
        Ok(position)
    }
    
    /// Simulates a buy (dry run)
    async fn simulate_buy(&self, token: &NewToken) -> Result<Position> {
        let bet_size = self.config.trading.bet_size_sol.to_string().parse::<f64>().unwrap_or(0.1);
        let simulated_price = 0.00000001; // Example initial price
        let tokens = (bet_size / simulated_price) as u64;
        
        let position = Position {
            id: Uuid::new_v4(),
            mint_address: token.mint_address.clone(),
            symbol: token.symbol.clone(),
            creator: token.creator.clone(),
            amount_tokens: tokens,
            amount_sol_lamports: (bet_size * 1_000_000_000.0) as u64,
            entry_price: simulated_price,
            current_price: simulated_price,
            opened_at: Utc::now(),
            closed_at: None,
            status: PositionStatus::Open,
            buy_signature: format!("DRY_RUN_{}", Uuid::new_v4()),
            sell_signature: None,
            realized_pnl_sol: None,
            take_profit_percent: self.config.trading.take_profit_percent,
            stop_loss_percent: self.config.trading.stop_loss_percent,
        };
        
        {
            let mut positions = self.positions.write().await;
            positions.push(position.clone());
        }
        
        Ok(position)
    }
    
    /// Sells a token (closes a position)
    pub async fn sell(&self, position: &Position, reason: PositionStatus) -> Result<Position> {
        let sell_start = std::time::Instant::now();
        info!(
            "📉 [SELL START] Token: {} - Reason: {:?} [START]",
            position.mint_address, reason
        );
        
        if self.config.development.dry_run {
            info!("🧪 DRY RUN - simulating sell");
            return self.simulate_sell(position, reason).await;
        }

        // --- OPTIMISTIC SELL WITH FALLBACK RETRY ---
        // First attempt: Trust internal tracking for maximum speed (no balance check)
        let amount_to_sell = position.amount_tokens;
        info!("📉 SPEED SELL (Attempt 1/2): Trusting internal amount {} tokens", amount_to_sell);
        
        // Fetch bonding curve address and check liquidity
        let bc_fetch_start = std::time::Instant::now();
        info!("🔍 [SELL] Fetching bonding curve address... [START]");
        let bonding_curve_address = self.calculate_bonding_curve_address(&position.mint_address)?;
        let bc_calc_time = bc_fetch_start.elapsed().as_secs_f64() * 1000.0;
        info!("✅ [SELL] Bonding curve address calculated [calc_time={:.3}ms]", bc_calc_time);
        
        // === CHECK LIQUIDITY BEFORE SELL ===
        let liq_check_start = std::time::Instant::now();
        info!("💧 [SELL] Checking liquidity... [START]");
        let bonding_curve_data = match self.get_bonding_curve_data(&bonding_curve_address).await {
            Ok(data) => data,
            Err(e) => {
                let liq_check_time = liq_check_start.elapsed().as_secs_f64() * 1000.0;
                warn!("⚠️ [SELL] Could not fetch bonding curve data: {}. Proceeding with 0 min_sol_out [failed_after={:.3}ms]", e, liq_check_time);
                BondingCurveData {
                    virtual_token_reserves: 0,
                    virtual_sol_reserves: 0,
                    real_token_reserves: 0,
                    real_sol_reserves: 0,
                    token_total_supply: 0,
                    complete: false,
                    creator: None,
                }
            }
        };
        
        let liq_check_time = liq_check_start.elapsed().as_secs_f64() * 1000.0;
        let real_sol_lamports = bonding_curve_data.real_sol_reserves;
        let real_sol = real_sol_lamports as f64 / 1_000_000_000.0;
        info!("💧 [SELL] Bonding curve liquidity: {:.4} SOL ({} lamports) [fetch_time={:.3}ms]", 
              real_sol, real_sol_lamports, liq_check_time);
        
        // Warn if liquidity is very low
        if real_sol < 0.01 {
            warn!("⚠️ VERY LOW LIQUIDITY: Only {:.6} SOL in bonding curve! Sale may fail or return almost nothing.", real_sol);
        }
        
        // Calculate expected SOL output and min_sol_out with slippage protection
        // Formula: sol_out = (tokens_to_sell * virtual_sol) / (virtual_token + tokens_to_sell)
        let calc_start = std::time::Instant::now();
        info!("🧠 [SELL] Calculating expected SOL output... [START]");
        let expected_sol_out = if bonding_curve_data.virtual_token_reserves > 0 {
            let tokens = amount_to_sell as f64;
            let virtual_sol = bonding_curve_data.virtual_sol_reserves as f64;
            let virtual_token = bonding_curve_data.virtual_token_reserves as f64;
            (tokens * virtual_sol) / (virtual_token + tokens)
        } else {
            0.0
        };
        
        let slippage_percent = self.config.pump_fun.slippage_percent.to_string().parse::<f64>().unwrap_or(15.0);
        let min_sol_out = (expected_sol_out * (1.0 - slippage_percent / 100.0)) as u64;
        let calc_time = calc_start.elapsed().as_secs_f64() * 1000.0;
        
        info!("💰 [SELL] Expected SOL out: {:.6} SOL, min_sol_out (with {}% slippage): {:.6} SOL [calc_time={:.3}ms]", 
            expected_sol_out / 1_000_000_000.0, slippage_percent, min_sol_out as f64 / 1_000_000_000.0, calc_time);
        
        // === SELL WITH VERIFICATION AND RETRY ===
        let max_sell_attempts = 3;
        let mut last_signature: Option<Signature> = None;
        let mut sell_successful = false;
        let mut amount_sold = amount_to_sell;
        
        for sell_attempt in 1..=max_sell_attempts {
            // Determine amount to sell
            let current_amount = if sell_attempt == 1 {
                // First attempt: trust internal tracking
                amount_to_sell
            } else {
                // Subsequent attempts: check actual balance
                let mint = Pubkey::from_str(&position.mint_address)?;
                let payer = self.keypair.pubkey();
                
                match self.get_token_program_for_mint(&mint) {
                    Ok(token_program) => {
                        match self.derive_ata_with_program(&payer, &mint, &token_program) {
                            Ok(ata) => {
                                match self.rpc_client.get_token_account_balance(&ata) {
                                    Ok(balance) => balance.amount.parse::<u64>().unwrap_or(0),
                                    Err(_) => 0,
                                }
                            }
                            Err(_) => 0,
                        }
                    }
                    Err(_) => 0,
                }
            };
            
            if current_amount == 0 {
                if sell_attempt == 1 {
                    warn!("⚠️ Internal amount is 0, checking wallet balance...");
                    continue;
                } else {
                    // Balance is actually 0 - tokens were already sold
                    info!("✅ Wallet balance is 0 - tokens already sold (possibly by previous transaction)");
                    sell_successful = true;
                    break;
                }
            }
            
            info!("📉 SELL Attempt {}/{}: Selling {} tokens", sell_attempt, max_sell_attempts, current_amount);
            
            // Recalculate min_sol_out for current amount if it changed
            let current_min_sol_out = if current_amount != amount_to_sell && bonding_curve_data.virtual_token_reserves > 0 {
                let tokens = current_amount as f64;
                let virtual_sol = bonding_curve_data.virtual_sol_reserves as f64;
                let virtual_token = bonding_curve_data.virtual_token_reserves as f64;
                let expected = (tokens * virtual_sol) / (virtual_token + tokens);
                (expected * (1.0 - slippage_percent / 100.0)) as u64
            } else {
                min_sol_out
            };
            
            // Create sell transaction with slippage protection
            let transaction = self.create_sell_transaction_with_min_sol(
                &position.mint_address,
                &bonding_curve_address,
                &position.creator,
                current_amount,
                current_min_sol_out,
            ).await?;
            
            // Send transaction
            match self.send_transaction(transaction).await {
                Ok(sig) => {
                    info!("📤 Transaction sent: {}", sig);
                    last_signature = Some(sig);
                    amount_sold = current_amount;
                    
                    // === VERIFY TRANSACTION SUCCESS ===
                    match self.verify_transaction_success(&sig).await {
                        Ok(true) => {
                            info!("✅ Sell transaction {} CONFIRMED successful", sig);
                            sell_successful = true;
                            break;
                        }
                        Ok(false) => {
                            warn!("❌ Sell transaction {} FAILED on-chain (attempt {}/{})", sig, sell_attempt, max_sell_attempts);
                            // Continue to next attempt
                            tokio::time::sleep(Duration::from_millis(500)).await;
                        }
                        Err(e) => {
                            warn!("⚠️ Could not verify transaction {} ({}), assuming failed", sig, e);
                            tokio::time::sleep(Duration::from_millis(500)).await;
                        }
                    }
                }
                Err(e) => {
                    warn!("⚠️ Failed to send sell transaction (attempt {}/{}): {:?}", sell_attempt, max_sell_attempts, e);
                    tokio::time::sleep(Duration::from_millis(300)).await;
                }
            }
        }
        
        // If all attempts failed, try Jupiter fallback
        if !sell_successful {
            if self.enable_raydium_fallback {
                info!("🔄 Pump.fun sell failed - trying Jupiter/Raydium fallback...");
                
                // Create Jupiter swapper lazily
                let jupiter = JupiterSwapper::new(
                    Arc::clone(&self.keypair),
                    Arc::clone(&self.rpc_client),
                ).with_slippage_bps(500);  // 5% slippage for emergency sells
                
                match jupiter.sell_token(&position.mint_address, amount_to_sell).await {
                    Ok(sig) => {
                        info!("✅ Jupiter fallback SUCCESSFUL: {}", sig);
                        last_signature = Some(sig);
                        sell_successful = true;
                    }
                    Err(e) => {
                        error!("❌ Jupiter fallback also FAILED: {}", e);
                        return Err(anyhow!(
                            "SELL FAILED (pump.fun + Jupiter) for {}. Error: {}",
                            position.mint_address,
                            e
                        ));
                    }
                }
            } else {
                return Err(anyhow!(
                    "SELL FAILED after {} attempts for {}. Last signature: {:?}",
                    max_sell_attempts,
                    position.mint_address,
                    last_signature
                ));
            }
        }
        
        info!("✅ Sell completed successfully for {}", position.mint_address);
        
        // === CALCULATE P&L WITH ALL TRANSACTION COSTS ===
        // buy_value = what we spent in SOL
        let buy_value = position.amount_sol_lamports as f64 / 1_000_000_000.0;
        
        // For P&L calculation, we use price ratio instead of raw token calculation
        // This avoids issues with token decimals (Pump.fun uses 6 decimals)
        // sell_value = buy_value * (current_price / entry_price)
        // This gives us the proportional value based on price change
        let price_ratio = if position.entry_price > 0.0 {
            position.current_price / position.entry_price
        } else {
            1.0
        };
        let gross_sell_value = buy_value * price_ratio;
        
        // === DEDUCT ALL TRANSACTION COSTS ===
        // 1. Pump.fun trading fees (1% buy + 1% sell = 2% total)
        let pumpfun_buy_fee = buy_value * 0.01;
        let pumpfun_sell_fee = gross_sell_value * 0.01;
        let total_pumpfun_fees = pumpfun_buy_fee + pumpfun_sell_fee;
        
        // 2. Jito tips (2 transactions: buy + sell)
        // Get tip amount from jito_manager or use default
        let base_tip_lamports = if let Some(ref jito) = self.jito_manager {
            jito.get_dynamic_tip(TipPriority::Medium)
        } else {
            20_000 // Default fallback
        };
        let buy_tip = base_tip_lamports as f64 / 1_000_000_000.0;
        let sell_tip = base_tip_lamports as f64 / 1_000_000_000.0;
        let total_jito_tips = buy_tip + sell_tip;
        
        // 3. Solana network fees (~5000 lamports per tx * 2)
        let solana_fees = (5_000 * 2) as f64 / 1_000_000_000.0; // 0.00001 SOL
        
        // Total costs
        let total_costs = total_pumpfun_fees + total_jito_tips + solana_fees;
        
        // Net P&L = gross_sell_value - buy_value - all_costs
        let net_sell_value = gross_sell_value - pumpfun_sell_fee;
        let pnl = net_sell_value - buy_value - pumpfun_buy_fee - total_jito_tips - solana_fees;
        
        info!("💰 P&L Calculation (WITH FEES): entry={:.10}, current={:.10}, ratio={:.4}x", 
            position.entry_price, position.current_price, price_ratio);
        info!("   Buy: {:.6} SOL | Gross Sell: {:.6} SOL", buy_value, gross_sell_value);
        info!("   Fees: Pump.fun={:.6} SOL, Jito={:.6} SOL, Solana={:.6} SOL (Total: {:.6} SOL)", 
            total_pumpfun_fees, total_jito_tips, solana_fees, total_costs);
        info!("   Net P&L: {:.6} SOL ({:+.2}%)", pnl, (pnl / buy_value) * 100.0);
        
        // Update position
        let mut updated_position = position.clone();
        updated_position.amount_tokens = amount_sold;
        updated_position.status = reason.clone();
        updated_position.closed_at = Some(Utc::now());
        updated_position.sell_signature = last_signature.map(|s| s.to_string());
        updated_position.realized_pnl_sol = Some(pnl);
        
        // Update in list
        {
            let mut positions = self.positions.write().await;
            if let Some(pos) = positions.iter_mut().find(|p| p.id == position.id) {
                *pos = updated_position.clone();
            }
        }
        
        // Update statistics
        {
            let mut stats = self.daily_stats.write().await;
            let is_win = matches!(reason, PositionStatus::ClosedProfit);
            let pnl_pct = (price_ratio - 1.0) * 100.0;
            stats.record_trade(pnl, pnl_pct, is_win);
            
            // Save to DB
            if let Err(e) = self.database.update_daily_stats(&stats).await {
                error!("Failed to save daily stats: {}", e);
            }
        }
        
        // Increment cached balance after successful sale
        self.increment_cached_balance(net_sell_value).await;
        
        // === UPDATE CREATOR REPUTATION (in-memory only) ===
        let pnl_percent = (price_ratio - 1.0) * 100.0;
        if let Err(e) = self.update_creator_reputation(&position.creator, pnl, pnl_percent, None).await {
            warn!("Failed to update creator reputation: {}", e);
        }
        
        Ok(updated_position)
    }
    
    /// Simulates a sell (dry run)
    async fn simulate_sell(&self, position: &Position, reason: PositionStatus) -> Result<Position> {
        let pnl = position.unrealized_pnl_sol();
        
        let mut updated_position = position.clone();
        updated_position.status = reason.clone();
        updated_position.closed_at = Some(Utc::now());
        updated_position.sell_signature = Some(format!("DRY_RUN_{}", Uuid::new_v4()));
        updated_position.realized_pnl_sol = Some(pnl);
        
        {
            let mut positions = self.positions.write().await;
            if let Some(pos) = positions.iter_mut().find(|p| p.id == position.id) {
                *pos = updated_position.clone();
            }
        }
        
        {
            let mut stats = self.daily_stats.write().await;
            let is_win = matches!(reason, PositionStatus::ClosedProfit);
            let pnl_pct = position.unrealized_pnl_percent();
            stats.record_trade(pnl, pnl_pct, is_win);
            
            // Save to DB
            if let Err(e) = self.database.update_daily_stats(&stats).await {
                error!("Failed to save daily stats: {}", e);
            }
        }
        
        Ok(updated_position)
    }
    
    /// Creates a buy transaction (legacy - calls fast version)
    async fn create_buy_transaction(
        &self,
        mint_address: &str,
        bonding_curve_address: &str,
        creator_address: &str,
        sol_amount: u64,
        min_tokens: u64,
    ) -> Result<Transaction> {
        self.create_buy_transaction_fast(mint_address, bonding_curve_address, creator_address, sol_amount, min_tokens, None).await
    }
    
    /// Creates a buy transaction - FAST version with pre-checked token_program
    async fn create_buy_transaction_fast(
        &self,
        mint_address: &str,
        bonding_curve_address: &str,
        creator_address: &str,
        sol_amount: u64,
        min_tokens: u64,
        token_program_opt: Option<Pubkey>,
    ) -> Result<Transaction> {
        let mint = Pubkey::from_str(mint_address)?;
        let bonding_curve = Pubkey::from_str(bonding_curve_address)?;
        let program_id = Pubkey::from_str(PUMP_FUN_PROGRAM_ID)?;
        let payer = self.keypair.pubkey();
        let creator = Pubkey::from_str(creator_address)?;
        
        // Use pre-checked token program or fetch (fallback)
        let token_program = match token_program_opt {
            Some(tp) => {
                debug!("⚡ Using pre-checked token program: {}", tp);
                tp
            }
            None => {
                let tp = self.get_token_program_for_mint(&mint)?;
                info!("🔍 Token program for {}: {}", mint, tp);
                tp
            }
        };
        
        // Use cached blockhash for speed (valid for ~60s)
        let recent_blockhash = self.get_cached_blockhash().await?;
        
        // Priority fee instruction (higher for sniping)
        let priority_val = self.config.pump_fun.priority_fee_lamports.max(100_000);
        let priority_fee = ComputeBudgetInstruction::set_compute_unit_price(priority_val);
        
        if priority_val > 1_000_000 {
            info!("🔥 HIGH PRIORITY FEE used: {} micro-lamports", priority_val);
        } else {
            debug!("⛽ Priority fee: {} micro-lamports", priority_val);
        }
        
        // Compute units instruction (more for ATA creation + extra accounts)
        let compute_units = ComputeBudgetInstruction::set_compute_unit_limit(400_000);
        
        // Derive associated accounts with correct token program
        let associated_bonding_curve = self.derive_ata_with_program(&bonding_curve, &mint, &token_program)?;
        let associated_user = self.derive_ata_with_program(&payer, &mint, &token_program)?;
        
        // Derive new PDA accounts required by updated Pump.fun program
        let global_volume_acc = get_global_volume_accumulator();
        let user_volume_acc = derive_user_volume_accumulator(&payer);
        let creator_vault = derive_creator_vault(&creator);
        let fee_program = Pubkey::from_str("pfeeUxB6jkeY1Hxd7CsFCAjcbHA9rWtchMGdZ6VojVZ")?;
        let fee_config = derive_fee_config(&fee_program);
        
        // Start with priority and compute instructions
        let mut instructions = vec![priority_fee, compute_units];
        
        // OPTIMIZATION: Always include CreateIdempotent ATA instruction (safe even if exists)
        // This avoids an extra RPC call to check if ATA exists
        let create_ata_ix = self.create_ata_instruction_with_program(&payer, &payer, &mint, &token_program)?;
        instructions.push(create_ata_ix);
        
        // Buy instruction data (Pump.fun specific)
        // Instruction discriminator: 0x66063d1201daebea (buy)
        let mut instruction_data = vec![0x66, 0x06, 0x3d, 0x12, 0x01, 0xda, 0xeb, 0xea];
        instruction_data.extend_from_slice(&min_tokens.to_le_bytes()); // min tokens out
        instruction_data.extend_from_slice(&sol_amount.to_le_bytes()); // max sol in
        
        // Buy instruction with all 16 accounts (updated Pump.fun program)
        let buy_instruction = Instruction {
            program_id,
            accounts: vec![
                // 0. Global (readonly)
                AccountMeta::new_readonly(Pubkey::from_str("4wTV1YmiEkRvAtNtsSGPtUrqRYQMe5SKy2uB4Jjaxnjf")?, false),
                // 1. Fee recipient (writable)
                AccountMeta::new(Pubkey::from_str("CebN5WGQ4jvEPvsVU4EoHEpgzq1VV7AbicfhtW4xC9iM")?, false),
                // 2. Mint (readonly)
                AccountMeta::new_readonly(mint, false),
                // 3. Bonding curve (writable)
                AccountMeta::new(bonding_curve, false),
                // 4. Associated bonding curve (writable)
                AccountMeta::new(associated_bonding_curve, false),
                // 5. Associated user (writable)
                AccountMeta::new(associated_user, false),
                // 6. User/payer (writable, signer)
                AccountMeta::new(payer, true),
                // 7. System program (readonly)
                AccountMeta::new_readonly(solana_sdk::system_program::id(), false),
                // 8. Token program (SPL Token or Token-2022 depending on mint)
                AccountMeta::new_readonly(token_program, false),
                // 9. Creator vault (writable)
                AccountMeta::new(creator_vault, false),
                // 10. Event authority (readonly) - derived from "__event_authority"
                AccountMeta::new_readonly(Pubkey::from_str("Ce6TQqeHC9p8KetsN6JsjHK7UTZk7nasjjnr7XxXp9F1")?, false),
                // 11. Program (readonly)
                AccountMeta::new_readonly(program_id, false),
                // 12. Global volume accumulator (writable)
                AccountMeta::new(global_volume_acc, false),
                // 13. User volume accumulator (writable)
                AccountMeta::new(user_volume_acc, false),
                // 14. Fee config (readonly)
                AccountMeta::new_readonly(fee_config, false),
                // 15. Fee program (readonly)
                AccountMeta::new_readonly(fee_program, false),
            ],
            data: instruction_data,
        };
        instructions.push(buy_instruction);
        
        // Create transaction
        let message = Message::new(&instructions, Some(&payer));
        
        let transaction = Transaction::new(&[self.keypair.as_ref()], message, recent_blockhash);
        
        Ok(transaction)
    }
    
    /// Creates a sell transaction (wrapper with min_sol_out = 0 for backwards compatibility)
    async fn create_sell_transaction(
        &self,
        mint_address: &str,
        bonding_curve_address: &str,
        creator_address: &str,
        token_amount: u64,
    ) -> Result<Transaction> {
        self.create_sell_transaction_with_min_sol(mint_address, bonding_curve_address, creator_address, token_amount, 0).await
    }
    
    /// Creates a sell transaction with slippage protection
    /// Uses OLD format (14 accounts) for SPL tokens, NEW format (16 accounts) for Token-2022
    async fn create_sell_transaction_with_min_sol(
        &self,
        mint_address: &str,
        bonding_curve_address: &str,
        creator_address: &str,
        token_amount: u64,
        min_sol_out: u64,
    ) -> Result<Transaction> {
        let mint = Pubkey::from_str(mint_address)?;
        let bonding_curve = Pubkey::from_str(bonding_curve_address)?;
        let program_id = Pubkey::from_str(PUMP_FUN_PROGRAM_ID)?;
        let payer = self.keypair.pubkey();
        let creator = Pubkey::from_str(creator_address)?;
        
        // Detect token program (SPL Token or Token-2022)
        let token_program = self.get_token_program_for_mint(&mint)?;
        let is_token_2022 = token_program.to_string() == TOKEN_2022_PROGRAM_ID;
        info!("🔍 Token program for sell {}: {} (Token-2022: {})", mint, token_program, is_token_2022);
        
        let recent_blockhash = self.rpc_client.get_latest_blockhash()?;
        
        // Priority fee
        let priority_fee = ComputeBudgetInstruction::set_compute_unit_price(
            self.config.pump_fun.priority_fee_lamports,
        );
        let compute_units = ComputeBudgetInstruction::set_compute_unit_limit(200_000);
        
        // Sell instruction data
        // Instruction discriminator: 0x33e685a4017f83ad (sell)
        let mut instruction_data = vec![0x33, 0xe6, 0x85, 0xa4, 0x01, 0x7f, 0x83, 0xad];
        instruction_data.extend_from_slice(&token_amount.to_le_bytes()); // token amount
        instruction_data.extend_from_slice(&min_sol_out.to_le_bytes()); // min sol out with slippage protection
        
        if min_sol_out > 0 {
            info!("🛡️ Slippage protection: min_sol_out = {} lamports ({:.6} SOL)", min_sol_out, min_sol_out as f64 / 1_000_000_000.0);
        }
        
        // Derive associated accounts with correct token program
        let associated_bonding_curve = self.derive_ata_with_program(&bonding_curve, &mint, &token_program)?;
        let associated_user = self.derive_ata_with_program(&payer, &mint, &token_program)?;

        info!("📝 Sell Transaction Accounts DEBUG:");
        info!("   Mint: {}", mint);
        info!("   Token Program: {}", token_program);
        info!("   Bonding Curve: {}", bonding_curve);
        info!("   Assoc. Bonding Curve: {}", associated_bonding_curve);
        info!("   Assoc. User: {}", associated_user);
        info!("   Payer: {}", payer);

        // Derive creator vault (used in both formats)
        let creator_vault = derive_creator_vault(&creator);
        let fee_program = Pubkey::from_str("pfeeUxB6jkeY1Hxd7CsFCAjcbHA9rWtchMGdZ6VojVZ")?;
        let fee_config = Pubkey::from_str("8Wf5TiAheLUqBrKXeYg2JtAFFMWtKdG2BSFgqUcPVwTt")?;
        
        let sell_instruction = if is_token_2022 {
            // NEW FORMAT for Token-2022 (16 accounts)
            info!("📝 Using NEW sell format (16 accounts) for Token-2022");
            let global_volume_acc = get_global_volume_accumulator();
            let user_volume_acc = derive_user_volume_accumulator(&payer);
            
            Instruction {
                program_id,
                accounts: vec![
                    // 0. Global (readonly)
                    AccountMeta::new_readonly(Pubkey::from_str("4wTV1YmiEkRvAtNtsSGPtUrqRYQMe5SKy2uB4Jjaxnjf")?, false),
                    // 1. Fee recipient (writable) - NEW fee recipient for Token-2022
                    AccountMeta::new(Pubkey::from_str("CebN5WGQ4jvEPvsVU4EoHEpgzq1VV7AbicfhtW4xC9iM")?, false),
                    // 2. Mint (readonly)
                    AccountMeta::new_readonly(mint, false),
                    // 3. Bonding curve (writable)
                    AccountMeta::new(bonding_curve, false),
                    // 4. Associated bonding curve (writable)
                    AccountMeta::new(associated_bonding_curve, false),
                    // 5. Associated user (writable)
                    AccountMeta::new(associated_user, false),
                    // 6. User/payer (writable, signer)
                    AccountMeta::new(payer, true),
                    // 7. System program (readonly)
                    AccountMeta::new_readonly(solana_sdk::system_program::id(), false),
                    // 8. Token program (Token-2022)
                    AccountMeta::new_readonly(token_program, false),
                    // 9. Creator vault (writable)
                    AccountMeta::new(creator_vault, false),
                    // 10. Event authority (readonly)
                    AccountMeta::new_readonly(Pubkey::from_str("Ce6TQqeHC9p8KetsN6JsjHK7UTZk7nasjjnr7XxXp9F1")?, false),
                    // 11. Program (readonly)
                    AccountMeta::new_readonly(program_id, false),
                    // 12. Global volume accumulator (writable)
                    AccountMeta::new(global_volume_acc, false),
                    // 13. User volume accumulator (writable)
                    AccountMeta::new(user_volume_acc, false),
                    // 14. Fee config (readonly)
                    AccountMeta::new_readonly(fee_config, false),
                    // 15. Fee program (readonly)
                    AccountMeta::new_readonly(fee_program, false),
                ],
                data: instruction_data,
            }
        } else {
            // OLD FORMAT for SPL Token (14 accounts)
            info!("📝 Using OLD sell format (14 accounts) for SPL Token");
            
            Instruction {
                program_id,
                accounts: vec![
                    // 0. Global (readonly)
                    AccountMeta::new_readonly(Pubkey::from_str("4wTV1YmiEkRvAtNtsSGPtUrqRYQMe5SKy2uB4Jjaxnjf")?, false),
                    // 1. Fee recipient (writable) - OLD fee recipient for SPL
                    AccountMeta::new(Pubkey::from_str("62qc2CNXwrYqQScmEdiZFFAnJR262PxWEuNQtxfafNgV")?, false),
                    // 2. Mint (readonly)
                    AccountMeta::new_readonly(mint, false),
                    // 3. Bonding curve (writable)
                    AccountMeta::new(bonding_curve, false),
                    // 4. Associated bonding curve (writable)
                    AccountMeta::new(associated_bonding_curve, false),
                    // 5. Associated user (writable)
                    AccountMeta::new(associated_user, false),
                    // 6. User/payer (writable, signer)
                    AccountMeta::new(payer, true),
                    // 7. System program (readonly)
                    AccountMeta::new_readonly(solana_sdk::system_program::id(), false),
                    // 8. Creator vault (writable)
                    AccountMeta::new(creator_vault, false),
                    // 9. Token program (SPL Token)
                    AccountMeta::new_readonly(token_program, false),
                    // 10. Event authority (readonly)
                    AccountMeta::new_readonly(Pubkey::from_str("Ce6TQqeHC9p8KetsN6JsjHK7UTZk7nasjjnr7XxXp9F1")?, false),
                    // 11. Program (readonly)
                    AccountMeta::new_readonly(program_id, false),
                    // 12. Fee config (readonly)
                    AccountMeta::new_readonly(fee_config, false),
                    // 13. Fee program (readonly)
                    AccountMeta::new_readonly(fee_program, false),
                ],
                data: instruction_data,
            }
        };
        
        let message = Message::new(
            &[priority_fee, compute_units, sell_instruction],
            Some(&payer),
        );
        
        let transaction = Transaction::new(&[self.keypair.as_ref()], message, recent_blockhash);
        
        Ok(transaction)
    }
    
    /// Sends a transaction with retry logic (AGGRESSIVE: don't wait for confirmation)
    async fn send_transaction(&self, transaction: Transaction) -> Result<Signature> {
        let max_retries = 3;
        let mut last_error = None;
        
        // SPEED OPTIMIZATION: skipPreflight=true saves 10-20ms by skipping simulation
        // Transaction is already well-tested, we accept the risk of failed tx on-chain
        let send_config = RpcSendTransactionConfig {
            skip_preflight: true,
            preflight_commitment: Some(CommitmentConfig::processed().commitment),
            encoding: None,
            max_retries: Some(0), // We handle retries ourselves
            min_context_slot: None,
        };
        
        for attempt in 1..=max_retries {
            // SPEED OPTIMIZATION: Use send_transaction_with_config for skipPreflight
            // This sends the tx immediately without RPC simulation round-trip
            debug!("📡 Sending transaction attempt {}/{}", attempt, max_retries);
            match self.rpc_client.send_transaction_with_config(&transaction, send_config.clone()) {
                Ok(signature) => {
                    info!("📤 Transaction sent successfully (attempt {}): {}", attempt, signature);
                    return Ok(signature);
                }
                Err(e) => {
                    error!("❌ Transaction send FAILED (attempt {}/{}): {:?}", attempt, max_retries, e);
                    last_error = Some(e);
                    
                    if attempt < max_retries {
                        tokio::time::sleep(Duration::from_millis(200 * attempt as u64)).await;
                    }
                }
            }
        }
        
        error!("❌ ALL TRANSACTION ATTEMPTS FAILED after {} tries. Last error: {:?}", max_retries, last_error);
        Err(anyhow!(
            "Transaction failed after {} attempts: {:?}",
            max_retries,
            last_error
        ))
    }

    /// Sends a transaction via Jito Bundle for priority execution
    async fn send_transaction_jito(&self, transaction: Transaction, use_high_tip: bool) -> Result<Signature> {
        // PRIORITY: Try Multi-Bundle Race first (Best 2026 Strategy)
        if let Some(ref multi_bundle) = self.multi_bundle {
            // Get recent blockhash in case it's stale
            let blockhash = self.get_cached_blockhash().await?;
            
            // Calculate dynamic tip based on Jito manager settings or default
            let tip_lamports = if let Some(ref jito) = self.jito_manager {
                if use_high_tip {
                    jito.get_dynamic_tip(TipPriority::High)
                } else {
                    jito.get_dynamic_tip(TipPriority::Medium)
                }
            } else {
                100_000 // Default safe tip
            };
            
            let priority_multiplier = if use_high_tip { 1.5 } else { 1.0 };
            
            info!("🏁 Starting Multi-Bundle Race (Tip: {}, Priority: {:.1}x)...", tip_lamports, priority_multiplier);
            
            // Execute RACE: Jito vs Nozomi vs FastLanes
            match multi_bundle.send_bundle_race(&transaction, tip_lamports, blockhash, priority_multiplier).await {
                Ok(result) => {
                    info!("🏆 Multi-Bundle WINNER: {} (Bundle ID: {})", result.provider, result.bundle_id);
                    // Return the signature from the winning bundle
                    return Ok(transaction.signatures[0]);
                }
                Err(e) => {
                    warn!("⚠️ Multi-Bundle race failed ({}), falling back to single Jito...", e);
                    // Continue to fallback below
                }
            }
        }

        if let Some(ref jito_manager) = self.jito_manager {
            // Get dynamic tip based on priority
            let tip_lamports = if use_high_tip {
                jito_manager.get_dynamic_tip(TipPriority::High)
            } else {
                jito_manager.get_dynamic_tip(TipPriority::Medium)
            };
            
            // Get recent blockhash
            let blockhash = self.get_cached_blockhash().await?;
            
            info!("🚀 Sending via Jito Bundle with {} lamports tip...", tip_lamports);
            
            match jito_manager.send_bundle(&transaction, Some(tip_lamports), blockhash).await {
                Ok(bundle_id) => {
                    info!("✅ Jito bundle submitted: {}", bundle_id);
                    // Return the transaction signature
                    return Ok(transaction.signatures[0]);
                }
                Err(e) => {
                    warn!("⚠️ Jito bundle failed ({}), falling back to standard RPC", e);
                    // Fallback to standard send
                    return self.send_transaction(transaction).await;
                }
            }
        } else {
            // No Jito manager, use standard
            self.send_transaction(transaction).await
        }
    }

    /// Verifies if a transaction was successful on-chain
    /// Returns Ok(true) if confirmed successful, Ok(false) if failed, Err if unknown
    pub async fn verify_transaction_success(&self, signature: &Signature) -> Result<bool> {
        // INCREASED for reliability: 60 attempts * 1000ms = 60 seconds timeout
        let max_attempts = 60;
        let poll_interval = Duration::from_millis(1000);
        
        for attempt in 1..=max_attempts {
            if attempt % 5 == 0 {
                debug!("⏳ Verifying transaction {} (attempt {}/{})", signature, attempt, max_attempts);
            }

            match self.rpc_client.get_signature_status(signature) {
                Ok(Some(result)) => {
                    match result {
                        Ok(()) => {
                            info!("✅ Transaction {} confirmed successful (attempt {})", signature, attempt);
                            return Ok(true);
                        }
                        Err(tx_err) => {
                            warn!("❌ Transaction {} failed on-chain: {:?}", signature, tx_err);
                            return Ok(false);
                        }
                    }
                }
                Ok(None) => {
                    // Transaction not yet processed
                    if attempt < max_attempts {
                        tokio::time::sleep(poll_interval).await;
                    }
                }
                Err(e) => {
                    warn!("RPC error checking transaction {} (attempt {}): {:?}", signature, attempt, e);
                    if attempt < max_attempts {
                        tokio::time::sleep(poll_interval).await;
                    }
                }
            }
        }
        
        // After max attempts, transaction status is unknown
        warn!("⚠️ Transaction {} status unknown after {} attempts ({}s)", signature, max_attempts, max_attempts);
        Err(anyhow!("Transaction {} status unknown after {} attempts", signature, max_attempts))
    }
    
    /// Fetches bonding curve data
    async fn get_bonding_curve_data(&self, address: &str) -> Result<BondingCurveData> {
        let pubkey = Pubkey::from_str(address)?;
        
        // Retry kilka razy - bonding curve może nie być jeszcze aktywny dla świeżych tokenów
        let max_retries = 3;
        for attempt in 1..=max_retries {
            match self.rpc_client.get_account(&pubkey) {
                Ok(account) => {
                    let data = account.data;
                    debug!("Bonding curve {} data length: {} bytes (attempt {})", address, data.len(), attempt);
                    
                    // Layout: discriminator(8) + virtual_token(8) + virtual_sol(8) + real_token(8) + real_sol(8) + total_supply(8) + complete(1) + creator(32)
                    // Total: 81 bytes minimum
                    if data.len() < 49 {
                        debug!("Bonding curve data too short: {} bytes, retrying...", data.len());
                        if attempt < max_retries {
                            tokio::time::sleep(Duration::from_millis(100)).await; // Fast retry
                            continue;
                        }
                        return Err(anyhow!("Invalid bonding curve data length: {} bytes", data.len()));
                    }
                    
                    // Corrected layout: Token first, then SOL
                    let virtual_token = u64::from_le_bytes(data[8..16].try_into()?);
                    let virtual_sol = u64::from_le_bytes(data[16..24].try_into()?);
                    let real_token = u64::from_le_bytes(data[24..32].try_into()?);
                    let real_sol = u64::from_le_bytes(data[32..40].try_into()?);
                    let total_supply = u64::from_le_bytes(data[40..48].try_into()?);
                    let complete = data[48] != 0;
                    
                    // Parse creator (bytes 49-81)
                    let creator = if data.len() >= 81 {
                        let creator_bytes: [u8; 32] = data[49..81].try_into()?;
                        let creator_pubkey = Pubkey::new_from_array(creator_bytes);
                        Some(creator_pubkey.to_string())
                    } else {
                        None
                    };
                    
                    // Add debug logging to verify values (only for first few checks)
                    if attempt == 1 {
                        info!("Bonding Curve Parsed: VirtualToken={}, VirtualSOL={}, RealToken={}, RealSOL={}, Creator={:?}", 
                            virtual_token, virtual_sol, real_token, real_sol, creator);
                    }

                    return Ok(BondingCurveData {
                        virtual_sol_reserves: virtual_sol,
                        virtual_token_reserves: virtual_token,
                        real_sol_reserves: real_sol,
                        real_token_reserves: real_token,
                        token_total_supply: total_supply,
                        complete,
                        creator,
                    });
                }
                Err(e) => {
                    debug!("Failed to get bonding curve account (attempt {}): {:?}", attempt, e);
                    if attempt < max_retries {
                        tokio::time::sleep(Duration::from_millis(100)).await; // Fast retry
                        continue;
                    }
                    return Err(anyhow!("Failed to fetch bonding curve: {:?}", e));
                }
            }
        }
        
        Err(anyhow!("Failed to fetch bonding curve after {} attempts", max_retries))
    }
    
    /// Gets creator from bonding curve (helper for force sell)
    async fn get_creator_from_bonding_curve(&self, bonding_curve_address: &str) -> Result<String> {
        let curve_data = self.get_bonding_curve_data(bonding_curve_address).await?;
        curve_data.creator.ok_or_else(|| anyhow!("Creator not found in bonding curve"))
    }
    
    /// Calculates bonding curve address for a token
    pub fn calculate_bonding_curve_address(&self, mint: &str) -> Result<String> {
        let mint_pubkey = Pubkey::from_str(mint)?;
        let program_id = Pubkey::from_str(PUMP_FUN_PROGRAM_ID)?;
        
        let seeds = &[b"bonding-curve", mint_pubkey.as_ref()];
        let (bonding_curve, _) = Pubkey::find_program_address(seeds, &program_id);
        
        Ok(bonding_curve.to_string())
    }
    
    /// Create ATA instruction (idempotent - safe to call even if exists)
    fn create_ata_instruction(&self, payer: &Pubkey, owner: &Pubkey, mint: &Pubkey) -> Result<Instruction> {
        let associated_token = self.derive_associated_token_account(owner, mint)?;
        
        // Use CreateIdempotent instruction (discriminator = 1)
        // Pump.fun uses Standard SPL Token program!
        Ok(Instruction {
            program_id: spl_associated_token_account::id(),
            accounts: vec![
                AccountMeta::new(*payer, true),
                AccountMeta::new(associated_token, false),
                AccountMeta::new_readonly(*owner, false),
                AccountMeta::new_readonly(*mint, false),
                AccountMeta::new_readonly(solana_sdk::system_program::id(), false),
                AccountMeta::new_readonly(spl_token::id(), false), // Standard SPL Token
            ],
            data: vec![1], // 1 = CreateIdempotent (safe even if already exists)
        })
    }
    
    /// Derive associated bonding curve
    fn derive_associated_bonding_curve(&self, mint: &Pubkey, bonding_curve: &Pubkey) -> Result<Pubkey> {
        // Pump.fun uses Standard SPL Token for ATA derivation
        let (ata, _) = Pubkey::find_program_address(
            &[
                bonding_curve.as_ref(),
                spl_token::id().as_ref(),
                mint.as_ref(),
            ],
            &spl_associated_token_account::id(),
        );
        Ok(ata)
    }
    
    /// Derive associated token account
    fn derive_associated_token_account(&self, owner: &Pubkey, mint: &Pubkey) -> Result<Pubkey> {
        // Pump.fun uses Standard SPL Token for ATA derivation
        let (ata, _) = Pubkey::find_program_address(
            &[
                owner.as_ref(),
                spl_token::id().as_ref(),
                mint.as_ref(),
            ],
            &spl_associated_token_account::id(),
        );
        Ok(ata)
    }
    
    /// Get token program ID for a mint (SPL Token or Token-2022)
    fn get_token_program_for_mint(&self, mint: &Pubkey) -> Result<Pubkey> {
        let max_retries = 3;
        for attempt in 1..=max_retries {
            match self.rpc_client.get_account(mint) {
                Ok(account) => {
                    // The owner of the mint account is the token program
                    let token_program = account.owner;
                    debug!("Token {} uses program {}", mint, token_program);
                    return Ok(token_program);
                }
                Err(e) => {
                    debug!("Attempt {}/{} could not determine token program for {}: {:?}", attempt, max_retries, mint, e);
                    if attempt == max_retries {
                        return Err(anyhow!("Failed to determine token program for {}: {:?}", mint, e));
                    }
                    std::thread::sleep(Duration::from_millis(100)); // Fast retry for sniping
                }
            }
        }
        Err(anyhow!("Failed to determine token program"))
    }
    
    /// Check if a token uses Token-2022 program (which Pump.fun cannot sell)
    /// Returns (is_token_2022, token_program_id) for reuse
    pub fn check_token_program(&self, mint_address: &str) -> Result<(bool, Pubkey)> {
        let mint = Pubkey::from_str(mint_address)?;
        let token_program = self.get_token_program_for_mint(&mint)?;
        let is_2022 = token_program == spl_token_2022::id();
        
        if is_2022 {
            warn!("⚠️ Token {} uses Token-2022 program (cannot be sold via Pump.fun)", mint_address);
        }
        
        Ok((is_2022, token_program))
    }
    
    /// Check if a token uses Token-2022 program (which Pump.fun cannot sell)
    pub fn is_token_2022(&self, mint_address: &str) -> Result<bool> {
        let mint = Pubkey::from_str(mint_address)?;
        let token_program = self.get_token_program_for_mint(&mint)?;
        let is_2022 = token_program == spl_token_2022::id();
        
        if is_2022 {
            warn!("⚠️ Token {} uses Token-2022 program (cannot be sold via Pump.fun)", mint_address);
        }
        
        Ok(is_2022)
    }
    
    /// Derive associated token account with correct token program
    fn derive_ata_with_program(&self, owner: &Pubkey, mint: &Pubkey, token_program: &Pubkey) -> Result<Pubkey> {
        let (ata, _) = Pubkey::find_program_address(
            &[
                owner.as_ref(),
                token_program.as_ref(),
                mint.as_ref(),
            ],
            &spl_associated_token_account::id(),
        );
        Ok(ata)
    }
    
    /// Create ATA instruction with correct token program
    fn create_ata_instruction_with_program(&self, payer: &Pubkey, owner: &Pubkey, mint: &Pubkey, token_program: &Pubkey) -> Result<Instruction> {
        let associated_token = self.derive_ata_with_program(owner, mint, token_program)?;
        
        // Use CreateIdempotent instruction (discriminator = 1)
        Ok(Instruction {
            program_id: spl_associated_token_account::id(),
            accounts: vec![
                AccountMeta::new(*payer, true),
                AccountMeta::new(associated_token, false),
                AccountMeta::new_readonly(*owner, false),
                AccountMeta::new_readonly(*mint, false),
                AccountMeta::new_readonly(solana_sdk::system_program::id(), false),
                AccountMeta::new_readonly(*token_program, false), // Correct token program
            ],
            data: vec![1], // 1 = CreateIdempotent (safe even if already exists)
        })
    }
    
    /// Fetches SOL balance
    pub async fn get_sol_balance(&self) -> Result<f64> {
        info!("💰 Fetching SOL balance...");
        let pubkey = self.keypair.pubkey();
        
        // BLOCKING CALL - this is causing the hang!
        // Need to wrap in tokio::task::spawn_blocking to avoid blocking async runtime
        let balance = tokio::task::spawn_blocking({
            let rpc = self.rpc_client.clone();
            let pk = pubkey.clone();
            move || rpc.get_balance(&pk)
        })
        .await
        .map_err(|e| anyhow!("Failed to spawn blocking task: {}", e))??;
        
        info!("✅ Balance fetched: {:.4} SOL", balance as f64 / 1_000_000_000.0);
        Ok(balance as f64 / 1_000_000_000.0)
    }
    
    /// Refreshes cached balance from blockchain
    pub async fn refresh_balance_cache(&self) -> Result<f64> {
        let actual_balance = self.get_sol_balance().await?;
        *self.cached_balance.write().await = actual_balance;
        *self.last_balance_check.write().await = chrono::Utc::now();
        Ok(actual_balance)
    }
    
    /// Reserves balance for trade with atomic decrement (prevents race conditions)
    async fn reserve_balance_for_trade(&self) -> Result<f64, anyhow::Error> {
        let mut cached = self.cached_balance.write().await;
        let last_check = self.last_balance_check.read().await;
        
        // Refresh cache if stale (>5 seconds old) or never checked
        if chrono::Utc::now().signed_duration_since(*last_check).num_seconds() > 5 || *cached == 0.0 {
            drop(cached); // Release write lock
            drop(last_check);
            let fresh_balance = self.refresh_balance_cache().await?;
            return Ok(fresh_balance);
        }
        
        Ok(*cached)
    }
    
    /// Decrements cached balance after successful purchase
    pub async fn decrement_cached_balance(&self, amount: f64) {
        let mut cached = self.cached_balance.write().await;
        *cached = (*cached - amount).max(0.0);
    }
    
    /// Increments cached balance after successful sale
    pub async fn increment_cached_balance(&self, amount: f64) {
        let mut cached = self.cached_balance.write().await;
        *cached += amount;
    }
    
    /// Check bonding curve health for anti-dev-dump (called before buy)
    /// initial_sol_pumped: SOL when token was first detected
    pub async fn check_bonding_curve_health(&self, mint_address: &str) -> Result<BondingCurveHealth> {
        // Get bonding curve address
        let mint = Pubkey::from_str(mint_address).map_err(|e| anyhow::anyhow!("Invalid mint: {}", e))?;
        let pump_program = Pubkey::from_str(PUMP_FUN_PROGRAM_ID)?;
        let (bonding_curve, _) = Pubkey::find_program_address(
            &[b"bonding-curve", mint.as_ref()],
            &pump_program,
        );
        
        // Fetch bonding curve data (sync call wrapped in async)
        let account = self.rpc_client
            .get_account_with_commitment(&bonding_curve, CommitmentConfig::processed())?
            .value
            .ok_or_else(|| anyhow::anyhow!("Bonding curve not found"))?;
        
        if account.data.len() < 41 {
            return Err(anyhow::anyhow!("Invalid bonding curve data"));
        }
        
        // Parse real_sol_reserves (offset 24, 8 bytes)
        let real_sol = u64::from_le_bytes(account.data[24..32].try_into().unwrap()) as f64 / 1_000_000_000.0;
        
        // Consider healthy if has at least 0.5 SOL (basic threshold)
        // The main.rs will check growth vs initial value
        let is_healthy = real_sol >= 0.5;
        
        Ok(BondingCurveHealth {
            current_sol_pumped: real_sol,
            sol_dropped_percent: 0.0, // Calculated in main.rs with initial value
            growth_percent: 0.0,
            is_healthy,
        })
    }
    
    /// Returns open positions
    pub async fn get_open_positions(&self) -> Vec<Position> {
        let positions = self.positions.read().await;
        positions
            .iter()
            .filter(|p| p.status == PositionStatus::Open)
            .cloned()
            .collect()
    }
    
    /// Returns all positions
    pub async fn get_all_positions(&self) -> Vec<Position> {
        let positions = self.positions.read().await;
        positions.clone()
    }
    
    /// Returns daily statistics
    pub async fn get_daily_stats(&self) -> DailyStats {
        let stats = self.daily_stats.read().await;
        stats.clone()
    }
    
    /// Scans wallet for existing token positions and adds them to monitoring
    /// Note: This is a simplified version that relies on database for now
    /// Full wallet scanning requires additional RPC calls that may be rate-limited
    pub async fn scan_wallet_for_positions(&self) -> Result<usize> {
        info!("🔍 Wallet scan functionality ready (currently relies on database)");
        info!("💡 To add positions manually, they should be recorded during buy operations");
        
        // For now, we rely on database persistence
        // In future versions, we can add full token account scanning
        // This would require iterating through all SPL token accounts
        // and checking which ones have Pump.fun bonding curves
        
        Ok(0)
    }
    
    /// Force-sells all tokens in wallet (emergency cleanup)
    pub async fn force_sell_all_wallet_tokens(&self) -> Result<usize> {
        info!("🚨 FORCE SELL: Scanning wallet for ALL tokens...");
        
        let wallet = self.keypair.pubkey();
        
        // Get all token accounts from BOTH SPL Token and Token-2022 programs
        let mut accounts = self.rpc_client.get_token_accounts_by_owner(
            &wallet,
            solana_client::rpc_request::TokenAccountsFilter::ProgramId(
                Pubkey::from_str("TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA")?
            ),
        )?;
        
        // Also get Token-2022 accounts (Pump.fun tokens use this program)
        let token2022_accounts = self.rpc_client.get_token_accounts_by_owner(
            &wallet,
            solana_client::rpc_request::TokenAccountsFilter::ProgramId(
                Pubkey::from_str("TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb")?
            ),
        )?;
        
        info!("📊 Found {} SPL Token accounts, {} Token-2022 accounts", accounts.len(), token2022_accounts.len());
        accounts.extend(token2022_accounts);
        
        let mut sold_count = 0;
        let mut failed_count = 0;
        
        info!("📊 Total: {} token accounts to scan", accounts.len());
        
        for account in accounts {
            let account_data = match account.account.data {
                UiAccountData::Json(parsed) => parsed,
                _ => continue,
            };
            
            let info = match account_data.parsed.get("info") {
                Some(serde_json::Value::Object(obj)) => obj,
                _ => continue,
            };
            
            // Extract mint address
            let mint_str = match info.get("mint").and_then(|v| v.as_str()) {
                Some(m) => m,
                None => continue,
            };
            
            // Extract balance
            let token_amount = match info.get("tokenAmount").and_then(|v| v.as_object()) {
                Some(obj) => obj,
                None => continue,
            };
            
            let ui_amount = match token_amount.get("uiAmount").and_then(|v| v.as_f64()) {
                Some(amt) => amt,
                None => 0.0,
            };
            
            let amount = match token_amount.get("amount").and_then(|v| v.as_str()).and_then(|s| s.parse::<u64>().ok()) {
                Some(amt) => amt,
                None => 0,
            };
            
            // Skip if no balance
            if amount == 0 || ui_amount == 0.0 {
                continue;
            }
            
            info!("🔍 Found token: {} (balance: {} / {} raw)", mint_str, ui_amount, amount);
            
            // Try to calculate bonding curve (to verify it's a Pump.fun token)
            let bonding_curve_address = match self.calculate_bonding_curve_address(mint_str) {
                Ok(addr) => addr,
                Err(e) => {
                    warn!("⚠️ Cannot calculate bonding curve for {}: {:?}", mint_str, e);
                    failed_count += 1;
                    continue;
                }
            };
            
            // Check if bonding curve exists on chain
            let bonding_curve_pubkey = match Pubkey::from_str(&bonding_curve_address) {
                Ok(pk) => pk,
                Err(_) => {
                    failed_count += 1;
                    continue;
                }
            };
            
            let curve_exists = self.rpc_client.get_account(&bonding_curve_pubkey).is_ok();
            if !curve_exists {
                warn!("⚠️ Bonding curve doesn't exist for {} - likely not Pump.fun token, skipping", mint_str);
                failed_count += 1;
                continue;
            }
            
            // Get creator from bonding curve
            let creator = match self.get_creator_from_bonding_curve(&bonding_curve_address).await {
                Ok(c) => c,
                Err(e) => {
                    warn!("⚠️ Cannot get creator for {}: {:?}", mint_str, e);
                    failed_count += 1;
                    continue;
                }
            };
            
            info!("💣 FORCE SELLING: {} ({} tokens)", mint_str, amount);
            
            // Create sell transaction
            match self.create_sell_transaction(
                mint_str,
                &bonding_curve_address,
                &creator,
                amount,
            ).await {
                Ok(transaction) => {
                    match self.send_transaction(transaction).await {
                        Ok(sig) => {
                            info!("✅ Force sold {}: {}", mint_str, sig);
                            sold_count += 1;
                            
                            // Wait 500ms between sells to avoid rate limits
                            tokio::time::sleep(Duration::from_millis(500)).await;
                        }
                        Err(e) => {
                            error!("❌ Failed to sell {}: {:?}", mint_str, e);
                            failed_count += 1;
                        }
                    }
                }
                Err(e) => {
                    error!("❌ Failed to create sell tx for {}: {:?}", mint_str, e);
                    failed_count += 1;
                }
            }
        }
        
        info!("🚨 FORCE SELL Complete: {} sold, {} failed", sold_count, failed_count);
        Ok(sold_count)
    }
    
    /// Loads open positions from database
    pub async fn load_positions_from_database(&self, database: &crate::Database) -> Result<usize> {
        info!("📂 Loading open positions from database...");
        
        let trades = database.get_open_trades().await?;
        let mut positions = self.positions.write().await;
        let mut skipped = 0;
        
        for trade in trades {
            // Skip positions without creator (old data, cannot sell)
            let Some(creator) = trade.creator.clone() else {
                warn!("⚠️ Skipping position {} - missing creator field", trade.mint_address);
                skipped += 1;
                continue;
            };
            
            // Convert TradeRecord to Position
            let position = Position {
                id: uuid::Uuid::parse_str(&trade.id)?,
                mint_address: trade.mint_address,
                symbol: trade.symbol,
                creator,
                amount_tokens: trade.amount_tokens as u64,
                amount_sol_lamports: trade.amount_sol_lamports as u64,
                entry_price: trade.entry_price,
                current_price: trade.entry_price, // Will be updated by monitor
                opened_at: DateTime::parse_from_rfc3339(&trade.opened_at)?.with_timezone(&Utc),
                closed_at: None,
                status: PositionStatus::Open,
                buy_signature: trade.buy_signature,
                sell_signature: None,
                realized_pnl_sol: None,
                take_profit_percent: Decimal::from_f64_retain(trade.take_profit_percent).unwrap_or(Decimal::new(300, 0)),
                stop_loss_percent: Decimal::from_f64_retain(trade.stop_loss_percent).unwrap_or(Decimal::new(50, 0)),
            };
            
            positions.push(position);
        }
        
        let count = positions.len();
        if skipped > 0 {
            warn!("⚠️ Skipped {} positions without creator field", skipped);
        }
        info!("✅ Loaded {} positions from database", count);
        Ok(count)
    }
    
    /// Saves position to database
    pub async fn save_position_to_db(&self, position: &Position, database: &crate::Database) -> Result<()> {
        database.save_trade(position).await
    }
}

/// SPL Token Program ID
mod spl_token {
    use solana_sdk::pubkey::Pubkey;
    use std::str::FromStr;
    
    pub fn id() -> Pubkey {
        Pubkey::from_str("TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA").unwrap()
    }
}

/// SPL Token-2022 Program ID (Pump.fun uses this for some tokens)
mod spl_token_2022 {
    use solana_sdk::pubkey::Pubkey;
    use std::str::FromStr;
    
    pub fn id() -> Pubkey {
        // Correct Token-2022 Program ID
        Pubkey::from_str("TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb").unwrap()
    }
}

/// SPL Associated Token Account Program ID
mod spl_associated_token_account {
    use solana_sdk::pubkey::Pubkey;
    use std::str::FromStr;
    
    pub fn id() -> Pubkey {
        Pubkey::from_str("ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL").unwrap()
    }
}



#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_position_pnl_calculation() {
        let position = Position {
            id: Uuid::new_v4(),
            mint_address: "test".to_string(),
            symbol: Some("TEST".to_string()),
            creator: "test_creator".to_string(),
            amount_tokens: 1_000_000,
            amount_sol_lamports: 100_000_000, // 0.1 SOL
            entry_price: 0.0000001,
            current_price: 0.0000004, // 4x = +300%
            opened_at: Utc::now(),
            closed_at: None,
            status: PositionStatus::Open,
            buy_signature: "test".to_string(),
            sell_signature: None,
            realized_pnl_sol: None,
            take_profit_percent: Decimal::from(300),
            stop_loss_percent: Decimal::from(50),
        };
        
        let pnl_percent = position.unrealized_pnl_percent();
        assert!((pnl_percent - 300.0).abs() < 1.0);
        
        assert!(matches!(position.should_close(), Some(PositionStatus::ClosedProfit)));
    }
    
    #[test]
    fn test_daily_stats() {
        let mut stats = DailyStats::default();
        
        stats.record_trade(0.1, 50.0, true);   // +50% win
        stats.record_trade(-0.05, 25.0, false); // -25% loss
        stats.record_trade(0.2, 100.0, true);  // +100% win
        
        assert_eq!(stats.trade_count, 3);
        assert_eq!(stats.wins, 2);
        assert_eq!(stats.losses, 1);
        assert!((stats.win_rate() - 66.67).abs() < 1.0);
    }
}
