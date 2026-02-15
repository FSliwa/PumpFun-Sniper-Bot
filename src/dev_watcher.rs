//! # Dev Wallet Watcher / Zero-Day Exploit Edge (V5.0 Extreme Mode)
//!
//! Monitor known developer wallets for early token launches:
//! - Track pre-launch activity from leaked dev wallets
//! - Frontrun token launches before public detection
//! - Detect dev wallet patterns and behavior
//!
//! ⚠️ HIGH RISK: Frontrunning may violate terms and ethics
//! Use responsibly and ethically!

use anyhow::{anyhow, Context, Result};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use solana_sdk::{
    pubkey::Pubkey,
    signature::{Keypair, Signer},
};
use std::collections::{HashMap, HashSet};
use std::str::FromStr;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::{mpsc, RwLock};
use tracing::{debug, error, info, warn};

use crate::config::{Config, DevWatcherConfig};
use crate::detector::NewToken;
use crate::multi_bundle::MultiBundleManager;

// ============================================================
// DEV WALLET DATABASE
// ============================================================

pub mod known_devs {
    /// Known successful token creators (from on-chain analysis)
    /// Format: (address, success_rate, avg_pump_percent)
    pub const SUCCESSFUL_DEVS: &[(&str, f64, f64)] = &[
        // These would be populated from on-chain analysis
        // ("DevWallet1....", 0.75, 500.0),
    ];
    
    /// Telegram/Discord leaked wallets (updated manually)
    pub const LEAKED_WALLETS: &[&str] = &[
        // Populated from private groups
    ];
    
    /// Pump.fun program accounts to monitor
    pub const PUMP_ACCOUNTS: &[&str] = &[
        "6EF8rrecthR5Dkzon8Nwu78hRvfCKubJ14M5uBEwF6P", // Program
        "Ce6TQqeHC9p8KetsN6JsjHK7UTZk7nasjjnr7XxXp9F1", // Fee recipient
    ];
}

// ============================================================
// DATA STRUCTURES
// ============================================================



/// Dev wallet profile
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DevProfile {
    /// Wallet address
    pub address: String,
    
    /// Display name (if known)
    pub name: Option<String>,
    
    /// Total tokens created
    pub tokens_created: u32,
    
    /// Successful pumps (>100%)
    pub successful_pumps: u32,
    
    /// Rugs/failures
    pub rugs: u32,
    
    /// Average pump percentage
    pub avg_pump_percent: f64,
    
    /// Best pump percentage
    pub best_pump_percent: f64,
    
    /// Success rate (0-1)
    pub success_rate: f64,
    
    /// Last activity timestamp
    pub last_activity: u64,
    
    /// Is currently active
    pub is_active: bool,
    
    /// Priority score (for buying decision)
    pub priority_score: f64,
    
    /// Source (leaked, analyzed, manual)
    pub source: String,
}

impl DevProfile {
    /// Create new profile from address
    pub fn new(address: String, source: String) -> Self {
        Self {
            address,
            name: None,
            tokens_created: 0,
            successful_pumps: 0,
            rugs: 0,
            avg_pump_percent: 0.0,
            best_pump_percent: 0.0,
            success_rate: 0.5, // Default neutral
            last_activity: 0,
            is_active: true,
            priority_score: 50.0,
            source,
        }
    }
    
    /// Update profile with new token result
    pub fn update(&mut self, pump_percent: f64, is_rug: bool) {
        self.tokens_created += 1;
        self.last_activity = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        
        if is_rug {
            self.rugs += 1;
        } else if pump_percent > 100.0 {
            self.successful_pumps += 1;
            if pump_percent > self.best_pump_percent {
                self.best_pump_percent = pump_percent;
            }
        }
        
        // Update averages
        self.avg_pump_percent = (self.avg_pump_percent * (self.tokens_created - 1) as f64 + pump_percent)
            / self.tokens_created as f64;
        
        self.success_rate = self.successful_pumps as f64 / self.tokens_created as f64;
        
        // Update priority score
        self.priority_score = self.success_rate * 50.0 + (self.avg_pump_percent / 10.0).min(50.0);
    }
}

