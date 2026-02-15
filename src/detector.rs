//! # Token Detector Module
//! 
//! Moduł odpowiedzialny za wykrywanie nowych tokenów na Pump.fun
//! poprzez WebSocket subscription i polling RPC.

use crate::config::Config;
use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use solana_client::rpc_client::RpcClient;
use solana_sdk::pubkey::Pubkey;
use std::collections::HashSet;
use std::str::FromStr;
use std::sync::Arc;
use tokio::sync::mpsc;
use tokio::sync::RwLock;
use tokio_tungstenite::{connect_async, tungstenite::Message};
use tracing::{debug, error, info, warn};

/// Pump.fun Program ID
pub const PUMP_FUN_PROGRAM_ID: &str = "6EF8rrecthR5Dkzon8Nwu78hRvfCKubJ14M5uBEwF6P";

/// Calculate bonding curve PDA for a given mint address
/// This is the canonical implementation - all modules should use this function
/// to avoid code duplication and ensure consistency.
/// 
/// PDA derivation: seeds = ["bonding-curve", mint_pubkey]
/// Program ID: Pump.fun (6EF8rrecthR5Dkzon8Nwu78hRvfCKubJ14M5uBEwF6P)
pub fn calculate_bonding_curve_pda(mint_address: &str) -> Option<String> {
    let mint_pubkey = Pubkey::from_str(mint_address).ok()?;
    let program_id = Pubkey::from_str(PUMP_FUN_PROGRAM_ID).ok()?;
    
    let seeds = &[b"bonding-curve", mint_pubkey.as_ref()];
    let (bonding_curve, _bump) = Pubkey::find_program_address(seeds, &program_id);
    
    Some(bonding_curve.to_string())
}

/// Informacje o nowo wykrytym tokenie
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewToken {
    /// Adres mint tokena
    pub mint_address: String,
    
    /// Adres bonding curve
    pub bonding_curve_address: String,
    
    /// Nazwa tokena (jeśli dostępna)
    pub name: Option<String>,
    
    /// Symbol tokena
    pub symbol: Option<String>,
    
    /// URI metadanych
    pub metadata_uri: Option<String>,
    
    /// Twórca tokena
    pub creator: String,
    
    /// Czas wykrycia (blockTime z blockchain)
    pub detected_at: DateTime<Utc>,
    
    /// Początkowa płynność w SOL
    pub initial_liquidity_sol: f64,
    
    /// Sygnatura transakcji utworzenia
    pub creation_signature: String,
    
    // === NEW: First-Buyer Detection ===
    
    /// Ile SOL zostało wpompowane w tym tokenie (z bonding curve)
    /// Jeśli > 1 SOL, prawdopodobnie jesteśmy za późno
    pub sol_pumped_before_us: f64,
    
    /// Ile kupujących było przed nami (estymacja)
    pub buyers_before_us: u32,
}

/// Detector nowych tokenów
pub struct TokenDetector {
    /// Konfiguracja
    config: Arc<Config>,
    
    /// Klient RPC
    rpc_client: Arc<RpcClient>,
    
    /// Zbiór już widzianych tokenów (aby unikać duplikatów)
    seen_tokens: Arc<RwLock<HashSet<String>>>,
    
    /// Kanał do wysyłania wykrytych tokenów
    token_sender: mpsc::Sender<NewToken>,
}

impl TokenDetector {
    /// Tworzy nowy detektor tokenów
    pub fn new(
        config: Arc<Config>,
        rpc_client: Arc<RpcClient>,
        token_sender: mpsc::Sender<NewToken>,
    ) -> Self {
        Self {
            config,
            rpc_client,
            seen_tokens: Arc::new(RwLock::new(HashSet::new())),
            token_sender,
        }
    }
    
