//! # Helius Yellowstone gRPC Detector
//! 
//! Ultra-fast token detection using Helius Yellowstone gRPC streaming.
//! Provides real-time (<30ms) detection vs 100-300ms with WebSocket.
//! 
//! Subscriptions:
//! - Program logs for Pump.fun (InitializeMint events)
//! - Account updates for bonding curves (price monitoring)

use crate::config::Config;
use crate::detector::{calculate_bonding_curve_pda, NewToken, PUMP_FUN_PROGRAM_ID};
use anyhow::{anyhow, Context, Result};
use chrono::{DateTime, Utc};
use futures_util::StreamExt;
use solana_sdk::pubkey::Pubkey;
use std::collections::{HashMap, HashSet};
use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, RwLock};
use tonic::transport::{Channel, ClientTlsConfig, Endpoint};
use tracing::{debug, error, info, warn};
use yellowstone_grpc_client::GeyserGrpcClient;
use yellowstone_grpc_proto::geyser::{
    subscribe_request_filter_accounts_filter::Filter as AccountFilter,
    subscribe_request_filter_accounts_filter_memcmp::Data as MemcmpData,
    subscribe_update::UpdateOneof,
    CommitmentLevel, SubscribeRequest, SubscribeRequestAccountsDataSlice,
    SubscribeRequestFilterAccounts, SubscribeRequestFilterAccountsFilter,
    SubscribeRequestFilterAccountsFilterMemcmp, SubscribeRequestFilterSlots,
    SubscribeRequestFilterTransactions,
};

/// Helius gRPC endpoints
pub const HELIUS_GRPC_MAINNET: &str = "https://mainnet.helius-rpc.com";
pub const HELIUS_GRPC_DEVNET: &str = "https://devnet.helius-rpc.com";

/// GeyserDetector - Ultra-fast detection using Yellowstone gRPC
pub struct GeyserDetector {
    /// Configuration
    config: Arc<Config>,
    
    /// gRPC endpoint URL
    grpc_url: String,
    
    /// Helius API key
    api_key: String,
    
    /// Seen tokens (for deduplication)
    seen_tokens: Arc<RwLock<HashSet<String>>>,
    
    /// Channel to send detected tokens
    token_sender: mpsc::Sender<NewToken>,
    
    /// Max token age at detection (seconds)
    max_detection_age: u64,
}

impl GeyserDetector {
    /// Creates a new Geyser Detector
    pub fn new(
        config: Arc<Config>,
        token_sender: mpsc::Sender<NewToken>,
    ) -> Result<Self> {
        let api_key = config.rpc.helius_api_key.clone()
            .ok_or_else(|| anyhow!("HELIUS_API_KEY not configured"))?;
        
        let grpc_url = config.rpc.grpc_url.clone()
            .unwrap_or_else(|| format!("{}/?api-key={}", HELIUS_GRPC_MAINNET, api_key));
        
        Ok(Self {
            config,
            grpc_url,
            api_key,
            seen_tokens: Arc::new(RwLock::new(HashSet::new())),
            token_sender,
            max_detection_age: 10, // 3 seconds max
        })
    }
    