/// Dev activity event
#[derive(Debug, Clone)]
pub struct DevActivity {
    pub dev_address: String,
    pub activity_type: DevActivityType,
    pub token_mint: Option<String>,
    pub timestamp: u64,
    pub tx_signature: String,
    pub details: HashMap<String, String>,
}

/// Type of dev activity
#[derive(Debug, Clone, PartialEq)]
pub enum DevActivityType {
    TokenCreate,
    TokenBuy,
    TokenSell,
    LiquidityAdd,
    LiquidityRemove,
    Transfer,
    Unknown,
}

/// Frontrun opportunity
#[derive(Debug, Clone)]
pub struct FrontrunOpportunity {
    pub dev_profile: DevProfile,
    pub token_mint: String,
    pub detected_at: Instant,
    pub time_since_create_ms: u64,
    pub recommended_sol: f64,
    pub confidence: f64,
    pub should_buy: bool,
}

/// Dev watcher statistics
#[derive(Debug, Clone, Default)]
pub struct DevWatcherStats {
    pub devs_tracked: u64,
    pub activities_detected: u64,
    pub frontrun_opportunities: u64,
    pub frontrun_executed: u64,
    pub frontrun_profit_sol: f64,
    pub avg_detection_time_ms: f64,
    pub best_frontrun_profit: f64,
}

// ============================================================
// DEV WALLET WATCHER
// ============================================================

/// Main dev wallet watcher
pub struct DevWalletWatcher {
    /// Configuration
    config: DevWatcherConfig,
    
    /// HTTP client
    client: Client,
    
    /// RPC URL
    rpc_url: String,
    
    /// Main wallet for frontrunning
    wallet: Arc<Keypair>,
    
    /// Tracked dev profiles
    dev_profiles: Arc<RwLock<HashMap<String, DevProfile>>>,
    
    /// Activity channel
    activity_tx: Option<mpsc::Sender<DevActivity>>,
    
    /// Multi-bundle manager
    multi_bundle: Option<Arc<MultiBundleManager>>,
    
    /// Statistics
    stats: Arc<RwLock<DevWatcherStats>>,
    
    /// Running flag
    is_running: Arc<RwLock<bool>>,
}

impl DevWalletWatcher {
    /// Create new dev wallet watcher
    pub fn new(
        config: DevWatcherConfig,
        rpc_url: String,
        wallet: Arc<Keypair>,
    ) -> Self {
        info!("👁️ Dev Wallet Watcher initialized");
        
        Self {
            config,
            client: Client::builder()
                .timeout(Duration::from_secs(30))
                .build()
                .unwrap(),
            rpc_url,
            wallet,
            dev_profiles: Arc::new(RwLock::new(HashMap::new())),
            activity_tx: None,
            multi_bundle: None,
            stats: Arc::new(RwLock::new(DevWatcherStats::default())),
            is_running: Arc::new(RwLock::new(false)),
        }
    }
    
    /// Add multi-bundle manager
    pub fn with_multi_bundle(mut self, manager: Arc<MultiBundleManager>) -> Self {
        self.multi_bundle = Some(manager);
        self
    }
    
    /// Load known dev wallets
    pub async fn load_known_devs(&self) -> Result<()> {
        let mut profiles = self.dev_profiles.write().await;
        
        // Load from hardcoded successful devs
        for (addr, success_rate, avg_pump) in known_devs::SUCCESSFUL_DEVS {
            let mut profile = DevProfile::new(addr.to_string(), "analyzed".to_string());
            profile.success_rate = *success_rate;
            profile.avg_pump_percent = *avg_pump;
            profile.priority_score = success_rate * 50.0 + (avg_pump / 10.0).min(50.0);
            profiles.insert(addr.to_string(), profile);
        }
        
        // Load leaked wallets
        if self.config.monitor_leaked_wallets {
            for addr in known_devs::LEAKED_WALLETS {
                if !profiles.contains_key(*addr) {
                    let profile = DevProfile::new(addr.to_string(), "leaked".to_string());
                    profiles.insert(addr.to_string(), profile);
                }
            }
        }
        
        // Load custom wallets from config
        for addr in &self.config.custom_dev_wallets {
            if !profiles.contains_key(addr) {
                let profile = DevProfile::new(addr.clone(), "custom".to_string());
                profiles.insert(addr.clone(), profile);
            }
        }
        
        // Update stats
        {
            let mut stats = self.stats.write().await;
            stats.devs_tracked = profiles.len() as u64;
        }
        
        info!("👁️ Loaded {} dev wallets to track", profiles.len());
        
        Ok(())
    }
    