    /// Uruchamia detekcję tokenów (WebSocket + polling fallback)
    pub async fn start(&self) -> Result<()> {
        info!("🔍 Starting token detector...");
        
        // Uruchom WebSocket w osobnym tasku
        let ws_handle = self.start_websocket_listener();
        
        // Uruchom polling jako backup
        let polling_handle = self.start_polling_listener();
        
        // Czekaj na oba taski
        tokio::select! {
            result = ws_handle => {
                error!("WebSocket listener stopped: {:?}", result);
            }
            result = polling_handle => {
                error!("Polling listener stopped: {:?}", result);
            }
        }
        
        Ok(())
    }
    
    /// Nasłuchuje na nowe tokeny przez WebSocket
    async fn start_websocket_listener(&self) -> Result<()> {
        let ws_url = &self.config.rpc.ws_url;
        info!("🌐 Connecting to WebSocket: {}", ws_url);
        
        loop {
            match self.connect_and_subscribe().await {
                Ok(_) => {
                    warn!("WebSocket connection closed, reconnecting in 5s...");
                }
                Err(e) => {
                    error!("WebSocket error: {:?}, reconnecting in 5s...", e);
                }
            }
            tokio::time::sleep(tokio::time::Duration::from_secs(5)).await;
        }
    }
    