    /// Start the gRPC subscription
    pub async fn start(&self) -> Result<()> {
        info!("🚀 Starting Helius Yellowstone gRPC detector...");
        
        loop {
            match self.connect_and_subscribe().await {
                Ok(_) => {
                    warn!("gRPC connection closed, reconnecting in 2s...");
                }
                Err(e) => {
                    error!("gRPC error: {:?}, reconnecting in 5s...", e);
                    tokio::time::sleep(Duration::from_secs(5)).await;
                }
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    }
    
    /// Connect to Helius gRPC and subscribe to Pump.fun events
    async fn connect_and_subscribe(&self) -> Result<()> {
        info!("📡 Connecting to gRPC: {}", self.grpc_url);
        
        // Build gRPC client
        let mut client = GeyserGrpcClient::build_from_shared(self.grpc_url.clone())?
            .x_token(Some(self.api_key.clone()))?
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(60))
            .connect()
            .await?;
        
        info!("✅ Connected to Helius gRPC");
        
        // Build subscription request
        let mut transactions_filter: HashMap<String, SubscribeRequestFilterTransactions> = HashMap::new();
        
        // Filter for Pump.fun program transactions
        transactions_filter.insert(
            "pump_fun".to_string(),
            SubscribeRequestFilterTransactions {
                vote: Some(false),
                failed: Some(false),
                signature: None,
                account_include: vec![PUMP_FUN_PROGRAM_ID.to_string()],
                account_exclude: vec![],
                account_required: vec![],
            },
        );
        
        // Slots subscription (for timing)
        let mut slots: HashMap<String, SubscribeRequestFilterSlots> = HashMap::new();
        slots.insert(
            "slots".to_string(),
            SubscribeRequestFilterSlots {
                filter_by_commitment: Some(true),
            },
        );
        
        let request = SubscribeRequest {
            slots,
            accounts: HashMap::new(),
            transactions: transactions_filter,
            transactions_status: HashMap::new(),
            blocks: HashMap::new(),
            blocks_meta: HashMap::new(),
            entry: HashMap::new(),
            commitment: Some(CommitmentLevel::Processed as i32),
            accounts_data_slice: vec![],
            ping: None,
        };
        
        info!("📡 Subscribing to Pump.fun transactions...");
        
        let (mut subscribe_tx, mut stream) = client.subscribe_with_request(Some(request)).await?;
        
        info!("✅ Subscription active, listening for new tokens...");
        
        // Process stream
        while let Some(message) = stream.next().await {
            match message {
                Ok(msg) => {
                    if let Some(update) = msg.update_oneof {
                        match update {
                            UpdateOneof::Transaction(tx_update) => {
                                if let Err(e) = self.process_transaction(tx_update).await {
                                    debug!("Failed to process transaction: {:?}", e);
                                }
                            }
                            UpdateOneof::Slot(slot_update) => {
                                debug!("Slot: {} (commitment: {:?})", 
                                    slot_update.slot, slot_update.status);
                            }
                            _ => {}
                        }
                    }
                }
                Err(e) => {
                    error!("gRPC stream error: {:?}", e);
                    return Err(e.into());
                }
            }
        }
        
        Ok(())
    }
    
    /// Process a transaction from the stream
    async fn process_transaction(
        &self,
        tx_update: yellowstone_grpc_proto::geyser::SubscribeUpdateTransaction,
    ) -> Result<()> {
        let tx = tx_update.transaction
            .ok_or_else(|| anyhow!("No transaction in update"))?;
        
        let transaction = tx.transaction
            .ok_or_else(|| anyhow!("No inner transaction"))?;
        
        let meta = tx.meta
            .ok_or_else(|| anyhow!("No transaction meta"))?;
        
        // Skip failed transactions
        if meta.err.is_some() {
            return Ok(());
        }
        
        // Check logs for InitializeMint (token creation)
        let is_creation = meta.log_messages.iter()
            .any(|log| log.contains("InitializeMint"));
        
        if !is_creation {
            return Ok(());
        }
        
        // Extract signature
        let signature = tx.signature.iter()
            .map(|b| format!("{:02x}", b))
            .collect::<String>();
        
        debug!("🎯 gRPC: Token creation detected! Signature: {}", signature);
        
        // Extract accounts from transaction
        let message = transaction.message
            .ok_or_else(|| anyhow!("No message in transaction"))?;
        
        let account_keys: Vec<String> = message.account_keys.iter()
            .map(|k| bs58::encode(k).into_string())
            .collect();
        
        if account_keys.len() < 3 {
            return Ok(());
        }
        
        // Pump.fun layout: [0]=creator, [1]=mint, [2]=bonding_curve
        let creator = account_keys.get(0).cloned().unwrap_or_default();
        let mint_address = account_keys.get(1).cloned().unwrap_or_default();
        
        // Validate mint address
        if mint_address.is_empty() || mint_address.len() < 32 {
            return Ok(());
        }
        
        // Check if already seen
        {
            let mut seen = self.seen_tokens.write().await;
            if !seen.insert(mint_address.clone()) {
                return Ok(()); // Already processed
            }
        }
        
        // Calculate bonding curve PDA
        let bonding_curve_address = calculate_bonding_curve_pda(&mint_address)
            .ok_or_else(|| anyhow!("Failed to calculate bonding curve"))?;
        
        // Get block time
        let block_time = meta.compute_units_consumed.map(|_| tx_update.slot as i64)
            .unwrap_or_else(|| Utc::now().timestamp());
        
        let creation_time = DateTime::<Utc>::from_timestamp(block_time, 0)
            .unwrap_or_else(|| Utc::now());
        
        // Check age
        let age_seconds = (Utc::now() - creation_time).num_seconds();
        if age_seconds > self.max_detection_age as i64 {
            debug!("Token {} too old: {}s > {}s", mint_address, age_seconds, self.max_detection_age);
            return Ok(());
        }
        
        let new_token = NewToken {
            mint_address: mint_address.clone(),
            bonding_curve_address,
            name: None,
            symbol: None,
            metadata_uri: None,
            creator,
            detected_at: creation_time,
            initial_liquidity_sol: 0.0,
            creation_signature: signature,
            sol_pumped_before_us: 0.0,
            buyers_before_us: 0,
        };
        
        info!(
            "🆕 gRPC DETECTED: {} [Age: {}s, Slot: {}]",
            mint_address, age_seconds, tx_update.slot
        );
        
        // Send to processing channel
        if let Err(e) = self.token_sender.send(new_token).await {
            error!("Failed to send detected token: {:?}", e);
        }
        
        Ok(())
    }
}

/// Account subscription for price monitoring
pub struct GeyserMonitor {
    /// gRPC endpoint URL
    grpc_url: String,
    
