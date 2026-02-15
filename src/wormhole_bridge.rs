//! # Wormhole Cross-Chain Bridge Module (V5.0 Extreme Mode)
//!
//! Cross-chain token bridging and arbitrage:
//! - Bridge tokens from Solana to Base/Ethereum via Wormhole
//! - Multi-chain pump strategy
//! - Arbitrage opportunities across chains
//!
//! ⚠️ HIGH RISK: Bridge exploits and failed transfers possible
//! Always test with small amounts first!

use anyhow::{anyhow, Context, Result};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use solana_sdk::{
    instruction::Instruction,
    pubkey::Pubkey,
    signature::{Keypair, Signer},
};
use std::collections::HashMap;
use std::str::FromStr;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::RwLock;
use tracing::{debug, error, info, warn};

use crate::config::{Config, WormholeBridgeConfig};
use crate::multi_bundle::MultiBundleManager;

// ============================================================
// WORMHOLE CONSTANTS
// ============================================================

pub mod wormhole {
    /// Wormhole Core Bridge Program (Solana)
    pub const CORE_BRIDGE_PROGRAM: &str = "worm2ZoG2kUd4vFXhvjh93UUH596ayRfgQ2MgjNMTth";
    
    /// Token Bridge Program (Solana)
    pub const TOKEN_BRIDGE_PROGRAM: &str = "wormDTUJ6AWPNvk59vGQbDvGJmqbDTdgWgAqcLBCgUb";
    
    /// NFT Bridge Program
    pub const NFT_BRIDGE_PROGRAM: &str = "WnFt12ZrnzZrFZkt2xsNsaNWoQribnuQ5B5FrDbwDhD";
    
    /// Wormhole Chain IDs
    pub mod chains {
        pub const SOLANA: u16 = 1;
        pub const ETHEREUM: u16 = 2;
        pub const BSC: u16 = 4;
        pub const POLYGON: u16 = 5;
        pub const AVALANCHE: u16 = 6;
        pub const FANTOM: u16 = 10;
        pub const BASE: u16 = 30;
        pub const ARBITRUM: u16 = 23;
        pub const OPTIMISM: u16 = 24;
    }
    
    /// Wormhole API endpoints
    pub const MAINNET_GUARDIAN: &str = "https://wormhole-v2-mainnet-api.certus.one";
    pub const MAINNET_RPC: &str = "https://api.wormholescan.io";
}

/// Debridge (alternative cross-chain)
pub mod debridge {
    pub const API_URL: &str = "https://api.dln.trade/v1.0";
    pub const SOLANA_CHAIN_ID: u64 = 7565164;
    pub const BASE_CHAIN_ID: u64 = 8453;
}

// ============================================================
// DATA STRUCTURES
// ============================================================

/// Supported destination chains
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum DestinationChain {
    Base,
    Ethereum,
    Arbitrum,
    Optimism,
    Polygon,
    BSC,
    Avalanche,
}

impl DestinationChain {
    pub fn wormhole_id(&self) -> u16 {
        match self {
            DestinationChain::Base => wormhole::chains::BASE,
            DestinationChain::Ethereum => wormhole::chains::ETHEREUM,
            DestinationChain::Arbitrum => wormhole::chains::ARBITRUM,
            DestinationChain::Optimism => wormhole::chains::OPTIMISM,
            DestinationChain::Polygon => wormhole::chains::POLYGON,
            DestinationChain::BSC => wormhole::chains::BSC,
            DestinationChain::Avalanche => wormhole::chains::AVALANCHE,
        }
    }
    