    /// Add dev wallet to watch list
    pub async fn add_dev_wallet(&self, address: String, source: String) -> Result<()> {
        let profile = DevProfile::new(address.clone(), source);
        
        let mut profiles = self.dev_profiles.write().await;
        profiles.insert(address.clone(), profile);
        
        info!("👁️ Added dev wallet: {}", address);
        
        Ok(())
    }
    
    /// Remove dev wallet from watch list
    pub async fn remove_dev_wallet(&self, address: &str) -> Result<()> {
        let mut profiles = self.dev_profiles.write().await;
        profiles.remove(address);
        
        Ok(())
    }
    
    /// Start watching via gRPC (Helius Yellowstone)
    pub async fn start_grpc_watcher(&self) -> Result<()> {
        if !self.config.enabled {
            return Err(anyhow!("Dev watcher is disabled"));
        }
        
        let grpc_url = self.config.grpc_endpoint.as_ref()
            .ok_or_else(|| anyhow!("No gRPC endpoint configured"))?;
        
        info!("👁️ Starting gRPC watcher on {}", grpc_url);
        
        *self.is_running.write().await = true;
        
        // Get watched addresses
        let watched_addresses: Vec<String> = {
            let profiles = self.dev_profiles.read().await;
            profiles.keys().cloned().collect()
        };
        
        if watched_addresses.is_empty() {
            return Err(anyhow!("No dev wallets to watch"));
        }
        
        // In production: Connect to Yellowstone gRPC and subscribe to accounts
        // This is a simulation
        
        let is_running = self.is_running.clone();
        let dev_profiles = self.dev_profiles.clone();
        let stats = self.stats.clone();
        let config = self.config.clone();
        let multi_bundle = self.multi_bundle.clone();
        let wallet = self.wallet.clone();
        
        tokio::spawn(async move {
            while *is_running.read().await {
                // Simulate checking for activity
                tokio::time::sleep(Duration::from_millis(100)).await;
                
                // In production: Process gRPC stream updates
                // Check for token creates from watched wallets
            }
        });
        
        Ok(())
    }
    
    /// Start watching via WebSocket (fallback)
    pub async fn start_websocket_watcher(&self) -> Result<()> {
        if !self.config.enabled {
            return Err(anyhow!("Dev watcher is disabled"));
        }
        
        info!("👁️ Starting WebSocket watcher");
        
        *self.is_running.write().await = true;
        
        // WebSocket subscription to Pump.fun program logs
        // Filter for transactions from watched wallets
        
        Ok(())
    }
    
    /// Stop watcher
    pub async fn stop(&self) {
        *self.is_running.write().await = false;
        info!("👁️ Dev watcher stopped");
    }
    
    /// Process detected activity
    pub async fn process_activity(&self, activity: DevActivity) -> Result<Option<FrontrunOpportunity>> {
        // Update stats
        {
            let mut stats = self.stats.write().await;
            stats.activities_detected += 1;
        }
        
        // Check if it's a token create
        if activity.activity_type != DevActivityType::TokenCreate {
            return Ok(None);
        }
        
        let token_mint = activity.token_mint.as_ref()
            .ok_or_else(|| anyhow!("No token mint in create activity"))?;
        
        // Get dev profile
        let profile = {
            let profiles = self.dev_profiles.read().await;
            profiles.get(&activity.dev_address).cloned()
        };
        
        let dev = match profile {
            Some(p) => p,
            None => {
                warn!("Unknown dev: {}", activity.dev_address);
                return Ok(None);
            }
        };
        
        // Check if dev meets criteria
        if dev.success_rate < self.config.min_success_rate {
            debug!(
                "Dev {} success rate too low: {:.2}% < {:.2}%",
                activity.dev_address,
                dev.success_rate * 100.0,
                self.config.min_success_rate * 100.0
            );
            return Ok(None);
        }
        
        // Calculate recommended position size based on dev history
        let recommended_sol = self.calculate_position_size(&dev);
        
        // Calculate confidence
        let confidence = self.calculate_confidence(&dev);
        
        let opportunity = FrontrunOpportunity {
            dev_profile: dev.clone(),
            token_mint: token_mint.clone(),
            detected_at: Instant::now(),
            time_since_create_ms: 0, // Ideally < 100ms
            recommended_sol,
            confidence,
            should_buy: confidence > 0.6 && recommended_sol > 0.0,
        };
        
        info!(
            "🎯 FRONTRUN OPPORTUNITY: {} by {} (success: {:.1}%, confidence: {:.1}%)",
            token_mint,
            dev.address[..8].to_string(),
            dev.success_rate * 100.0,
            confidence * 100.0
        );
        
        // Update stats
        {
            let mut stats = self.stats.write().await;
            stats.frontrun_opportunities += 1;
        }
        
        // Auto-buy if enabled
        if self.config.auto_buy_on_create && opportunity.should_buy {
            if let Err(e) = self.execute_frontrun(&opportunity).await {
                error!("Frontrun failed: {}", e);
            }
        }
        
        Ok(Some(opportunity))
    }
    