    /// Helius API key
    api_key: String,
    
    /// Monitored bonding curves (mint -> bonding_curve_address)
    monitored: Arc<RwLock<HashMap<String, String>>>,
    
    /// Price update callback
    price_callback: Arc<dyn Fn(String, f64) + Send + Sync>,
}

impl GeyserMonitor {
    /// Create a new Geyser Monitor for price tracking
    pub fn new<F>(
        grpc_url: String,
        api_key: String,
        price_callback: F,
    ) -> Self 
    where
        F: Fn(String, f64) + Send + Sync + 'static,
    {
        Self {
            grpc_url,
            api_key,
            monitored: Arc::new(RwLock::new(HashMap::new())),
            price_callback: Arc::new(price_callback),
        }
    }
    
    /// Add a position to monitor
    pub async fn add_position(&self, mint_address: &str, bonding_curve_address: &str) {
        let mut monitored = self.monitored.write().await;
        monitored.insert(mint_address.to_string(), bonding_curve_address.to_string());
        info!("📊 gRPC Monitor: Added {} -> {}", mint_address, bonding_curve_address);
    }
    
    /// Remove a position from monitoring
    pub async fn remove_position(&self, mint_address: &str) {
        let mut monitored = self.monitored.write().await;
        monitored.remove(mint_address);
    }
    
    /// Start monitoring (subscribes to account updates)
    pub async fn start(&self) -> Result<()> {
        info!("📊 Starting gRPC price monitor...");
        
        loop {
            let monitored = self.monitored.read().await;
            if monitored.is_empty() {
                drop(monitored);
                tokio::time::sleep(Duration::from_secs(1)).await;
                continue;
            }
            
            let bonding_curves: Vec<String> = monitored.values().cloned().collect();
            drop(monitored);
            
            match self.subscribe_to_accounts(&bonding_curves).await {
                Ok(_) => {
                    warn!("gRPC monitor connection closed, reconnecting...");
                }
                Err(e) => {
                    error!("gRPC monitor error: {:?}", e);
                }
            }
            
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    }
    
    /// Subscribe to bonding curve account updates
    async fn subscribe_to_accounts(&self, accounts: &[String]) -> Result<()> {
        let mut client = GeyserGrpcClient::build_from_shared(self.grpc_url.clone())?
            .x_token(Some(self.api_key.clone()))?
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(60))
            .connect()
            .await?;
        
        // Build account filters
        let mut accounts_filter: HashMap<String, SubscribeRequestFilterAccounts> = HashMap::new();
        
        accounts_filter.insert(
            "bonding_curves".to_string(),
            SubscribeRequestFilterAccounts {
                account: accounts.to_vec(),
                owner: vec![PUMP_FUN_PROGRAM_ID.to_string()],
                filters: vec![],
            },
        );
        
        let request = SubscribeRequest {
            accounts: accounts_filter,
            slots: HashMap::new(),
            transactions: HashMap::new(),
            transactions_status: HashMap::new(),
            blocks: HashMap::new(),
            blocks_meta: HashMap::new(),
            entry: HashMap::new(),
            commitment: Some(CommitmentLevel::Processed as i32),
            accounts_data_slice: vec![
                // Only fetch the price-relevant bytes (offset 8-24)
                SubscribeRequestAccountsDataSlice {
                    offset: 8,
                    length: 16,
                },
            ],
            ping: None,
        };
        
        let (_, mut stream) = client.subscribe_with_request(Some(request)).await?;
        
        while let Some(message) = stream.next().await {
            match message {
                Ok(msg) => {
                    if let Some(UpdateOneof::Account(account_update)) = msg.update_oneof {
                        if let Some(account) = account_update.account {
                            let pubkey = bs58::encode(&account.pubkey).into_string();
                            
                            // Parse virtual_token and virtual_sol from data slice
                            if account.data.len() >= 16 {
                                let virtual_token = u64::from_le_bytes(
                                    account.data[0..8].try_into().unwrap_or([0; 8])
                                );
                                let virtual_sol = u64::from_le_bytes(
                                    account.data[8..16].try_into().unwrap_or([0; 8])
                                );
                                
                                if virtual_token > 0 && virtual_sol > 0 {
                                    let price = virtual_sol as f64 / virtual_token as f64;
                                    
                                    // Find mint address for this bonding curve
                                    let monitored = self.monitored.read().await;
                                    for (mint, bc) in monitored.iter() {
                                        if bc == &pubkey {
                                            (self.price_callback)(mint.clone(), price);
                                            break;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                Err(e) => {
                    error!("gRPC account stream error: {:?}", e);
                    return Err(e.into());
                }
            }
        }
        
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_grpc_urls() {
        assert!(HELIUS_GRPC_MAINNET.starts_with("https://"));
        assert!(HELIUS_GRPC_DEVNET.starts_with("https://"));
    }
}