    pub fn name(&self) -> &'static str {
        match self {
            DestinationChain::Base => "Base",
            DestinationChain::Ethereum => "Ethereum",
            DestinationChain::Arbitrum => "Arbitrum",
            DestinationChain::Optimism => "Optimism",
            DestinationChain::Polygon => "Polygon",
            DestinationChain::BSC => "BSC",
            DestinationChain::Avalanche => "Avalanche",
        }
    }
    
    pub fn native_dex(&self) -> &'static str {
        match self {
            DestinationChain::Base => "Uniswap V3",
            DestinationChain::Ethereum => "Uniswap V3",
            DestinationChain::Arbitrum => "Camelot",
            DestinationChain::Optimism => "Velodrome",
            DestinationChain::Polygon => "QuickSwap",
            DestinationChain::BSC => "PancakeSwap",
            DestinationChain::Avalanche => "TraderJoe",
        }
    }
}



/// Bridge transfer status
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum BridgeStatus {
    Initiated,
    PendingVAA,
    VAAReceived,
    Redeemed,
    Failed(String),
}

/// Bridge transfer tracking
#[derive(Debug, Clone)]
pub struct BridgeTransfer {
    pub id: String,
    pub source_chain: u16,
    pub destination_chain: DestinationChain,
    pub token_mint: String,
    pub amount: u64,
    pub sol_value: f64,
    pub initiated_at: Instant,
    pub status: BridgeStatus,
    pub source_tx: Option<String>,
    pub vaa_bytes: Option<Vec<u8>>,
    pub destination_tx: Option<String>,
    pub bridge_fee_sol: f64,
}

/// Bridge statistics
#[derive(Debug, Clone, Default)]
pub struct BridgeStats {
    pub total_transfers: u64,
    pub successful_transfers: u64,
    pub failed_transfers: u64,
    pub total_bridged_sol: f64,
    pub total_fees_sol: f64,
    pub avg_bridge_time_seconds: f64,
    pub arbitrage_profit_sol: f64,
}

// ============================================================
// WORMHOLE BRIDGE MANAGER
// ============================================================

/// Main Wormhole bridge manager
pub struct WormholeBridgeManager {
    /// Configuration
    config: WormholeBridgeConfig,
    
    /// HTTP client
    client: Client,
    
    /// Solana RPC URL
    rpc_url: String,
    
    /// Solana wallet
    solana_wallet: Arc<Keypair>,
    
    /// Multi-bundle manager (optional)
    multi_bundle: Option<Arc<MultiBundleManager>>,
    
    /// Active transfers
    transfers: Arc<RwLock<HashMap<String, BridgeTransfer>>>,
    
    /// Statistics
    stats: Arc<RwLock<BridgeStats>>,
}

impl WormholeBridgeManager {
    /// Create new bridge manager
    pub fn new(
        config: WormholeBridgeConfig,
        rpc_url: String,
        solana_wallet: Arc<Keypair>,
    ) -> Self {
        info!(
            "🌉 Wormhole Bridge Manager initialized (destination: {})",
            config.default_destination
        );
        
        Self {
            config,
            client: Client::builder()
                .timeout(Duration::from_secs(60))
                .build()
                .unwrap(),
            rpc_url,
            solana_wallet,
            multi_bundle: None,
            transfers: Arc::new(RwLock::new(HashMap::new())),
            stats: Arc::new(RwLock::new(BridgeStats::default())),
        }
    }
    
    /// Add multi-bundle manager
    pub fn with_multi_bundle(mut self, manager: Arc<MultiBundleManager>) -> Self {
        self.multi_bundle = Some(manager);
        self
    }
    
    /// Parse destination chain from string
    fn parse_destination(&self, name: &str) -> Result<DestinationChain> {
        match name.to_lowercase().as_str() {
            "base" => Ok(DestinationChain::Base),
            "ethereum" | "eth" => Ok(DestinationChain::Ethereum),
            "arbitrum" | "arb" => Ok(DestinationChain::Arbitrum),
            "optimism" | "op" => Ok(DestinationChain::Optimism),
            "polygon" | "matic" => Ok(DestinationChain::Polygon),
            "bsc" | "bnb" => Ok(DestinationChain::BSC),
            "avalanche" | "avax" => Ok(DestinationChain::Avalanche),
            _ => Err(anyhow!("Unknown chain: {}", name)),
        }
    }
    