    /// Calculate position size based on dev history
    fn calculate_position_size(&self, dev: &DevProfile) -> f64 {
        let base = self.config.max_frontrun_sol;
        
        // Scale by success rate
        let success_factor = dev.success_rate.max(0.0).min(1.0);
        
        // Scale by historical performance
        let perf_factor = (dev.avg_pump_percent / 500.0).min(2.0); // Cap at 2x for 500%+ avg
        
        // Scale by recency (active devs get more)
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let days_since_active = (now - dev.last_activity) / 86400;
        let recency_factor = if days_since_active < 7 { 1.0 } else { 0.7 };
        
        (base * success_factor * perf_factor * recency_factor).min(self.config.max_frontrun_sol)
    }
    
    /// Calculate confidence score
    fn calculate_confidence(&self, dev: &DevProfile) -> f64 {
        let mut confidence = 0.0;
        
        // Base from success rate
        confidence += dev.success_rate * 0.4;
        
        // Bonus for track record
        if dev.tokens_created > 10 && dev.success_rate > 0.6 {
            confidence += 0.2;
        }
        
        // Bonus for high avg pump
        if dev.avg_pump_percent > 300.0 {
            confidence += 0.15;
        }
        
        // Penalty for rugs
        let rug_rate = dev.rugs as f64 / dev.tokens_created.max(1) as f64;
        confidence -= rug_rate * 0.3;
        
        // Cap at 0-1
        confidence.max(0.0).min(1.0)
    }
    
    /// Execute frontrun buy
    async fn execute_frontrun(&self, opportunity: &FrontrunOpportunity) -> Result<String> {
        if opportunity.recommended_sol <= 0.0 {
            return Err(anyhow!("Position size is 0"));
        }
        
        info!(
            "⚡ FRONTRUNNING: {} with {} SOL",
            opportunity.token_mint,
            opportunity.recommended_sol
        );
        
        // Delay as configured (minimal for speed)
        tokio::time::sleep(Duration::from_millis(self.config.frontrun_delay_ms)).await;
        
        // Build buy instruction
        let lamports = (opportunity.recommended_sol * 1_000_000_000.0) as u64;
        let mint = Pubkey::from_str(&opportunity.token_mint)?;
        let pump_program = Pubkey::from_str("6EF8rrecthR5Dkzon8Nwu78hRvfCKubJ14M5uBEwF6P")?;
        
        let mut data = vec![0x66, 0x06, 0x3d, 0x12, 0x01, 0x00, 0x00, 0x00]; // Buy discriminator
        data.extend_from_slice(&lamports.to_le_bytes());
        
        let ix = solana_sdk::instruction::Instruction {
            program_id: pump_program,
            accounts: vec![
                solana_sdk::instruction::AccountMeta::new(mint, false),
                solana_sdk::instruction::AccountMeta::new(self.wallet.pubkey(), true),
            ],
            data,
        };
        
        // Send via multi-bundle for priority
        let tx_sig = if let Some(ref mb) = self.multi_bundle {
            // In production: mb.send_bundle_race(...)
            format!("frontrun_bundle_{}", opportunity.token_mint)
        } else {
            // Direct RPC
            format!("frontrun_direct_{}", opportunity.token_mint)
        };
        
        // Update stats
        {
            let mut stats = self.stats.write().await;
            stats.frontrun_executed += 1;
        }
        
        info!("⚡ Frontrun executed: {}", tx_sig);
        
        Ok(tx_sig)
    }
    