    /// Łączy się z WebSocket i subskrybuje logi programu Pump.fun
    async fn connect_and_subscribe(&self) -> Result<()> {
        let (ws_stream, _) = connect_async(&self.config.rpc.ws_url)
            .await
            .context("Failed to connect to WebSocket")?;
        
        let (mut write, mut read) = ws_stream.split();
        
        // Use logsSubscribe (standard RPC - works on all Solana RPC providers)
        // This subscribes to all logs that mention the Pump.fun program
        let subscribe_msg = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "logsSubscribe",
            "params": [
                {
                    "mentions": [PUMP_FUN_PROGRAM_ID]
                },
                {
                    "commitment": "processed"
                }
            ]
        });
        
        write
            .send(Message::Text(subscribe_msg.to_string()))
            .await
            .context("Failed to send subscription message")?;
        
        info!("✅ Subscribed to Pump.fun program logs");
        
        // Nasłuchuj na wiadomości
        while let Some(msg) = read.next().await {
            match msg {
                Ok(Message::Text(text)) => {
                    if let Err(e) = self.process_websocket_message(&text).await {
                        debug!("Failed to process message: {:?}", e);
                    }
                }
                Ok(Message::Ping(data)) => {
                    write.send(Message::Pong(data)).await?;
                }
                Ok(Message::Close(_)) => {
                    info!("WebSocket connection closed by server");
                    break;
                }
                Err(e) => {
                    error!("WebSocket error: {:?}", e);
                    break;
                }
                _ => {}
            }
        }
        
        Ok(())
    }
    
    /// Przetwarza wiadomość z WebSocket
    async fn process_websocket_message(&self, message: &str) -> Result<()> {
        // DEBUG: Log every 100th message to verify WS is receiving data
        static MSG_COUNT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let count = MSG_COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if count % 100 == 0 {
            info!("📡 WS received {} messages total (len={})", count, message.len());
        }
        
        let json: serde_json::Value = serde_json::from_str(message)?;
        
        // Handle logsSubscribe format: { "params": { "result": { "value": { "signature": "...", "logs": [...] } } } }
        if let Some(result) = json.get("params").and_then(|p| p.get("result")) {
            // logsSubscribe returns: result.value.signature and result.value.logs
            if let Some(value) = result.get("value") {
                let signature = value.get("signature")
                    .and_then(|s| s.as_str())
                    .unwrap_or("");
                
                let logs = value.get("logs")
                    .and_then(|l| l.as_array());
                
                if let Some(logs) = logs {
                    // Check if this is a token creation (has InitializeMint log)
                    let is_creation = logs.iter()
                        .filter_map(|l| l.as_str())
                        .any(|l| self.is_token_creation_log(l));
                    
                    if is_creation && !signature.is_empty() {
                        info!("🎯 WS CREATION DETECTED! Signature: {} (fetching details...)", signature);
                        // For logsSubscribe, we need to fetch the full transaction to get mint address
                        if let Err(e) = self.process_creation_transaction(signature).await {
                            debug!("Failed to process WS creation: {:?}", e);
                        }
                    }
                }
            }
        }
        
        Ok(())
    }
    
    // Nowa metoda do przetwarzania z gotowego JSONa (unikamy fetchowania!)
    async fn process_creation_from_json(&self, json: &serde_json::Value, signature: &str) -> Result<()> {
        // Logika wyciągania danych (skopiowana i dostosowana z process_creation_transaction)
        // Wyciągnij adresy z transakcji
        let mut mint_address = String::new();
        let mut creator = String::new();
        
        // Wyciągnij blockTime - to jest prawdziwy czas utworzenia tokena (jeśli dostępny)
        let block_time = json
            .get("result")
            .and_then(|r| r.get("blockTime"))
            .and_then(|t| t.as_i64())
            .unwrap_or_else(|| chrono::Utc::now().timestamp());
        
        // Spróbuj wyciągnąć z post_token_balances
        if let Some(meta) = json.get("result").and_then(|r| r.get("meta")) {
            if let Some(token_balances) = meta.get("postTokenBalances").and_then(|b| b.as_array()) {
                if let Some(first) = token_balances.first() {
                    if let Some(mint) = first.get("mint").and_then(|m| m.as_str()) {
                        mint_address = mint.to_string();
                    }
                }
            }
        }
        
        // Spróbuj wyciągnąć z account keys
        if let Some(tx) = json.get("result").and_then(|r| r.get("transaction")) {
             if let Some(message) = tx.get("message") {
                if let Some(account_keys) = message.get("accountKeys").and_then(|k| k.as_array()) {
                    if account_keys.len() >= 3 {
                        let get_pubkey = |v: &serde_json::Value| -> Option<String> {
                            if let Some(s) = v.as_str() {
                                Some(s.to_string())
                            } else if let Some(pk) = v.get("pubkey").and_then(|p| p.as_str()) {
                                Some(pk.to_string())
                            } else {
                                None
                            }
                        };
                        
                        if let Some(pk) = get_pubkey(&account_keys[0]) {
                            creator = pk;
                        }
                        if mint_address.is_empty() {
                            if let Some(pk) = get_pubkey(&account_keys[1]) {
                                mint_address = pk;
                            }
                        }
                    }
                }
            }
        }
        
        if mint_address.is_empty() {
            return Ok(());
        }

        // Use centralized PDA calculation (same function used by webhook.rs)
        let bonding_curve_address = match calculate_bonding_curve_pda(&mint_address) {
            Some(bc) => bc,
            None => {
                debug!("Failed to calculate bonding curve for {}", mint_address);
                return Ok(());
            }
        };

        // NEW TOKEN - Detected!
        let creation_time = DateTime::<Utc>::from_timestamp(block_time, 0)
            .unwrap_or_else(|| chrono::Utc::now());
        
        let new_token = NewToken {
            mint_address: mint_address.clone(),
            bonding_curve_address,
            name: None,
            symbol: None,
            metadata_uri: None,
            creator,
            detected_at: creation_time, // Używamy blockTime z transakcji (prawdziwy wiek)
            initial_liquidity_sol: 0.0,
            creation_signature: signature.to_string(),
            // First-buyer detection: will be populated from bonding curve data
            sol_pumped_before_us: 0.0,
            buyers_before_us: 0,
        };
        
        // Sprawdź czy już widzieliśmy ten token
        let mut seen = self.seen_tokens.write().await;
        if !seen.insert(new_token.mint_address.clone()) {
            return Ok(());
        }
        
        let now_ts = chrono::Utc::now().timestamp();
        let age_seconds = now_ts.saturating_sub(block_time);
        
        // STRICT AGE CHECK: Reject tokens older than 2 seconds AT DETECTION TIME
        // Tokens >2s old have already missed first-buyer advantage
        if age_seconds > 2 {
            debug!("Token {} rejected in detector: too old ({}s > 2s)", new_token.mint_address, age_seconds);
            return Ok(());
        }
        
        // Log info with real age based on blockTime
        info!(
            "🆕 New token detected (GEYSER): {} ({}) [Age: {}s]",
            new_token.symbol.as_deref().unwrap_or("Unknown"),
            new_token.mint_address,
            age_seconds
        );
        
        self.token_sender.send(new_token).await?;
        
        Ok(())
    }

    /* Old method kept for logic reference only, now bypassed
    async fn process_websocket_message_legacy(&self, message: &str) -> Result<()> {
       ...
    }
    */
    
    /// Sprawdza czy log wskazuje na utworzenie nowego tokena
    fn is_token_creation_log(&self, log: &str) -> bool {
        // CRITICAL FIX: Must require InitializeMint to avoid matching ATA creation (which logs "Create")
        // "Program log: Instruction: Create" appears in ATA creation (buys), so it's not enough.
        log.contains("InitializeMint")
    }
    
    /// Przetwarza transakcję utworzenia tokena
    async fn process_creation_transaction(&self, signature: &str) -> Result<()> {
        debug!("Processing creation transaction: {}", signature);
        
        // Pobierz szczegóły transakcji przez JSON-RPC bezpośrednio
        // Jest to prostsze niż użycie skomplikowanych typów SDK
        let client = reqwest::Client::new();
        let rpc_url = self.config.effective_rpc_url();
        
        let request_body = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "getTransaction",
            "params": [
                signature,
                {
                    "encoding": "jsonParsed",
                    "maxSupportedTransactionVersion": 0,
                    "commitment": "confirmed"
                }
            ]
        });
        
        let start_fetch = std::time::Instant::now();
        let response = match client.post(rpc_url)
            .json(&request_body)
            .send()
            .await
        {
            Ok(resp) => resp,
            Err(e) => {
                debug!("Failed to fetch transaction {}: {:?}", signature, e);
                return Ok(());
            }
        };
        let fetch_duration = start_fetch.elapsed();
        
        let json: serde_json::Value = match response.json().await {
            Ok(j) => j,
            Err(e) => {
                debug!("Failed to parse transaction response: {:?}", e);
                return Ok(());
            }
        };
        
        // Wyciągnij adresy z transakcji
        let mut mint_address = String::new();
        let mut creator = String::new();
        
        // Wyciągnij blockTime - to jest prawdziwy czas utworzenia tokena
        let block_time = json
            .get("result")
            .and_then(|r| r.get("blockTime"))
            .and_then(|t| t.as_i64())
            .unwrap_or_else(|| chrono::Utc::now().timestamp());
        
        let creation_time = DateTime::<Utc>::from_timestamp(block_time, 0)
            .unwrap_or_else(|| chrono::Utc::now());
        
        // Spróbuj wyciągnąć z post_token_balances
        if let Some(meta) = json.get("result").and_then(|r| r.get("meta")) {
            if let Some(token_balances) = meta.get("postTokenBalances").and_then(|b| b.as_array()) {
                if let Some(first) = token_balances.first() {
                    if let Some(mint) = first.get("mint").and_then(|m| m.as_str()) {
                        mint_address = mint.to_string();
                    }
                }
            }
        }
        
        // Spróbuj wyciągnąć z account keys
        if let Some(tx) = json.get("result").and_then(|r| r.get("transaction")) {
            if let Some(message) = tx.get("message") {
                if let Some(account_keys) = message.get("accountKeys").and_then(|k| k.as_array()) {
                    // Pump.fun: account[0] = signer/creator, account[1] = mint, account[2] = bonding curve
                    if account_keys.len() >= 3 {
                        // Account keys mogą być stringami lub obiektami z "pubkey"
                        let get_pubkey = |v: &serde_json::Value| -> Option<String> {
                            if let Some(s) = v.as_str() {
                                Some(s.to_string())
                            } else if let Some(pk) = v.get("pubkey").and_then(|p| p.as_str()) {
                                Some(pk.to_string())
                            } else {
                                None
                            }
                        };
                        
                        if let Some(pk) = get_pubkey(&account_keys[0]) {
                            creator = pk;
                        }
                        if mint_address.is_empty() {
                            if let Some(pk) = get_pubkey(&account_keys[1]) {
                                mint_address = pk;
                            }
                        }
                        // Nie wyciągamy bonding_curve z account_keys - zawsze wyliczamy przez PDA
                    }
                }
            }
        }
        
        // Jeśli nadal nie mamy mint address, pomiń
        if mint_address.is_empty() || mint_address.len() < 32 {
            debug!("Could not extract mint address from transaction {}", signature);
            return Ok(());
        }
        
        // Use centralized PDA calculation (same function used by webhook.rs)
        let bonding_curve_address = match calculate_bonding_curve_pda(&mint_address) {
            Some(bc) => bc,
            None => {
                debug!("Failed to calculate bonding curve for {}", mint_address);
                return Ok(());
            }
        };
        
        let new_token = NewToken {
            mint_address: mint_address.clone(),
            bonding_curve_address,
            name: None,
            symbol: None,
            metadata_uri: None,
            creator,
            detected_at: creation_time, // Używamy blockTime z transakcji (prawdziwy wiek)
            initial_liquidity_sol: 0.0,
            creation_signature: signature.to_string(),
            // First-buyer detection: will be populated from bonding curve data
            sol_pumped_before_us: 0.0,
            buyers_before_us: 0,
        };
        
        // Sprawdź czy już widzieliśmy ten token
        let mut seen = self.seen_tokens.write().await;
        if !seen.insert(new_token.mint_address.clone()) {
            debug!("Token already seen: {}", new_token.mint_address);
            return Ok(());
        }
        
        let now_ts = chrono::Utc::now().timestamp();
        let age_seconds = now_ts - block_time;
        
        // STRICT AGE CHECK: Reject tokens older than 5 seconds AT DETECTION TIME
        if age_seconds > 5 {
            debug!("Token {} rejected in process_creation_transaction: too old ({}s > 5s)", new_token.mint_address, age_seconds);
            return Ok(());
        }
        
        info!(
            "🆕 New token detected: {} ({}) [Age: {}s, Fetch: {:?}]",
            new_token.symbol.as_deref().unwrap_or("Unknown"),
            new_token.mint_address,
            age_seconds,
            fetch_duration
        );
        
        // Wyślij do kanału
        self.token_sender.send(new_token).await?;
        
        Ok(())
    }
    
    /// Polling fallback - sprawdza nowe tokeny przez RPC
    async fn start_polling_listener(&self) -> Result<()> {
        info!("📊 Starting polling listener as backup...");
        
        let poll_interval = tokio::time::Duration::from_secs(2);
        let mut interval = tokio::time::interval(poll_interval);
        
        loop {
            interval.tick().await;
            
            if let Err(e) = self.poll_new_tokens().await {
                debug!("Polling error: {:?}", e);
            }
        }
    }
    
    /// Pobiera nowe tokeny przez RPC polling
    async fn poll_new_tokens(&self) -> Result<()> {
        let program_id = Pubkey::from_str(PUMP_FUN_PROGRAM_ID)?;
        
        // Pobierz ostatnie sygnatury transakcji dla programu
        let signatures = self.rpc_client.get_signatures_for_address(&program_id)?;
        
        for sig_info in signatures.iter().take(5) {
            // Sprawdź czy to nowa transakcja
            {
                let seen = self.seen_tokens.read().await;
                if seen.contains(&sig_info.signature) {
                    continue;
                }
            }
            
            // Dodaj do seen żeby uniknąć duplikatów
            {
                let mut seen = self.seen_tokens.write().await;
                seen.insert(sig_info.signature.clone());
            }
            
            // Przetwórz transakcję
            if let Err(e) = self.process_creation_transaction(&sig_info.signature).await {
                debug!("Failed to process transaction {}: {:?}", sig_info.signature, e);
            }
        }
        
        Ok(())
    }
    
    /// Pobiera szczegółowe informacje o tokenie z metadanych
    pub async fn fetch_token_metadata(&self, mint_address: &str) -> Result<TokenMetadata> {
        // Pobierz metadane tokena z Metaplex lub bezpośrednio z on-chain
        let mint_pubkey = Pubkey::from_str(mint_address)?;
        
        // Placeholder - w pełnej implementacji trzeba zdekodować account data
        Ok(TokenMetadata {
            name: "Unknown".to_string(),
            symbol: "UNKNOWN".to_string(),
            uri: None,
            seller_fee_basis_points: 0,
        })
    }
    
    /// Oblicza adres bonding curve dla danego tokena
    /// DEPRECATED: Use calculate_bonding_curve_pda() public function instead
    pub fn calculate_bonding_curve_address(&self, mint_address: &str) -> Result<String> {
        calculate_bonding_curve_pda(mint_address)
            .ok_or_else(|| anyhow::anyhow!("Failed to calculate bonding curve PDA for {}", mint_address))
    }
}