    /// Estimate bridge fee
    pub async fn estimate_bridge_fee(
        &self,
        token_mint: &str,
        amount: u64,
        destination: DestinationChain,
    ) -> Result<f64> {
        // Query Wormhole for fee estimate
        let response = self.client
            .get(format!(
                "{}/api/v1/fee?chain={}&amount={}",
                wormhole::MAINNET_RPC,
                destination.wormhole_id(),
                amount
            ))
            .send()
            .await;
        
        match response {
            Ok(resp) if resp.status().is_success() => {
                #[derive(Deserialize)]
                struct FeeResponse {
                    fee_lamports: u64,
                }
                
                if let Ok(fee_resp) = resp.json::<FeeResponse>().await {
                    return Ok(fee_resp.fee_lamports as f64 / 1_000_000_000.0);
                }
            }
            _ => {}
        }
        
        // Fallback estimate (0.5% + 0.01 SOL base)
        let amount_sol = amount as f64 / 1_000_000_000.0;
        Ok(amount_sol * 0.005 + 0.01)
    }
    
    /// Bridge tokens to destination chain
    pub async fn bridge_to_chain(
        &self,
        token_mint: &str,
        amount: u64,
        destination: Option<DestinationChain>,
    ) -> Result<BridgeTransfer> {
        if !self.config.enabled {
            return Err(anyhow!("Bridge is disabled"));
        }
        
        let dest = destination.unwrap_or_else(|| {
            self.parse_destination(&self.config.default_destination)
                .unwrap_or(DestinationChain::Base)
        });
        
        let sol_value = amount as f64 / 1_000_000_000.0;
        
        if sol_value < self.config.min_bridge_value_sol {
            return Err(anyhow!(
                "Amount too small: {} SOL < {} SOL minimum",
                sol_value,
                self.config.min_bridge_value_sol
            ));
        }
        
        // Estimate fee
        let fee = self.estimate_bridge_fee(token_mint, amount, dest).await?;
        let fee_percent = fee / sol_value * 100.0;
        
        if fee_percent > self.config.max_bridge_fee_percent {
            return Err(anyhow!(
                "Bridge fee too high: {:.2}% > {:.2}% max",
                fee_percent,
                self.config.max_bridge_fee_percent
            ));
        }
        
        info!(
            "🌉 Bridging {} tokens to {} (fee: {:.4} SOL / {:.2}%)",
            token_mint, dest.name(), fee, fee_percent
        );
        
        // Step 1: Build transfer instruction
        let transfer_ix = self.build_transfer_instruction(token_mint, amount, dest).await?;
        
        // Step 2: Send transaction
        let tx_signature = self.send_bridge_transaction(vec![transfer_ix]).await?;
        
        // Step 3: Create transfer tracking
        let transfer_id = format!("bridge_{}_{}", token_mint, chrono::Utc::now().timestamp());
        
        let transfer = BridgeTransfer {
            id: transfer_id.clone(),
            source_chain: wormhole::chains::SOLANA,
            destination_chain: dest,
            token_mint: token_mint.to_string(),
            amount,
            sol_value,
            initiated_at: Instant::now(),
            status: BridgeStatus::Initiated,
            source_tx: Some(tx_signature),
            vaa_bytes: None,
            destination_tx: None,
            bridge_fee_sol: fee,
        };
        
        // Store transfer
        {
            let mut transfers = self.transfers.write().await;
            transfers.insert(transfer_id.clone(), transfer.clone());
        }
        
        // Update stats
        {
            let mut stats = self.stats.write().await;
            stats.total_transfers += 1;
            stats.total_bridged_sol += sol_value;
            stats.total_fees_sol += fee;
        }
        
        // Start VAA polling in background
        let transfers_clone = self.transfers.clone();
        let client_clone = self.client.clone();
        let id_clone = transfer_id.clone();
        
        tokio::spawn(async move {
            Self::poll_for_vaa(transfers_clone, client_clone, id_clone).await;
        });
        
        Ok(transfer)
    }
    