    /// Analyze on-chain history for a wallet
    pub async fn analyze_wallet(&self, address: &str) -> Result<DevProfile> {
        info!("🔍 Analyzing wallet: {}", address);
        
        // Query Helius for transaction history
        let helius_key = self.config.helius_api_key.as_ref()
            .ok_or_else(|| anyhow!("No Helius API key"))?;
        
        let url = format!(
            "https://api.helius.xyz/v0/addresses/{}/transactions?api-key={}&limit=100",
            address, helius_key
        );
        
        let response = self.client.get(&url).send().await?;
        
        if !response.status().is_success() {
            return Err(anyhow!("Helius API error: {}", response.status()));
        }
        
        #[derive(Deserialize)]
        struct HeliusTx {
            #[serde(rename = "type")]
            tx_type: String,
            timestamp: u64,
        }
        
        let txs: Vec<HeliusTx> = response.json().await?;
        
        // Analyze transactions for token creates
        let mut profile = DevProfile::new(address.to_string(), "analyzed".to_string());
        
        for tx in txs {
            if tx.tx_type.contains("CREATE") || tx.tx_type.contains("TOKEN_MINT") {
                profile.tokens_created += 1;
                profile.last_activity = tx.timestamp;
            }
        }
        
        // Calculate preliminary success rate (would need price data for accuracy)
        profile.success_rate = 0.5; // Default, update with real analysis
        
        info!(
            "🔍 Wallet {} analyzed: {} tokens created",
            address, profile.tokens_created
        );
        
        // Store profile
        {
            let mut profiles = self.dev_profiles.write().await;
            profiles.insert(address.to_string(), profile.clone());
        }
        
        Ok(profile)
    }
    
    /// Get all tracked dev profiles
    pub async fn get_dev_profiles(&self) -> HashMap<String, DevProfile> {
        self.dev_profiles.read().await.clone()
    }
    
    /// Get top devs by priority score
    pub async fn get_top_devs(&self, limit: usize) -> Vec<DevProfile> {
        let profiles = self.dev_profiles.read().await;
        let mut devs: Vec<DevProfile> = profiles.values().cloned().collect();
        devs.sort_by(|a, b| b.priority_score.partial_cmp(&a.priority_score).unwrap());
        devs.truncate(limit);
        devs
    }
    
    /// Get statistics
    pub async fn get_stats(&self) -> DevWatcherStats {
        self.stats.read().await.clone()
    }
}

// ============================================================
// TESTS
// ============================================================

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_default_config() {
        let config = DevWatcherConfig::default();
        assert!(!config.enabled);
        assert_eq!(config.min_success_rate, 0.5);
    }
    
    #[test]
    fn test_dev_profile_update() {
        let mut profile = DevProfile::new("test".to_string(), "test".to_string());
        
        // Add successful trade
        profile.update(150.0, false);
        assert_eq!(profile.tokens_created, 1);
        assert_eq!(profile.successful_pumps, 1);
        assert_eq!(profile.success_rate, 1.0);
        
        // Add rug
        profile.update(-50.0, true);
        assert_eq!(profile.tokens_created, 2);
        assert_eq!(profile.rugs, 1);
        assert_eq!(profile.success_rate, 0.5);
    }
    
    #[test]
    fn test_position_sizing() {
        let config = DevWatcherConfig {
            enabled: true,
            max_frontrun_sol: 0.1,
            ..Default::default()
        };
        
        let watcher = DevWalletWatcher::new(
            config,
            "https://api.mainnet-beta.solana.com".to_string(),
            Arc::new(Keypair::new()),
        );
        
        let mut dev = DevProfile::new("test".to_string(), "test".to_string());
        dev.success_rate = 0.8;
        dev.avg_pump_percent = 400.0;
        dev.last_activity = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        
        let size = watcher.calculate_position_size(&dev);
        assert!(size > 0.0);
        assert!(size <= 0.1);
    }
}
