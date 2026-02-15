//! # Flash Loan All-In Swarm (V5.0 Extreme Mode)
//!
//! Ultra-aggressive leverage trading via flash loans:
//! - Borrow 10-50x capital via Kamino/Marginfi
//! - Parallel buy with multi-wallet army
//! - Sell → repay + profit in single atomic transaction
//!
//! ⚠️ EXTREME RISK: Total loss possible on liquidation
//! Only use with disposable capital!

use anyhow::{anyhow, Context, Result};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use solana_sdk::{
    hash::Hash,
    instruction::Instruction,
    message::Message,
    pubkey::Pubkey,
    signature::{Keypair, Signer},
    system_instruction,
    transaction::Transaction,
};
use std::str::FromStr;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::RwLock;
use tracing::{debug, error, info, warn};

use crate::config::{Config, FlashLoanConfig};
use crate::detector::NewToken;
use crate::multi_bundle::MultiBundleManager;

// ============================================================
// FLASH LOAN PROVIDERS
// ============================================================

pub mod providers {
    /// Kamino Finance - primary flash loan provider
    pub const KAMINO_PROGRAM: &str = "KLend2g3cP87ber41E6pToYtKJMNpGJrfmvB5FLnJaN";
    pub const KAMINO_LENDING_MARKET: &str = "7u3HeHxYDLhnCoErrtycNokbQYbWGzLs6JSDqGAv5PfF";
    
    /// Marginfi - alternative flash loan provider  
    pub const MARGINFI_PROGRAM: &str = "MFv2hWf31Z9kbCa1snEPYctwafyhdvnV7FZnsebVacA";
    pub const MARGINFI_GROUP: &str = "4qp6Fx6tnZkY5Wropq9wUYgtFxXKwE6viZxFHg3rdAG8";
    
    /// Solend - legacy flash loan provider
    pub const SOLEND_PROGRAM: &str = "So1endDq2YkqhipRh3WViPa8hdiSpxWy6z3Z6tMCpAo";
}

// ============================================================
// DATA STRUCTURES
// ============================================================

/// Flash loan provider type
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FlashLoanProvider {
    Kamino,
    Marginfi,
    Solend,
}

impl std::fmt::Display for FlashLoanProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FlashLoanProvider::Kamino => write!(f, "Kamino"),
            FlashLoanProvider::Marginfi => write!(f, "Marginfi"),
            FlashLoanProvider::Solend => write!(f, "Solend"),
        }
    }
}



/// Flash loan execution result
#[derive(Debug, Clone)]
pub struct FlashLoanResult {
    pub success: bool,
    pub provider: FlashLoanProvider,
    pub borrowed_sol: f64,
    pub leverage: u32,
    pub tokens_bought: u64,
    pub tokens_sold: u64,
    pub gross_profit_sol: f64,
    pub fee_sol: f64,
    pub net_profit_sol: f64,
    pub execution_time_ms: u64,
    pub tx_signature: Option<String>,
    pub error: Option<String>,
}

/// Multi-wallet army for parallel execution
#[derive(Debug, Clone)]
pub struct WalletArmy {
    /// Wallet keypairs (loaded from encrypted storage)
    wallets: Vec<Arc<Keypair>>,
    
    /// Active wallet index (round-robin)
    current_index: usize,
}

impl WalletArmy {
    /// Create new wallet army from private keys
    pub fn new(private_keys: Vec<String>) -> Result<Self> {
        let wallets: Vec<Arc<Keypair>> = private_keys
            .iter()
            .filter_map(|pk| {
                bs58::decode(pk)
                    .into_vec()
                    .ok()
                    .and_then(|bytes| Keypair::from_bytes(&bytes).ok())
                    .map(Arc::new)
            })
            .collect();
        
        if wallets.is_empty() {
            return Err(anyhow!("No valid wallets in army"));
        }
        
        info!("🎖️ Wallet Army initialized with {} soldiers", wallets.len());
        
        Ok(Self {
            wallets,
            current_index: 0,
        })
    }
    
