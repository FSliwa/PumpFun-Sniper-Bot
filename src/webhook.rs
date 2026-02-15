//! # Webhook Receiver Module
//! 
//! HTTP endpoint do odbierania webhooków z Helius.
//! Znacznie niższa latencja niż WebSocket (1-3s vs 10-15s).

use crate::detector::{NewToken, calculate_bonding_curve_pda, PUMP_FUN_PROGRAM_ID};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use solana_sdk::pubkey::Pubkey;
use std::collections::HashSet;
use std::net::SocketAddr;
use std::str::FromStr;
use std::sync::Arc;
use tokio::sync::{mpsc, RwLock};
use tracing::{debug, error, info, warn};
use warp::Filter;

/// Konfiguracja webhook receivera
pub struct WebhookConfig {
    pub port: u16,
    pub path: String,
}

impl Default for WebhookConfig {
    fn default() -> Self {
        Self {
            port: 8080,
            path: "/webhook".to_string(),
        }
    }
}

/// Helius Raw Transaction Webhook payload
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct HeliusWebhookPayload {
    #[serde(rename = "type")]
    pub event_type: Option<String>,
    pub timestamp: Option<String>,
    #[serde(default)]
    pub events: Vec<HeliusTransaction>,
    // Sometimes Helius sends single transaction directly
    #[serde(flatten)]
    pub single_tx: Option<HeliusTransaction>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct HeliusTransaction {
    pub signature: Option<String>,
    #[serde(rename = "blockTime")]
    pub block_time: Option<i64>,
    pub slot: Option<u64>,
    pub meta: Option<TransactionMeta>,
    pub transaction: Option<TransactionData>,
    // For raw transaction webhooks
    #[serde(rename = "accountKeys")]
    pub account_keys: Option<Vec<AccountKey>>,
    #[serde(rename = "logMessages")]
    pub log_messages: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct TransactionMeta {
    #[serde(rename = "postTokenBalances")]
    pub post_token_balances: Option<Vec<TokenBalance>>,
    #[serde(rename = "logMessages")]
    pub log_messages: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct TransactionData {
    pub message: Option<TransactionMessage>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct TransactionMessage {
    #[serde(rename = "accountKeys")]
    pub account_keys: Option<Vec<AccountKey>>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(untagged)]
pub enum AccountKey {
    Simple(String),
    Complex { pubkey: String },
}

impl AccountKey {
    pub fn as_str(&self) -> &str {
        match self {
            AccountKey::Simple(s) => s,
            AccountKey::Complex { pubkey } => pubkey,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct TokenBalance {
    pub mint: Option<String>,
}

/// Webhook receiver server
pub struct WebhookReceiver {
    config: WebhookConfig,
    token_sender: mpsc::Sender<NewToken>,
    seen_tokens: Arc<RwLock<HashSet<String>>>,
}

impl WebhookReceiver {
    pub fn new(token_sender: mpsc::Sender<NewToken>) -> Self {
        Self {
            config: WebhookConfig::default(),
            token_sender,
            seen_tokens: Arc::new(RwLock::new(HashSet::new())),
        }
    }

    pub fn with_port(mut self, port: u16) -> Self {
        self.config.port = port;
        self
    }

    /// Uruchamia HTTP server do odbierania webhooków
    pub async fn start(self) -> anyhow::Result<()> {
        let token_sender = Arc::new(self.token_sender);
        let seen_tokens = self.seen_tokens.clone();
        let sender_filter = warp::any().map(move || Arc::clone(&token_sender));
        let seen_filter = warp::any().map(move || Arc::clone(&seen_tokens));

        // Health check endpoint
        let health = warp::path("health")
            .and(warp::get())
            .map(|| warp::reply::json(&serde_json::json!({"status": "ok"})));

        // Webhook endpoint
        let webhook = warp::path("webhook")
            .and(warp::post())
            .and(warp::body::json())
            .and(sender_filter)
            .and(seen_filter)
            .and_then(handle_webhook);

        let routes = health.or(webhook);

        let addr: SocketAddr = ([0, 0, 0, 0], self.config.port).into();
        info!("🌐 Webhook receiver starting on http://0.0.0.0:{}", self.config.port);

        warp::serve(routes).run(addr).await;

        Ok(())
    }
}

/// Handler dla webhooków z Helius
async fn handle_webhook(
    payload: serde_json::Value,
    token_sender: Arc<mpsc::Sender<NewToken>>,
    seen_tokens: Arc<RwLock<HashSet<String>>>,
) -> Result<impl warp::Reply, warp::Rejection> {
    let received_at = std::time::Instant::now();
    debug!("📩 Webhook received: {} bytes", payload.to_string().len());

    // Parse events - Helius może wysłać pojedynczą tx lub array
    let transactions: Vec<serde_json::Value> = if let Some(arr) = payload.as_array() {
        arr.clone()
    } else if payload.get("type").is_some() || payload.get("signature").is_some() {
        vec![payload.clone()]
    } else if let Some(events) = payload.get("events").and_then(|e| e.as_array()) {
        events.clone()
    } else {
        vec![payload.clone()]
    };

    let mut processed = 0;
    let mut duplicates = 0;

    for tx_json in transactions {
        // Check if it's a token creation
        if let Some(token) = extract_new_token(&tx_json) {
            // AGE CHECK FIRST: Calculate real age from blockTime OR timestamp
            let block_time = tx_json.get("blockTime")
                .or_else(|| tx_json.get("timestamp"))
                .and_then(|t| t.as_i64())
                .unwrap_or(0);
            
            // CRITICAL FIX: Reject tokens with missing timestamp completely
            // If block_time is 0, it means webhook doesn't have creation time
            // This is often a re-notification for OLD tokens that just got activity
            if block_time == 0 {
                warn!("❌ WEBHOOK REJECTED: Missing timestamp/blockTime for token {}! (Often indicates OLD token with new activity). Payload keys: {:?}", 
                    token.mint_address, tx_json.as_object().map(|o| o.keys().collect::<Vec<_>>()));
                continue; // SKIP this token entirely
            }

            let now = Utc::now().timestamp();
            
            // Sanity check: blockTime should not be in the future
            if block_time > now + 60 { // Allow 60s clock skew
                warn!("❌ WEBHOOK REJECTED: blockTime is in the future! {} > {} (token: {}). Possible year/clock drift or corrupted data.", 
                    block_time, now, token.mint_address);
                continue; // SKIP invalid future timestamps
            }

            let age_seconds = now.saturating_sub(block_time);
            
            // Reject tokens older than 5 seconds BEFORE deduplication
            // This catches both legitimately old tokens AND timestamp anomalies
            if age_seconds >= 5 {
                debug!("⏰ WEBHOOK rejected old token: {} (age: {}s >= 5s) [Now: {}, Block: {}]", 
                    token.mint_address, age_seconds, now, block_time);
                continue;
            }
            
            // DEDUPLICATION & INSERT (Atomic Check)
            {
                let mut seen = seen_tokens.write().await;
                if !seen.insert(token.mint_address.clone()) {
                    duplicates += 1;
                    debug!("🔄 Duplicate token ignored: {}", token.mint_address);
                    continue;
                }
            }
            
            let processing_ms = received_at.elapsed().as_millis();
            
            info!(
                "🆕 WEBHOOK: New token detected! {} [Age: {}s, Processing: {}ms]",
                token.mint_address, age_seconds, processing_ms
            );

            if let Err(e) = token_sender.send(token).await {
                error!("Failed to send token to pipeline: {:?}", e);
            } else {
                processed += 1;
            }
        }
    }

    if processed > 0 || duplicates > 0 {
        info!("✅ Webhook processed: {} new, {} duplicates", processed, duplicates);
    }

    Ok(warp::reply::json(&serde_json::json!({
        "status": "ok",
        "processed": processed,
        "duplicates": duplicates
    })))
}

/// Wyciąga NewToken z JSON transakcji (jeśli to token creation)
fn extract_new_token(json: &serde_json::Value) -> Option<NewToken> {
    // Check logs for creation signature
    let logs = json
        .get("meta")
        .and_then(|m| m.get("logMessages"))
        .or_else(|| json.get("logMessages"))
        .and_then(|l| l.as_array())?;

    // Debug: log what instructions we see
    let log_preview: Vec<String> = logs.iter()
        .filter_map(|l| l.as_str())
        .filter(|s| s.contains("Instruction:") || s.contains("Initialize") || s.contains("Create"))
        .take(3)
        .map(|s| s.to_string())
        .collect();
    
    if !log_preview.is_empty() {
        debug!("🔍 Transaction logs preview: {:?}", log_preview);
    }

    // Check for ACTUAL token creation in one pass
    // InitializeMint = new SPL token being minted
    // Instruction: Create = Pump.fun creation instruction
    let mut has_initialize_mint = false;
    let mut has_create_instruction = false;

    for log in logs {
        if let Some(log_str) = log.as_str() {
            if log_str.contains("InitializeMint") {
                has_initialize_mint = true;
            }
            if log_str.contains("Program log: Instruction: Create") {
                has_create_instruction = true;
            }
            // Optimization: Break early if both found
            if has_initialize_mint && has_create_instruction {
                break;
            }
        }
    }

    // CRITICAL FIX: To avoid False Positives from ATA Creation (which logs "Instruction: Create"),
    // we MUST require "InitializeMint". "Instruction: Create" alone is ambiguous and matches Buy actions.
    let is_creation = has_initialize_mint; 

    if !is_creation {
        return None;
    }

    // Extract mint address
    let mut mint_address = String::new();
    let mut creator = String::new();

    // From postTokenBalances
    if let Some(balances) = json
        .get("meta")
        .and_then(|m| m.get("postTokenBalances"))
        .and_then(|b| b.as_array())
    {
        if let Some(first) = balances.first() {
            if let Some(mint) = first.get("mint").and_then(|m| m.as_str()) {
                mint_address = mint.to_string();
            }
        }
    }

    // From accountKeys
    let account_keys = json
        .get("transaction")
        .and_then(|t| t.get("message"))
        .and_then(|m| m.get("accountKeys"))
        .or_else(|| json.get("accountKeys"))
        .and_then(|k| k.as_array());

    if let Some(keys) = account_keys {
        if keys.len() >= 2 {
            // First key is usually creator/signer
            if let Some(key) = get_pubkey_from_value(&keys[0]) {
                creator = key;
            }
            // If we don't have mint from balances, try second key
            if mint_address.is_empty() {
                if let Some(key) = get_pubkey_from_value(&keys[1]) {
                    mint_address = key;
                }
            }
        }
    }

    if mint_address.is_empty() || mint_address.len() < 32 {
        return None;
    }

    // Get blockTime for accurate age calculation
    let block_time = json
        .get("blockTime")
        .and_then(|t| t.as_i64())
        .unwrap_or_else(|| {
            warn!("⚠️ Missing blockTime in webhook payload! Using current time as fallback.");
            Utc::now().timestamp()
        });

    let creation_time = DateTime::<Utc>::from_timestamp(block_time, 0)
        .unwrap_or_else(|| Utc::now());

    let signature = json
        .get("signature")
        .and_then(|s| s.as_str())
        .unwrap_or("webhook_unknown")
        .to_string();

    // Calculate bonding curve address using centralized PDA derivation from detector.rs
    let bonding_curve_address = match calculate_bonding_curve_pda(&mint_address) {
        Some(bc) => bc,
        None => {
            debug!("Failed to calculate bonding curve for {}", mint_address);
            return None;
        }
    };

    Some(NewToken {
        mint_address,
        bonding_curve_address,
        name: None,
        symbol: None,
        metadata_uri: None,
        creator,
        detected_at: creation_time,
        initial_liquidity_sol: 0.0,
        creation_signature: signature,
        // First-buyer detection: will be populated from bonding curve data
        sol_pumped_before_us: 0.0,
        buyers_before_us: 0,
    })
}

fn get_pubkey_from_value(value: &serde_json::Value) -> Option<String> {
    if let Some(s) = value.as_str() {
        Some(s.to_string())
    } else if let Some(pk) = value.get("pubkey").and_then(|p| p.as_str()) {
        Some(pk.to_string())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_creation() {
        let json = serde_json::json!({
            "signature": "test_sig",
            "blockTime": 1706400000,
            "meta": {
                "logMessages": [
                    "Program log: Instruction: Create"
                ],
                "postTokenBalances": [
                    { "mint": "TestMint123456789012345678901234567890" }
                ]
            },
            "transaction": {
                "message": {
                    "accountKeys": [
                        "Creator123",
                        "Mint123"
                    ]
                }
            }
        });

        let token = extract_new_token(&json);
        assert!(token.is_some());
        let t = token.unwrap();
        assert_eq!(t.mint_address, "TestMint123456789012345678901234567890");
    }
}