/// Metadane tokena
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenMetadata {
    pub name: String,
    pub symbol: String,
    pub uri: Option<String>,
    pub seller_fee_basis_points: u16,
}

/// Dane bonding curve
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BondingCurveData {
    /// Wirtualne rezerwy SOL
    pub virtual_sol_reserves: u64,
    
    /// Wirtualne rezerwy tokenów
    pub virtual_token_reserves: u64,
    
    /// Rzeczywiste rezerwy SOL
    pub real_sol_reserves: u64,
    
    /// Rzeczywiste rezerwy tokenów
    pub real_token_reserves: u64,
    
    /// Całkowita podaż tokenów
    pub token_total_supply: u64,
    
    /// Czy bonding curve jest kompletna (gotowa do migracji na Raydium)
    pub complete: bool,
    
    /// Creator address (from bonding curve data)
    pub creator: Option<String>,
}

impl BondingCurveData {
    /// Oblicza aktualną cenę tokena w SOL
    pub fn calculate_price(&self) -> f64 {
        if self.virtual_token_reserves == 0 {
            return 0.0;
        }
        
        (self.virtual_sol_reserves as f64) / (self.virtual_token_reserves as f64)
    }
    
    /// Oblicza ilość tokenów za daną ilość SOL
    pub fn calculate_tokens_for_sol(&self, sol_amount: u64) -> u64 {
        // Bonding curve formula: tokens = (sol * token_reserves) / (sol_reserves + sol)
        let sol = sol_amount as f64;
        let token_reserves = self.virtual_token_reserves as f64;
        let sol_reserves = self.virtual_sol_reserves as f64;
        
        ((sol * token_reserves) / (sol_reserves + sol)) as u64
    }
    