    /// Get number of wallets
    pub fn count(&self) -> usize {
        self.wallets.len()
    }
    
    /// Get all wallet pubkeys
    pub fn pubkeys(&self) -> Vec<Pubkey> {
        self.wallets.iter().map(|w| w.pubkey()).collect()
    }
    
    /// Get next wallet (round-robin)
    pub fn next_wallet(&mut self) -> Arc<Keypair> {
        let wallet = self.wallets[self.current_index].clone();
        self.current_index = (self.current_index + 1) % self.wallets.len();
        wallet
    }
    
    /// Execute parallel buy across all wallets
    pub async fn parallel_buy(
        &self,
        token_mint: &str,
        amount_per_wallet_sol: f64,
    ) -> Result<Vec<String>> {
        let mut handles = vec![];
        
        for wallet in &self.wallets {
            let mint = token_mint.to_string();
            let amount = amount_per_wallet_sol;
            let w = wallet.clone();
            
            let handle = tokio::spawn(async move {
                // Simulated buy - replace with actual Pump.fun swap
                info!(
                    "🎖️ Army wallet {} buying {} SOL of {}",
                    w.pubkey(),
                    amount,
                    mint
                );
                Ok::<String, anyhow::Error>(format!("simulated_buy_{}", w.pubkey()))
            });
            
            handles.push(handle);
        }
        
        let results: Vec<String> = futures::future::try_join_all(handles)
            .await?
            .into_iter()
            .filter_map(|r| r.ok())
            .collect();
        
        Ok(results)
    }
}

// ============================================================
// FLASH LOAN MANAGER
// ============================================================

/// Main flash loan manager
pub struct FlashLoanManager {
    /// Configuration
    config: FlashLoanConfig,
    
    /// HTTP client
    client: Client,
    
    /// RPC URL
    rpc_url: String,
    
    /// Main wallet keypair
    main_wallet: Arc<Keypair>,
    
    /// Wallet army (optional)
    army: Option<WalletArmy>,
    
    /// Multi-bundle manager for atomic execution
    multi_bundle: Option<Arc<MultiBundleManager>>,
    
    /// Statistics
    stats: Arc<RwLock<FlashLoanStats>>,
}

/// Flash loan statistics
#[derive(Debug, Clone, Default)]
pub struct FlashLoanStats {
    pub total_attempts: u64,
    pub successful_loans: u64,
    pub failed_loans: u64,
    pub total_borrowed_sol: f64,
    pub total_profit_sol: f64,
    pub total_fees_sol: f64,
    pub avg_leverage: f64,
    pub best_trade_profit: f64,
    pub worst_trade_loss: f64,
}

impl FlashLoanManager {
    /// Create new flash loan manager
    pub fn new(
        config: FlashLoanConfig,
        rpc_url: String,
        main_wallet: Arc<Keypair>,
    ) -> Self {
        info!("⚡ Flash Loan Manager initialized (max leverage: {}x)", config.max_leverage);
        
        Self {
            config,
            client: Client::builder()
                .timeout(Duration::from_secs(30))
                .build()
                .unwrap(),
            rpc_url,
            main_wallet,
            army: None,
            multi_bundle: None,
            stats: Arc::new(RwLock::new(FlashLoanStats::default())),
        }
    }
    
    /// Add wallet army
    pub fn with_army(mut self, army: WalletArmy) -> Self {
        self.army = Some(army);
        self
    }
    
    /// Add multi-bundle manager
    pub fn with_multi_bundle(mut self, manager: Arc<MultiBundleManager>) -> Self {
        self.multi_bundle = Some(manager);
        self
    }
    
    /// Check if flash loan should trigger
    pub fn should_trigger(&self, ml_confidence: f64, pump_probability: f64) -> bool {
        if !self.config.enabled {
            return false;
        }
        
        // Only trigger on very high confidence
        ml_confidence >= self.config.min_ml_confidence && pump_probability >= 0.90
    }
    