    /// Build Wormhole transfer instruction
    async fn build_transfer_instruction(
        &self,
        token_mint: &str,
        amount: u64,
        destination: DestinationChain,
    ) -> Result<Instruction> {
        let token_bridge = Pubkey::from_str(wormhole::TOKEN_BRIDGE_PROGRAM)?;
        let mint = Pubkey::from_str(token_mint)?;
        
        // Wormhole transfer_wrapped instruction
        // Discriminator + amount + recipient_chain + recipient_address + fee
        let mut data = vec![0x01]; // Transfer instruction
        data.extend_from_slice(&amount.to_le_bytes());
        data.extend_from_slice(&destination.wormhole_id().to_le_bytes());
        
        // Recipient address (EVM address padded to 32 bytes)
        let recipient = self.config.evm_wallet.as_ref()
            .ok_or_else(|| anyhow!("No EVM wallet configured"))?;
        let mut recipient_bytes = [0u8; 32];
        let addr_bytes = hex::decode(recipient.trim_start_matches("0x"))?;
        recipient_bytes[12..].copy_from_slice(&addr_bytes);
        data.extend_from_slice(&recipient_bytes);
        
        // Relayer fee (0 for self-relay)
        data.extend_from_slice(&0u64.to_le_bytes());
        
        Ok(Instruction {
            program_id: token_bridge,
            accounts: vec![
                solana_sdk::instruction::AccountMeta::new(self.solana_wallet.pubkey(), true),
                solana_sdk::instruction::AccountMeta::new(mint, false),
                // Additional accounts based on Wormhole SDK
            ],
            data,
        })
    }
    
    /// Send bridge transaction
    async fn send_bridge_transaction(&self, instructions: Vec<Instruction>) -> Result<String> {
        // If multi-bundle available, use it
        if let Some(ref mb) = self.multi_bundle {
            info!("🌉 Sending bridge tx via multi-bundle");
            // In production: mb.send_bundle_race(...)
        }
        
        // Simulated for now
        Ok(format!("bridge_tx_{}", chrono::Utc::now().timestamp()))
    }
    
    /// Poll for VAA (Verified Action Approval)
    async fn poll_for_vaa(
        transfers: Arc<RwLock<HashMap<String, BridgeTransfer>>>,
        client: Client,
        transfer_id: String,
    ) {
        for _ in 0..60 {
            // Poll every 10 seconds for up to 10 minutes
            tokio::time::sleep(Duration::from_secs(10)).await;
            
            let source_tx = {
                let t = transfers.read().await;
                t.get(&transfer_id).and_then(|t| t.source_tx.clone())
            };
            
            if let Some(tx) = source_tx {
                // Query Wormhole API for VAA
                let vaa_url = format!(
                    "{}/api/v1/vaas/1/{}",
                    wormhole::MAINNET_RPC,
                    tx
                );
                
                if let Ok(response) = client.get(&vaa_url).send().await {
                    if response.status().is_success() {
                        #[derive(Deserialize)]
                        struct VAAResponse {
                            vaa: String,
                        }
                        
                        if let Ok(vaa_resp) = response.json::<VAAResponse>().await {
                            let vaa_bytes = base64::decode(&vaa_resp.vaa).ok();
                            
                            let mut t = transfers.write().await;
                            if let Some(transfer) = t.get_mut(&transfer_id) {
                                transfer.status = BridgeStatus::VAAReceived;
                                transfer.vaa_bytes = vaa_bytes;
                                info!("🌉 VAA received for {}", transfer_id);
                            }
                            return;
                        }
                    }
                }
            }
        }
        
        // Timeout
        let mut t = transfers.write().await;
        if let Some(transfer) = t.get_mut(&transfer_id) {
            transfer.status = BridgeStatus::Failed("VAA timeout".to_string());
            warn!("🌉 VAA polling timeout for {}", transfer_id);
        }
    }
    