    /// Oblicza progress do migracji (0-100%)
    pub fn migration_progress(&self) -> f64 {
        // Pump.fun migruje na Raydium po osiągnięciu ~85 SOL
        const MIGRATION_THRESHOLD_SOL: f64 = 85.0;
        let sol_in_lamports = 1_000_000_000.0;
        
        let current_sol = self.real_sol_reserves as f64 / sol_in_lamports;
        (current_sol / MIGRATION_THRESHOLD_SOL * 100.0).min(100.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_bonding_curve_price_calculation() {
        let curve = BondingCurveData {
            virtual_sol_reserves: 30_000_000_000, // 30 SOL
            virtual_token_reserves: 1_000_000_000_000, // 1T tokens
            real_sol_reserves: 0,
            real_token_reserves: 1_000_000_000_000,
            token_total_supply: 1_000_000_000_000,
            complete: false,
            creator: None,
        };
        
        let price = curve.calculate_price();
        assert!(price > 0.0);
    }
    
    #[test]
    fn test_migration_progress() {
        let curve = BondingCurveData {
            virtual_sol_reserves: 30_000_000_000,
            virtual_token_reserves: 1_000_000_000_000,
            real_sol_reserves: 42_500_000_000, // 42.5 SOL = 50%
            real_token_reserves: 500_000_000_000,
            token_total_supply: 1_000_000_000_000,
            complete: false,
            creator: None,
        };
        
        let progress = curve.migration_progress();
        assert!((progress - 50.0).abs() < 1.0);
    }
}