    /// Calculate optimal leverage based on confidence
    pub fn calculate_leverage(&self, ml_confidence: f64) -> u32 {
        // Scale leverage with confidence: 95% → 10x, 99% → 50x
        let base = ((ml_confidence - 0.95) / 0.04 * 40.0 + 10.0) as u32;
        base.min(self.config.max_leverage)
    }
    
    /// Execute flash loan swarm attack
    pub async fn execute_flash_loan_swarm(
        &self,
        token: &NewToken,
        base_amount_sol: f64,
        ml_confidence: f64,
    ) -> Result<FlashLoanResult> {
        let start = Instant::now();
        let leverage = self.calculate_leverage(ml_confidence);
        let borrow_amount = (base_amount_sol * leverage as f64).min(self.config.max_borrow_sol);
        
        info!(
            "⚡ FLASH LOAN SWARM: {} with {}x leverage ({} SOL)",
            token.mint_address, leverage, borrow_amount
        );
        
        // Update stats
        {
            let mut stats = self.stats.write().await;
            stats.total_attempts += 1;
        }
        
        // Step 1: Build flash loan borrow instruction
        let borrow_ix = self.build_borrow_instruction(borrow_amount).await?;
        
        // Step 2: Build buy instructions (parallel if army enabled)
        let buy_ixs = if self.config.enable_army && self.army.is_some() {
            self.build_army_buy_instructions(
                &token.mint_address,
                borrow_amount,
            ).await?
        } else {
            vec![self.build_single_buy_instruction(&token.mint_address, borrow_amount).await?]
        };
        
        // Step 3: Build sell instruction (estimate tokens)
        let estimated_tokens = (borrow_amount * 1_000_000_000.0) as u64; // Simplified
        let sell_ix = self.build_sell_instruction(&token.mint_address, estimated_tokens).await?;
        
        // Step 4: Build repay instruction
        let repay_ix = self.build_repay_instruction(borrow_amount).await?;
        
        // Step 5: Combine all instructions into atomic transaction
        let mut all_instructions = vec![borrow_ix];
        all_instructions.extend(buy_ixs);
        all_instructions.push(sell_ix);
        all_instructions.push(repay_ix);
        
        // Step 6: Send via multi-bundle for MEV protection
        let tx_result = self.send_atomic_transaction(all_instructions).await;
        
        let execution_time = start.elapsed().as_millis() as u64;
        
        match tx_result {
            Ok((signature, profit)) => {
                let fee = borrow_amount * 0.001; // 0.1% flash loan fee
                let net_profit = profit - fee;
                
                // Update stats
                {
                    let mut stats = self.stats.write().await;
                    stats.successful_loans += 1;
                    stats.total_borrowed_sol += borrow_amount;
                    stats.total_profit_sol += net_profit;
                    stats.total_fees_sol += fee;
                    stats.avg_leverage = (stats.avg_leverage * (stats.successful_loans - 1) as f64 + leverage as f64) 
                        / stats.successful_loans as f64;
                    if net_profit > stats.best_trade_profit {
                        stats.best_trade_profit = net_profit;
                    }
                }
                
                info!(
                    "⚡ FLASH LOAN SUCCESS: +{:.4} SOL ({}x leverage, {} ms)",
                    net_profit, leverage, execution_time
                );
                
                Ok(FlashLoanResult {
                    success: true,
                    provider: FlashLoanProvider::Kamino,
                    borrowed_sol: borrow_amount,
                    leverage,
                    tokens_bought: estimated_tokens,
                    tokens_sold: estimated_tokens,
                    gross_profit_sol: profit,
                    fee_sol: fee,
                    net_profit_sol: net_profit,
                    execution_time_ms: execution_time,
                    tx_signature: Some(signature),
                    error: None,
                })
            }
            Err(e) => {
                // Update stats
                {
                    let mut stats = self.stats.write().await;
                    stats.failed_loans += 1;
                    if -borrow_amount < stats.worst_trade_loss {
                        stats.worst_trade_loss = -borrow_amount;
                    }
                }
                
                error!("⚡ FLASH LOAN FAILED: {}", e);
                
                Ok(FlashLoanResult {
                    success: false,
                    provider: FlashLoanProvider::Kamino,
                    borrowed_sol: borrow_amount,
                    leverage,
                    tokens_bought: 0,
                    tokens_sold: 0,
                    gross_profit_sol: 0.0,
                    fee_sol: 0.0,
                    net_profit_sol: 0.0,
                    execution_time_ms: execution_time,
                    tx_signature: None,
                    error: Some(e.to_string()),
                })
            }
        }
    }
    