    /// Redeem tokens on destination chain
    pub async fn redeem_on_destination(&self, transfer_id: &str) -> Result<String> {
        let transfer = {
            let t = self.transfers.read().await;
            t.get(transfer_id).cloned()
        }.ok_or_else(|| anyhow!("Transfer not found: {}", transfer_id))?;
        
        let vaa = transfer.vaa_bytes
            .ok_or_else(|| anyhow!("VAA not yet received"))?;
        
        info!(
            "🌉 Redeeming on {} (VAA: {} bytes)",
            transfer.destination_chain.name(),
            vaa.len()
        );
        
        // In production: Send EVM transaction to destination chain
        // This requires ethers-rs or web3 integration
        
        // Simulated
        let dest_tx = format!("0x{}", hex::encode(&vaa[..32.min(vaa.len())]));
        
        // Update transfer
        {
            let mut t = self.transfers.write().await;
            if let Some(transfer) = t.get_mut(transfer_id) {
                transfer.status = BridgeStatus::Redeemed;
                transfer.destination_tx = Some(dest_tx.clone());
            }
        }
        
        // Update stats
        {
            let mut stats = self.stats.write().await;
            stats.successful_transfers += 1;
        }
        
        Ok(dest_tx)
    }
    
    /// Check for arbitrage opportunity
    pub async fn check_arbitrage_opportunity(
        &self,
        token_mint: &str,
        solana_price: f64,
    ) -> Result<Option<(DestinationChain, f64)>> {
        if !self.config.enable_arbitrage {
            return Ok(None);
        }
        
        let chains = [
            DestinationChain::Base,
            DestinationChain::Ethereum,
            DestinationChain::Arbitrum,
        ];
        
        for chain in chains {
            // Query price on destination chain
            if let Ok(dest_price) = self.get_price_on_chain(token_mint, chain).await {
                let profit_percent = (dest_price - solana_price) / solana_price * 100.0;
                
                if profit_percent >= self.config.arb_threshold_percent {
                    info!(
                        "🎯 Arbitrage opportunity: {} → {} (+{:.2}%)",
                        token_mint, chain.name(), profit_percent
                    );
                    return Ok(Some((chain, profit_percent)));
                }
            }
        }
        
        Ok(None)
    }
    
    /// Get token price on destination chain
    async fn get_price_on_chain(
        &self,
        _token_mint: &str,
        chain: DestinationChain,
    ) -> Result<f64> {
        // Query DexScreener or chain-specific DEX
        let dex_url = match chain {
            DestinationChain::Base => "https://api.dexscreener.com/latest/dex/search?q=",
            DestinationChain::Ethereum => "https://api.dexscreener.com/latest/dex/search?q=",
            _ => "https://api.dexscreener.com/latest/dex/search?q=",
        };
        
        // Simulated price
        Ok(0.001 * (1.0 + rand::random::<f64>() * 0.2))
    }
    
    /// Get transfer status
    pub async fn get_transfer(&self, transfer_id: &str) -> Option<BridgeTransfer> {
        self.transfers.read().await.get(transfer_id).cloned()
    }
    
    /// Get all active transfers
    pub async fn get_active_transfers(&self) -> Vec<BridgeTransfer> {
        self.transfers.read().await.values().cloned().collect()
    }
    
    /// Get statistics
    pub async fn get_stats(&self) -> BridgeStats {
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
    fn test_chain_ids() {
        assert_eq!(DestinationChain::Base.wormhole_id(), 30);
        assert_eq!(DestinationChain::Ethereum.wormhole_id(), 2);
    }
    
    #[test]
    fn test_default_config() {
        let config = WormholeBridgeConfig::default();
        assert!(!config.enabled);
        assert_eq!(config.default_destination, "Base");
    }
}