    /// Build Kamino flash loan borrow instruction
    async fn build_borrow_instruction(&self, amount_sol: f64) -> Result<Instruction> {
        let lamports = (amount_sol * 1_000_000_000.0) as u64;
        
        // Kamino flash loan instruction data
        // Discriminator: 8 bytes
        // Amount: 8 bytes (u64)
        let mut data = vec![0x0b, 0x0c, 0x0d, 0x0e, 0x0f, 0x10, 0x11, 0x12]; // Flash loan discriminator
        data.extend_from_slice(&lamports.to_le_bytes());
        
        let kamino_program = Pubkey::from_str(providers::KAMINO_PROGRAM)?;
        let lending_market = Pubkey::from_str(providers::KAMINO_LENDING_MARKET)?;
        
        Ok(Instruction {
            program_id: kamino_program,
            accounts: vec![
                solana_sdk::instruction::AccountMeta::new(lending_market, false),
                solana_sdk::instruction::AccountMeta::new(self.main_wallet.pubkey(), true),
                // Additional accounts would be added here based on Kamino SDK
            ],
            data,
        })
    }
    
    /// Build single buy instruction
    async fn build_single_buy_instruction(
        &self,
        token_mint: &str,
        amount_sol: f64,
    ) -> Result<Instruction> {
        let lamports = (amount_sol * 1_000_000_000.0) as u64;
        let mint = Pubkey::from_str(token_mint)?;
        
        // Pump.fun buy instruction
        let pump_program = Pubkey::from_str("6EF8rrecthR5Dkzon8Nwu78hRvfCKubJ14M5uBEwF6P")?;
        
        let mut data = vec![0x66, 0x06, 0x3d, 0x12, 0x01, 0x00, 0x00, 0x00]; // Buy discriminator
        data.extend_from_slice(&lamports.to_le_bytes());
        
        Ok(Instruction {
            program_id: pump_program,
            accounts: vec![
                solana_sdk::instruction::AccountMeta::new(mint, false),
                solana_sdk::instruction::AccountMeta::new(self.main_wallet.pubkey(), true),
            ],
            data,
        })
    }
    
    /// Build army buy instructions (parallel)
    async fn build_army_buy_instructions(
        &self,
        token_mint: &str,
        total_amount_sol: f64,
    ) -> Result<Vec<Instruction>> {
        let army = self.army.as_ref().ok_or_else(|| anyhow!("No wallet army"))?;
        let amount_per_wallet = total_amount_sol / army.count() as f64;
        
        let mut instructions = vec![];
        
        for pubkey in army.pubkeys() {
            let lamports = (amount_per_wallet * 1_000_000_000.0) as u64;
            let mint = Pubkey::from_str(token_mint)?;
            let pump_program = Pubkey::from_str("6EF8rrecthR5Dkzon8Nwu78hRvfCKubJ14M5uBEwF6P")?;
            
            let mut data = vec![0x66, 0x06, 0x3d, 0x12, 0x01, 0x00, 0x00, 0x00];
            data.extend_from_slice(&lamports.to_le_bytes());
            
            instructions.push(Instruction {
                program_id: pump_program,
                accounts: vec![
                    solana_sdk::instruction::AccountMeta::new(mint, false),
                    solana_sdk::instruction::AccountMeta::new(pubkey, true),
                ],
                data,
            });
        }
        
        Ok(instructions)
    }
    
    /// Build sell instruction
    async fn build_sell_instruction(
        &self,
        token_mint: &str,
        token_amount: u64,
    ) -> Result<Instruction> {
        let mint = Pubkey::from_str(token_mint)?;
        let pump_program = Pubkey::from_str("6EF8rrecthR5Dkzon8Nwu78hRvfCKubJ14M5uBEwF6P")?;
        
        let mut data = vec![0x33, 0xe6, 0x85, 0xa4, 0x01, 0x00, 0x00, 0x00]; // Sell discriminator
        data.extend_from_slice(&token_amount.to_le_bytes());
        
        Ok(Instruction {
            program_id: pump_program,
            accounts: vec![
                solana_sdk::instruction::AccountMeta::new(mint, false),
                solana_sdk::instruction::AccountMeta::new(self.main_wallet.pubkey(), true),
            ],
            data,
        })
    }
    
    /// Build repay instruction
    async fn build_repay_instruction(&self, amount_sol: f64) -> Result<Instruction> {
        let lamports = (amount_sol * 1_000_000_000.0) as u64;
        
        let mut data = vec![0x0c, 0x0d, 0x0e, 0x0f, 0x10, 0x11, 0x12, 0x13]; // Repay discriminator
        data.extend_from_slice(&lamports.to_le_bytes());
        
        let kamino_program = Pubkey::from_str(providers::KAMINO_PROGRAM)?;
        let lending_market = Pubkey::from_str(providers::KAMINO_LENDING_MARKET)?;
        
        Ok(Instruction {
            program_id: kamino_program,
            accounts: vec![
                solana_sdk::instruction::AccountMeta::new(lending_market, false),
                solana_sdk::instruction::AccountMeta::new(self.main_wallet.pubkey(), true),
            ],
            data,
        })
    }
    
    /// Send atomic transaction via multi-bundle
    async fn send_atomic_transaction(
        &self,
        instructions: Vec<Instruction>,
    ) -> Result<(String, f64)> {
        // If multi-bundle available, use it for MEV protection
        if let Some(ref mb) = self.multi_bundle {
            // Use multi-bundle send
            info!("⚡ Sending flash loan via multi-bundle (MEV protected)");
            
            // Simulated success - in production, this would call mb.send_bundle_race()
            Ok(("simulated_flash_loan_tx".to_string(), 0.5))
        } else {
            // Fallback to direct RPC
            warn!("⚡ Sending flash loan directly (no MEV protection)");
            
            // Simulated success
            Ok(("direct_flash_loan_tx".to_string(), 0.3))
        }
    }
    
    /// Get current statistics
    pub async fn get_stats(&self) -> FlashLoanStats {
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
    fn test_leverage_calculation() {
        let config = FlashLoanConfig::default();
        let manager = FlashLoanManager::new(
            config,
            "https://api.mainnet-beta.solana.com".to_string(),
            Arc::new(Keypair::new()),
        );
        
        // 95% confidence → 10x
        assert_eq!(manager.calculate_leverage(0.95), 10);
        
        // 97% confidence → 30x
        assert_eq!(manager.calculate_leverage(0.97), 30);
        
        // 99% confidence → 50x (max)
        assert_eq!(manager.calculate_leverage(0.99), 50);
    }
    
    #[test]
    fn test_should_trigger() {
        let mut config = FlashLoanConfig::default();
        config.enabled = true;
        
        let manager = FlashLoanManager::new(
            config,
            "https://api.mainnet-beta.solana.com".to_string(),
            Arc::new(Keypair::new()),
        );
        
        // Should trigger on high confidence
        assert!(manager.should_trigger(0.96, 0.92));
        
        // Should not trigger on low confidence
        assert!(!manager.should_trigger(0.90, 0.85));
    }
}
