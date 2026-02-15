//! # Price Monitor Module
//! 
//! Moduł odpowiedzialny za monitorowanie cen tokenów i triggowanie exit signals.
//! Obsługuje trailing stop loss, dynamiczne TP/SL i alerting.

use yellowstone_grpc_client::GeyserGrpcClient;
use yellowstone_grpc_proto::geyser::SubscribeRequest;
use tonic::transport::Channel;
use crate::config::Config;
use crate::database::Database;
use crate::dexscreener::DexScreenerClient; // NEW: DexScreener Integration
use crate::detector::BondingCurveData;
use crate::ml_predictor::MLPredictor; // NEW: ML Integration
use crate::trader::{Position, PositionStatus, Trader};
use anyhow::{Context, Result};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use solana_client::rpc_client::RpcClient;
use solana_sdk::pubkey::Pubkey;
use std::collections::HashMap;
use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, RwLock, Mutex};
use tracing::{debug, error, info, warn};

/// Event monitora cen
#[derive(Debug, Clone)]
pub enum MonitorEvent {
    /// Cena zaktualizowana
    PriceUpdated {
        mint_address: String,
        old_price: f64,
        new_price: f64,
        pnl_percent: f64,
    },
    /// Osiągnięto Take Profit
    TakeProfitReached {
        position: Position,
    },
    /// Osiągnięto Stop Loss
    StopLossReached {
        position: Position,
    },
    /// Position timeout reached (TP/SL not hit within time limit)
    TimeoutReached {
        position: Position,
        minutes_held: i64,
    },
    /// Trailing Stop Loss triggered
    TrailingStopTriggered {
        position: Position,
        highest_price: f64,
    },
    /// Bonding curve completed (migration to Raydium)
    MigrationDetected {
        mint_address: String,
    },
    /// Partial Take Profit executed (50% sold at +100%)
    PartialTakeProfitExecuted {
        position: Position,
        sold_percent: f64,
        pnl_percent: f64,
    },
    /// Token stagnated (no growth for 30s)
    StagnationExit {
        position: Position,
        seconds_stagnant: i64,
    },
    /// Błąd monitoringu
    Error {
        mint_address: String,
        message: String,
    },
}

/// Dane monitoringu dla pojedynczego tokena
#[derive(Debug, Clone)]
pub struct MonitoredToken {
    /// Adres tokena
    pub mint_address: String,
    
    /// Adres bonding curve
    pub bonding_curve_address: String,
    
    /// Ostatnia znana cena
    pub last_price: f64,
    
    /// Najwyższa cena (do trailing stop)
    pub highest_price: f64,
    
    /// Najniższa cena
    pub lowest_price: f64,
    
    /// Historia cen (ostatnie N próbek)
    pub price_history: Vec<PricePoint>,
    
    /// Czy aktywny trailing stop
    pub trailing_stop_active: bool,
    
    /// Trailing stop offset (% od najwyższej ceny)
    pub trailing_stop_offset: f64,
    
    // === NEW: Multi-Level Exit Strategy Fields (2026 Trends) ===
    
    /// Multi-level TP tracking: (threshold_percent, sold)
    /// Level 1: +50% = sell 40%
    /// Level 2: +100% = sell 30% 
    /// Level 3: +200% = sell 20%
    /// Level 4: rest via trailing
    pub tp_levels_executed: [bool; 3],
    
    /// Pozostały % pozycji do sprzedania (100 = pełna)
    pub remaining_position_percent: f64,
    
    /// Ostatnia zmiana ceny timestamp (do time-based exit)
    pub last_price_change_at: chrono::DateTime<chrono::Utc>,
    
    /// Cena przy ostatniej znaczącej zmianie (>1%)
    pub last_significant_price: f64,
    
    // === NEW: Dev Dump Detection Fields ===
    
    /// SOL pumped at entry (to detect dev dumps)
    pub entry_sol_pumped: f64,
    
    /// Czy wykryto dev dump
    pub dev_dump_detected: bool,
    
    // === NEW V5.0: Dev Balance Monitor Fields ===
    
    /// Dev/creator address for this token
    pub creator_address: String,
    
    /// Dev's initial token balance at our entry (for dump detection)
    pub dev_initial_balance: u64,
    
    /// Last checked dev balance
    pub dev_last_balance: u64,
    
    /// Dev dump monitor active
    pub dev_monitor_active: bool,
}

/// Punkt cenowy
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PricePoint {
    pub timestamp: chrono::DateTime<chrono::Utc>,
    pub price: f64,
    pub volume_sol: Option<f64>,
}

/// Monitor cen
pub struct PriceMonitor {
    /// Konfiguracja
    config: Arc<Config>,
    
    /// Baza danych
    database: Arc<Database>,

    /// Klient RPC
    rpc_client: Arc<RpcClient>,
    
    /// Trader do wykonywania sprzedaży
    trader: Arc<Trader>,
    
    /// ML Predictor (V5.1: Adaptive Learning)
    ml_predictor: Option<Arc<MLPredictor>>,
    
    /// Monitorowane tokeny
    monitored_tokens: Arc<RwLock<HashMap<String, MonitoredToken>>>,
    
    /// Kanał do wysyłania eventów
    event_sender: mpsc::Sender<MonitorEvent>,
    
    /// Interwał sprawdzania cen (ms)
    check_interval_ms: u64,
    
    /// Czy włączony trailing stop
    enable_trailing_stop: bool,
}

impl PriceMonitor {
    /// Tworzy nowy monitor cen
    pub fn new(
        config: Arc<Config>,
        database: Arc<Database>,
        rpc_client: Arc<RpcClient>,
        trader: Arc<Trader>,
        event_sender: mpsc::Sender<MonitorEvent>,
        ml_predictor: Option<Arc<MLPredictor>>,
    ) -> Self {
        Self {
            config,
            database,
            rpc_client,
            trader,
            ml_predictor,
            monitored_tokens: Arc::new(RwLock::new(HashMap::new())),
            event_sender,
            check_interval_ms: 500, // 0.5 sekundy (dla szybkiego RPC Helius)
            enable_trailing_stop: true,
        }
    }
    
    /// Dodaje pozycję do monitorowania
    pub async fn add_position(&self, position: &Position) -> Result<()> {
        let bonding_curve_address = self.calculate_bonding_curve_address(&position.mint_address)?;
        
        // Get entry SOL pumped for dev dump detection
        let entry_sol_pumped = match self.get_bonding_curve_data(&bonding_curve_address).await {
            Ok(data) => {
                let sol = data.real_sol_reserves as f64 / 1_000_000_000.0;
                info!("📊 Entry SOL pumped for {}: {:.4} SOL", position.mint_address, sol);
                sol
            },
            Err(e) => {
                warn!("⚠️ Could not get entry SOL for dev dump detection: {}", e);
                0.0
            }
        };
        
        // === V5.0: Get dev initial token balance for dump monitoring ===
        let creator = position.creator.clone();
        let dev_initial_balance = if !creator.is_empty() {
            match self.get_token_balance(&creator, &position.mint_address).await {
                Ok(balance) => {
                    info!("📊 Dev initial balance for {}: {} tokens", &position.mint_address[..8], balance);
                    balance
                },
                Err(e) => {
                    warn!("⚠️ Could not get dev balance: {}", e);
                    0
                }
            }
        } else {
            0
        };
        
        let now = chrono::Utc::now();
        let monitored = MonitoredToken {
            mint_address: position.mint_address.clone(),
            bonding_curve_address,
            last_price: position.entry_price,
            highest_price: position.entry_price,
            lowest_price: position.entry_price,
            price_history: vec![PricePoint {
                timestamp: now,
                price: position.entry_price,
                volume_sol: None,
            }],
            trailing_stop_active: false,
            trailing_stop_offset: 15.0, // 15% trailing stop (more aggressive V5.0)
            // NEW: Multi-Level Exit Strategy (2026)
            tp_levels_executed: [false, false, false],
            remaining_position_percent: 100.0,
            last_price_change_at: now,
            last_significant_price: position.entry_price,
            // NEW: Dev Dump Detection
            entry_sol_pumped,
            dev_dump_detected: false,
            // NEW V5.0: Dev Balance Monitor
            creator_address: creator.clone(),
            dev_initial_balance,
            dev_last_balance: dev_initial_balance,
            dev_monitor_active: dev_initial_balance > 0,
        };
        
        {
            let mut tokens = self.monitored_tokens.write().await;
            tokens.insert(position.mint_address.clone(), monitored);
        }
        
        info!("📊 Added position to monitoring: {}", position.mint_address);
        Ok(())
    }
    
    /// Usuwa pozycję z monitorowania
    pub async fn remove_position(&self, mint_address: &str) {
        let mut tokens = self.monitored_tokens.write().await;
        tokens.remove(mint_address);
        info!("📊 Removed position from monitoring: {}", mint_address);
    }
    
    /// Uruchamia główną pętlę monitorowania
    pub async fn start(&self) -> Result<()> {
        info!("📊 Starting price monitor...");
        
        let interval = Duration::from_millis(self.check_interval_ms);
        let mut ticker = tokio::time::interval(interval);
        
        loop {
            ticker.tick().await;
            
            // Pobierz otwarte pozycje
            let positions = self.trader.get_open_positions().await;
            
            if positions.is_empty() {
                debug!("No open positions to monitor");
                continue;
            }
            
            // Sprawdź każdą pozycję
            for position in positions {
                if let Err(e) = self.check_position(&position).await {
                    error!("Error checking position {}: {:?}", position.mint_address, e);
                    
                    let _ = self.event_sender.send(MonitorEvent::Error {
                        mint_address: position.mint_address.clone(),
                        message: e.to_string(),
                    }).await;
                }
            }
        }
    }
    
    /// Sprawdza pojedynczą pozycję
    async fn check_position(&self, position: &Position) -> Result<()> {
        // Ensure position is in monitored_tokens (auto-add if loaded from DB)
        {
            let tokens = self.monitored_tokens.read().await;
            if !tokens.contains_key(&position.mint_address) {
                drop(tokens); // Release read lock before write
                if let Err(e) = self.add_position(position).await {
                    warn!("Failed to auto-add position to monitoring: {:?}", e);
                } else {
                    info!("📊 Auto-added position to monitoring (from DB): {}", position.mint_address);
                }
            }
        }
        
        // Pobierz aktualną cenę
        let current_price = self.get_current_price(&position.mint_address).await?;
        
        // Aktualizuj dane monitoringu
        let old_price = self.update_monitored_token(&position.mint_address, current_price).await?;
        
        // Oblicz P&L
        let pnl_percent = ((current_price - position.entry_price) / position.entry_price) * 100.0;
        
        // Wyślij event aktualizacji ceny
        let _ = self.event_sender.send(MonitorEvent::PriceUpdated {
            mint_address: position.mint_address.clone(),
            old_price,
            new_price: current_price,
            pnl_percent,
        }).await;
        
        // Zaktualizuj pozycję z nową ceną
        let mut updated_position = position.clone();
        updated_position.current_price = current_price;
        
        // === V5.0: ULTRA-AGGRESSIVE MULTI-LEVEL EXIT STRATEGY ===
        // Lock profits faster - most pump.fun tokens dump after initial pump
        
        // LEVEL 1: Sell 50% at +50% (secure good gains early)
        if pnl_percent >= 50.0 {
            let should_level1 = {
                let tokens = self.monitored_tokens.read().await;
                tokens.get(&position.mint_address)
                    .map(|t| !t.tp_levels_executed[0])
                    .unwrap_or(false)
            };
            
            if should_level1 {
                info!(
                    "🎯 V5.0 TP LEVEL 1: Selling 50% of {} at +{:.2}% (securing gains!)",
                    position.mint_address, pnl_percent
                );
                
                {
                    let mut tokens = self.monitored_tokens.write().await;
                    if let Some(token) = tokens.get_mut(&position.mint_address) {
                        token.tp_levels_executed[0] = true;
                        token.remaining_position_percent = 50.0;
                    }
                }
                
                let _ = self.event_sender.send(MonitorEvent::PartialTakeProfitExecuted {
                    position: updated_position.clone(),
                    sold_percent: 50.0,
                    pnl_percent,
                }).await;
                
                if let Err(e) = self.execute_partial_sell(&updated_position, 50.0).await {
                    warn!("Failed to execute TP Level 1 for {}: {:?}", position.mint_address, e);
                }
            }
        }
        
        // LEVEL 2: Sell 30% at +100% (great gains!)
        if pnl_percent >= 100.0 {
            let should_level2 = {
                let tokens = self.monitored_tokens.read().await;
                tokens.get(&position.mint_address)
                    .map(|t| t.tp_levels_executed[0] && !t.tp_levels_executed[1])
                    .unwrap_or(false)
            };
            
            if should_level2 {
                info!(
                    "🎯 V5.0 TP LEVEL 2: Selling 30% of {} at +{:.2}% (2x gains!)",
                    position.mint_address, pnl_percent
                );
                
                {
                    let mut tokens = self.monitored_tokens.write().await;
                    if let Some(token) = tokens.get_mut(&position.mint_address) {
                        token.tp_levels_executed[1] = true;
                        token.remaining_position_percent = 20.0;
                    }
                }
                
                let _ = self.event_sender.send(MonitorEvent::PartialTakeProfitExecuted {
                    position: updated_position.clone(),
                    sold_percent: 30.0,
                    pnl_percent,
                }).await;
                
                if let Err(e) = self.execute_partial_sell(&updated_position, 30.0).await {
                    warn!("Failed to execute TP Level 2 for {}: {:?}", position.mint_address, e);
                }
            }
        }
        
        // LEVEL 3: Sell remaining 20% at +200% (moonshot!)
        if pnl_percent >= 200.0 {
            let should_level3 = {
                let tokens = self.monitored_tokens.read().await;
                tokens.get(&position.mint_address)
                    .map(|t| t.tp_levels_executed[1] && !t.tp_levels_executed[2])
                    .unwrap_or(false)
            };
            
            if should_level3 {
                info!(
                    "🚀 V5.0 TP LEVEL 3 [MOON]: Selling remaining 20% of {} at +{:.2}% (3x gains!)",
                    position.mint_address, pnl_percent
                );
                
                {
                    let mut tokens = self.monitored_tokens.write().await;
                    if let Some(token) = tokens.get_mut(&position.mint_address) {
                        token.tp_levels_executed[2] = true;
                        token.remaining_position_percent = 0.0;  // All sold!
                    }
                }
                
                let _ = self.event_sender.send(MonitorEvent::PartialTakeProfitExecuted {
                    position: updated_position.clone(),
                    sold_percent: 20.0,
                    pnl_percent,
                }).await;
                
                if let Err(e) = self.execute_partial_sell(&updated_position, 100.0).await {  // Sell ALL remaining
                    warn!("Failed to execute TP Level 3 for {}: {:?}", position.mint_address, e);
                }
            }
        }
        
        // 2. STAGNATION EXIT: 45s timeout (V5.0 - tighter from 60s)
        let should_stagnation_exit = {
            let now = chrono::Utc::now();
            let tokens = self.monitored_tokens.read().await;
            if let Some(token) = tokens.get(&position.mint_address) {
                let seconds_stagnant = now.signed_duration_since(token.last_price_change_at).num_seconds();
                // V5.0: 45s stagnation - exit faster if no momentum
                // Exit if not in moonshot territory (+100%) and not deep loss (<-15%)
                seconds_stagnant >= 45 && pnl_percent > -15.0 && pnl_percent < 100.0
            } else {
                false
            }
        };
        
        if should_stagnation_exit {
            let seconds_stagnant = {
                let tokens = self.monitored_tokens.read().await;
                tokens.get(&position.mint_address)
                    .map(|t| chrono::Utc::now().signed_duration_since(t.last_price_change_at).num_seconds())
                    .unwrap_or(0)
            };
            
            warn!(
                "⏳ STAGNATION EXIT for {}: no growth for {}s at {:.2}%",
                position.mint_address, seconds_stagnant, pnl_percent
            );
            
            let _ = self.event_sender.send(MonitorEvent::StagnationExit {
                position: updated_position.clone(),
                seconds_stagnant,
            }).await;
            
            self.execute_sell(&updated_position, PositionStatus::ClosedTimeout).await?;
            return Ok(());
        }
        
        // 3. DEV DUMP DETECTION: Check if SOL in bonding curve dropped significantly
        let should_dev_dump_exit = {
            let tokens = self.monitored_tokens.read().await;
            if let Some(token) = tokens.get(&position.mint_address) {
                // Only check if we have entry data and not already detected
                if token.entry_sol_pumped > 0.0 && !token.dev_dump_detected {
                    // Get current SOL in bonding curve
                    match self.get_bonding_curve_data(&token.bonding_curve_address).await {
                        Ok(bc_data) => {
                            let current_sol = bc_data.real_sol_reserves as f64 / 1_000_000_000.0;
                            // If SOL dropped by more than 20%, it's likely a dev dump
                            current_sol < token.entry_sol_pumped * 0.80
                        }
                        Err(_) => false
                    }
                } else {
                    false
                }
            } else {
                false
            }
        };
        
        if should_dev_dump_exit {
            // Mark as detected to avoid repeated checks
            {
                let mut tokens = self.monitored_tokens.write().await;
                if let Some(token) = tokens.get_mut(&position.mint_address) {
                    token.dev_dump_detected = true;
                }
            }
            
            let (entry_sol, current_sol) = {
                let tokens = self.monitored_tokens.read().await;
                if let Some(token) = tokens.get(&position.mint_address) {
                    let current = self.get_bonding_curve_data(&token.bonding_curve_address).await
                        .map(|d| d.real_sol_reserves as f64 / 1_000_000_000.0)
                        .unwrap_or(0.0);
                    (token.entry_sol_pumped, current)
                } else {
                    (0.0, 0.0)
                }
            };
            
            let drop_percent = if entry_sol > 0.0 {
                ((entry_sol - current_sol) / entry_sol) * 100.0
            } else {
                0.0
            };
            
            warn!(
                "🚨 DEV DUMP DETECTED for {}: SOL dropped from {:.4} to {:.4} (-{:.1}%)",
                position.mint_address, entry_sol, current_sol, drop_percent
            );
            
            // === NEW: Auto-blacklist creator after dev dump ===
            let creator = &position.creator;
            if !creator.is_empty() {
                let blacklist_reason = format!(
                    "Auto-blacklisted: Dev dump detected. SOL dropped {:.1}% ({:.4} → {:.4})",
                    drop_percent, entry_sol, current_sol
                );
                match self.database.add_to_blacklist(creator, "creator", &blacklist_reason).await {
                    Ok(_) => {
                        warn!("🚫 Creator {} added to blacklist: {}", &creator[..8.min(creator.len())], blacklist_reason);
                    }
                    Err(e) => {
                        error!("Failed to add creator {} to blacklist: {}", creator, e);
                    }
                }
            }
            // === END NEW ===
            
            // Emergency exit
            self.execute_sell(&updated_position, PositionStatus::ClosedLoss).await?;
            return Ok(());
        }
        
        // === V5.0: DEV TOKEN BALANCE MONITOR ===
        // Check if dev is selling their tokens (more reliable than SOL drops)
        let should_dev_token_exit = {
            let tokens = self.monitored_tokens.read().await;
            if let Some(token) = tokens.get(&position.mint_address) {
                if token.dev_monitor_active && !token.dev_dump_detected {
                    match self.check_dev_dump(token).await {
                        Ok(is_dumping) => is_dumping,
                        Err(_) => false
                    }
                } else {
                    false
                }
            } else {
                false
            }
        };

        // V5.1 ML Integration: Update Dev Hold Info
        if let Some(ml) = &self.ml_predictor {
            if let Some(token) = self.monitored_tokens.read().await.get(&position.mint_address) {
                if token.dev_initial_balance > 0 {
                    ml.update_dev_hold(&token.mint_address, token.dev_last_balance, false).await;
                }
            }
        }
        
        if should_dev_token_exit {
            // Mark as detected
            {
                let mut tokens = self.monitored_tokens.write().await;
                if let Some(token) = tokens.get_mut(&position.mint_address) {
                    token.dev_dump_detected = true;
                }
            }
            
            warn!(
                "🚨 DEV TOKEN DUMP DETECTED for {}: Dev selling tokens!",
                position.mint_address
            );
            
            // Blacklist creator
            let creator = &position.creator;
            if !creator.is_empty() {
                let blacklist_reason = "Auto-blacklisted: Dev sold >30% of tokens".to_string();
                let _ = self.database.add_to_blacklist(creator, "creator", &blacklist_reason).await;
                warn!("🚫 Creator {} added to blacklist", &creator[..8.min(creator.len())]);
            }
            
            // Emergency exit
            self.execute_sell(&updated_position, PositionStatus::ClosedLoss).await?;
            return Ok(());
        }
        // === END V5.0 DEV TOKEN MONITOR ===
        
        // === END EARLY EXIT STRATEGY ===
        
        // Sprawdź warunki wyjścia (standard TP/SL)
        // Check if trailing stop is active for this position
        let trailing_stop_active = {
            let tokens = self.monitored_tokens.read().await;
            tokens.get(&position.mint_address)
                .map(|t| t.trailing_stop_active)
                .unwrap_or(false)
        };
        
        if let Some(exit_reason) = self.check_exit_conditions(&updated_position, trailing_stop_active).await? {
            match exit_reason {
                PositionStatus::ClosedProfit => {
                    info!(
                        "🎯 TAKE PROFIT reached for {}: +{:.2}%",
                        position.mint_address, pnl_percent
                    );
                    
                    let _ = self.event_sender.send(MonitorEvent::TakeProfitReached {
                        position: updated_position.clone(),
                    }).await;
                    
                    // Wykonaj sprzedaż
                    self.execute_sell(&updated_position, exit_reason).await?;
                }
                PositionStatus::ClosedLoss => {
                    warn!(
                        "🛑 STOP LOSS reached for {}: {:.2}%",
                        position.mint_address, pnl_percent
                    );
                    
                    let _ = self.event_sender.send(MonitorEvent::StopLossReached {
                        position: updated_position.clone(),
                    }).await;
                    
                    self.execute_sell(&updated_position, exit_reason).await?;
                }
                PositionStatus::ClosedTimeout => {
                    let minutes_held = chrono::Utc::now()
                        .signed_duration_since(position.opened_at)
                        .num_minutes();
                    
                    warn!(
                        "⏰ TIMEOUT reached for {} after {} minutes: {:.2}%",
                        position.mint_address, minutes_held, pnl_percent
                    );
                    
                    let _ = self.event_sender.send(MonitorEvent::TimeoutReached {
                        position: updated_position.clone(),
                        minutes_held,
                    }).await;
                    
                    self.execute_sell(&updated_position, exit_reason).await?;
                }
                _ => {}
            }
        }
        
        // Sprawdź trailing stop
        if self.enable_trailing_stop {
            if let Some(highest) = self.check_trailing_stop(&position.mint_address, current_price).await? {
                let trailing_pnl = ((highest - position.entry_price) / position.entry_price) * 100.0;
                
                if trailing_pnl > 30.0 && pnl_percent < trailing_pnl - 18.0 {
                    warn!(
                        "📉 TRAILING STOP triggered for {}: peak +{:.2}%, now +{:.2}%",
                        position.mint_address, trailing_pnl, pnl_percent
                    );
                    
                    let _ = self.event_sender.send(MonitorEvent::TrailingStopTriggered {
                        position: updated_position.clone(),
                        highest_price: highest,
                    }).await;
                    
                    self.execute_sell(&updated_position, PositionStatus::ClosedProfit).await?;
                }
            }
        }
        
        // Sprawdź migrację na Raydium
        if self.check_migration(&position.mint_address).await? {
            info!("🚀 Migration detected for {}", position.mint_address);
            
            let _ = self.event_sender.send(MonitorEvent::MigrationDetected {
                mint_address: position.mint_address.clone(),
            }).await;
            
            // Przy migracji sprzedaj (lub przygotuj się do trade na Raydium)
            // Tu można dodać logikę kontynuacji na DEX
        }
        
        Ok(())
    }
    
    /// Pobiera aktualną cenę tokena
    async fn get_current_price(&self, mint_address: &str) -> Result<f64> {
        let tokens = self.monitored_tokens.read().await;
        
        if let Some(token) = tokens.get(mint_address) {
            // Pobierz dane bonding curve
            let bonding_curve = self.get_bonding_curve_data(&token.bonding_curve_address).await?;
            return Ok(bonding_curve.calculate_price());
        }
        
        // Fallback - oblicz adres i pobierz
        let bonding_curve_address = self.calculate_bonding_curve_address(mint_address)?;
        let bonding_curve = self.get_bonding_curve_data(&bonding_curve_address).await?;
        
        Ok(bonding_curve.calculate_price())
    }
    
    /// Aktualizuje dane monitorowanego tokena
    async fn update_monitored_token(&self, mint_address: &str, new_price: f64) -> Result<f64> {
        let mut tokens = self.monitored_tokens.write().await;
        
        if let Some(token) = tokens.get_mut(mint_address) {
            let old_price = token.last_price;
            token.last_price = new_price;
            
            if new_price > token.highest_price {
                token.highest_price = new_price;
            }
            if new_price < token.lowest_price {
                token.lowest_price = new_price;
            }
            
            // Dodaj do historii (max 100 punktów)
            token.price_history.push(PricePoint {
                timestamp: chrono::Utc::now(),
                price: new_price,
                volume_sol: None,
            });
            
            if token.price_history.len() > 100 {
                token.price_history.remove(0);
            }
            
            // === NEW: Track stagnation for time-based exit ===
            // If price changed significantly (>1%), reset stagnation timer
            let price_change_percent = ((new_price - token.last_significant_price) / token.last_significant_price).abs() * 100.0;
            if price_change_percent >= 1.0 {
                token.last_price_change_at = chrono::Utc::now();
                token.last_significant_price = new_price;
            }
            
            // Aktywuj trailing stop po +50%
            if !token.trailing_stop_active {
                let entry_price = token.price_history.first().map(|p| p.price).unwrap_or(new_price);
                let pnl = ((new_price - entry_price) / entry_price) * 100.0;
                
                if pnl >= 30.0 {
                    token.trailing_stop_active = true;
                    info!("🔒 Trailing stop activated for {} at +{:.2}%", mint_address, pnl);
                }
            }
            
            return Ok(old_price);
        }
        
        Ok(new_price)
    }
    
    /// Wykonuje częściową sprzedaż (partial take profit)
    async fn execute_partial_sell(&self, position: &Position, sell_percent: f64) -> Result<()> {
        // Oblicz ilość tokenów do sprzedania
        let tokens_to_sell = (position.amount_tokens as f64 * sell_percent / 100.0) as u64;
        
        if tokens_to_sell == 0 {
            warn!("Cannot partial sell: 0 tokens calculated for {}% of {}", sell_percent, position.amount_tokens);
            return Ok(());
        }
        
        info!(
            "💰 PARTIAL SELL: Selling {}% ({} tokens) of {}",
            sell_percent, tokens_to_sell, position.mint_address
        );
        
        // Utwórz tymczasową pozycję z zmniejszoną ilością tokenów
        let mut partial_position = position.clone();
        partial_position.amount_tokens = tokens_to_sell;
        
        // Wykonaj sprzedaż przez trader (NIE usuwaj z monitoringu!)
        match self.trader.sell(&partial_position, PositionStatus::ClosedProfit).await {
            Ok(sold_position) => {
                info!(
                    "✅ Partial sell successful for {}: {} tokens sold, PnL: {:.4} SOL",
                    position.mint_address,
                    tokens_to_sell,
                    sold_position.realized_pnl_sol.unwrap_or(0.0)
                );
                
                // Zapisz częściową sprzedaż do bazy danych
                if let Err(e) = self.database.save_trade(&sold_position).await {
                    error!("Failed to save partial sell to database: {:?}", e);
                }
                
                Ok(())
            }
            Err(e) => {
                error!("Partial sell failed for {}: {:?}", position.mint_address, e);
                Err(e)
            }
        }
    }
    
    /// Sprawdza warunki wyjścia z pozycji
    async fn check_exit_conditions(&self, position: &Position, trailing_stop_active: bool) -> Result<Option<PositionStatus>> {
        let pnl_percent = position.unrealized_pnl_percent();
        let tp = position.take_profit_percent.to_string().parse::<f64>().unwrap_or(300.0);
        let sl = position.stop_loss_percent.to_string().parse::<f64>().unwrap_or(50.0);
        
        // Check Take Profit
        if pnl_percent >= tp {
            return Ok(Some(PositionStatus::ClosedProfit));
        }
        
        // Check Stop Loss - WYŁĄCZ gdy trailing stop jest aktywny
        // Trailing stop przejmuje kontrolę nad zarządzaniem ryzykiem
        if !trailing_stop_active {
            if pnl_percent <= -sl {
                return Ok(Some(PositionStatus::ClosedLoss));
            }
        } else {
            // Trailing aktywny - loguj że SL jest wyłączony
            if pnl_percent <= -sl {
                tracing::debug!(
                    "📊 SL level ({:.2}%) reached but IGNORED - trailing stop is active (protecting profit)",
                    -sl
                );
            }
        }
        
        // Check Timeout - auto-close after configured minutes
        let timeout_minutes = self.config.trading.position_timeout_minutes;
        if timeout_minutes > 0 {
            let now = chrono::Utc::now();
            let held_duration = now.signed_duration_since(position.opened_at);
            let minutes_held = held_duration.num_minutes();
            
            if minutes_held >= timeout_minutes as i64 {
                return Ok(Some(PositionStatus::ClosedTimeout));
            }
        }
        
        Ok(None)
    }
    
    /// Sprawdza trailing stop
    async fn check_trailing_stop(&self, mint_address: &str, current_price: f64) -> Result<Option<f64>> {
        let tokens = self.monitored_tokens.read().await;
        
        if let Some(token) = tokens.get(mint_address) {
            if token.trailing_stop_active {
                return Ok(Some(token.highest_price));
            }
        }
        
        Ok(None)
    }
    
    /// Sprawdza czy token migrował na Raydium
    async fn check_migration(&self, mint_address: &str) -> Result<bool> {
        let tokens = self.monitored_tokens.read().await;
        
        if let Some(token) = tokens.get(mint_address) {
            let bonding_curve = self.get_bonding_curve_data(&token.bonding_curve_address).await?;
            return Ok(bonding_curve.complete);
        }
        
        Ok(false)
    }
    
    /// Wykonuje sprzedaż
    async fn execute_sell(&self, position: &Position, reason: PositionStatus) -> Result<()> {
        // Usuń z monitoringu
        self.remove_position(&position.mint_address).await;
        
        // Wykonaj sprzedaż przez trader
        match self.trader.sell(position, reason).await {
            Ok(updated_position) => {
                // Zapisz zaktualizowaną pozycję w bazie danych
                if let Err(e) = self.database.save_trade(&updated_position).await {
                    error!("FATAL: Failed to update closed position in database for {}: {:?}", position.mint_address, e);
                    // Nie przywracamy do monitoringu, bo sprzedaż poszła na blockchainie,
                    // ale mamy niespójność danych. Warto to logować jako CRITICAL.
                } else {
                    info!("✅ Position {} closed and saved to DB.", position.mint_address);
                }
                
                // === V4.1: Aktualizuj reputację twórcy ===
                let creator = &updated_position.creator;
                if !creator.is_empty() {
                    let pnl_sol = updated_position.realized_pnl_sol.unwrap_or(0.0);
                    let pnl_percent = if updated_position.entry_price > 0.0 {
                        ((updated_position.current_price - updated_position.entry_price) / updated_position.entry_price) * 100.0
                    } else {
                        0.0
                    };
                    
                    // Pobierz lub utwórz reputację
                    let mut rep = match self.database.get_creator_reputation(creator).await {
                        Ok(Some(r)) => r,
                        Ok(None) => {
                            use crate::database::CreatorReputation;
                            CreatorReputation::new(creator.clone())
                        },
                        Err(e) => {
                            warn!("Failed to get creator reputation: {:?}", e);
                            return Ok(());
                        }
                    };
                    
                    // Aktualizuj statystyki
                    rep.update_after_trade(pnl_sol, pnl_percent);
                    
                    // Zapisz do bazy
                    if let Err(e) = self.database.save_creator_reputation(&rep).await {
                        error!("Failed to save creator reputation for {}: {:?}", creator, e);
                    } else if rep.is_blacklisted {
                        warn!("🚫 Creator {} AUTO-BLACKLISTED: {} trades, {:.1}% WR, {:.4} SOL P&L",
                              &creator[..8.min(creator.len())],
                              rep.total_trades,
                              rep.win_rate() * 100.0,
                              rep.total_pnl_sol);
                    } else {
                        debug!("📊 Creator {} reputation updated: {} trades, {:.1}% WR",
                               &creator[..8.min(creator.len())],
                               rep.total_trades,
                               rep.win_rate() * 100.0);
                    }
                    
                    // === ML ONLINE LEARNING: Train model on trade result ===
                    let is_profitable = pnl_sol > 0.0;
                    let creator_win_rate = rep.win_rate(); // Use current win rate after update
                    
                    // V5.1: Smart Adaptive Training
                    if let Some(ml) = &self.ml_predictor {
                        use crate::ml_predictor::FeatureScores;
                        // Construct simplified features for learning
                        // Ideally we would fetch original features from cache, but this is a good approximation
                        let features = FeatureScores {
                            creator_history: creator_win_rate * 100.0,
                            velocity_pattern: 50.0, // Neutral if unknown
                            volume_acceleration: 50.0,
                            buyer_diversity: 50.0,
                            social_momentum: 50.0,
                            price_stability: 50.0, // Could calculate from price history
                            time_pattern: 50.0,
                            dev_hold_change: 50.0, // Should be updated by monitor
                            holder_concentration: 50.0,
                        };
                        
                        // Async training loop
                        if let Err(e) = ml.train_on_trade_result(&features, is_profitable, pnl_percent, 0.2).await {
                             warn!("ML training failed: {}", e);
                        }
                    } else {
                        // Fallback to legacy external training
                        self.train_ml_model(creator_win_rate, pnl_percent, is_profitable).await;
                    }
                    // === END ML Online Learning ===
                }
                // === END Creator Reputation Update ===
                
                Ok(())
            },
            Err(e) => {
                // Jeśli sprzedaż się nie udała (np. błąd 429 Rate Limit),
                // przywracamy pozycję do monitoringu, aby spróbować ponownie w następnym cyklu.
                warn!("⚠️ Sell failed for {} ({}), restoring to monitoring for retry", position.mint_address, e);
                
                // Przywróć do monitoringu
                if let Err(add_err) = self.add_position(position).await {
                    error!("Failed to restore position to monitoring: {:?}", add_err);
                }
                
                Err(e)
            }
        }
    }
    
    /// Pobiera dane bonding curve
    async fn get_bonding_curve_data(&self, address: &str) -> Result<BondingCurveData> {
        let pubkey = Pubkey::from_str(address)?;
        let account = self.rpc_client.get_account(&pubkey)?;
        
        let data = account.data;
        
        if data.len() < 49 {
            return Err(anyhow::anyhow!("Invalid bonding curve data"));
        }
        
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
        
        Ok(BondingCurveData {
            virtual_sol_reserves: virtual_sol,
            virtual_token_reserves: virtual_token,
            real_sol_reserves: real_sol,
            real_token_reserves: real_token,
            token_total_supply: total_supply,
            complete,
            creator,
        })
    }
    
    /// Oblicza adres bonding curve
    fn calculate_bonding_curve_address(&self, mint: &str) -> Result<String> {
        let mint_pubkey = Pubkey::from_str(mint)?;
        let program_id = Pubkey::from_str("6EF8rrecthR5Dkzon8Nwu78hRvfCKubJ14M5uBEwF6P")?;
        
        let seeds = &[b"bonding-curve", mint_pubkey.as_ref()];
        let (bonding_curve, _) = Pubkey::find_program_address(seeds, &program_id);
        
        Ok(bonding_curve.to_string())
    }
    
    /// === V5.0: Get token balance for a wallet ===
    /// Used to monitor dev wallet for dumps
    async fn get_token_balance(&self, wallet: &str, mint: &str) -> Result<u64> {
        let wallet_pubkey = Pubkey::from_str(wallet)?;
        let mint_pubkey = Pubkey::from_str(mint)?;
        
        // Calculate ATA manually (Associated Token Account)
        // ATA = PDA([wallet, TOKEN_PROGRAM_ID, mint], ASSOCIATED_TOKEN_PROGRAM_ID)
        let token_program_id = Pubkey::from_str("TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA")?;
        let associated_token_program_id = Pubkey::from_str("ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL")?;
        
        let seeds = &[
            wallet_pubkey.as_ref(),
            token_program_id.as_ref(),
            mint_pubkey.as_ref(),
        ];
        
        let (ata, _) = Pubkey::find_program_address(seeds, &associated_token_program_id);
        
        match self.rpc_client.get_account(&ata) {
            Ok(account) => {
                // Parse SPL token account data (offset 64 for amount)
                if account.data.len() >= 72 {
                    let amount = u64::from_le_bytes(account.data[64..72].try_into()?);
                    Ok(amount)
                } else {
                    Ok(0)
                }
            }
            Err(_) => Ok(0), // Account doesn't exist = 0 balance
        }
    }
    
    /// === V5.0: Check if dev is dumping tokens ===
    /// Returns true if dev sold >30% of their tokens
    async fn check_dev_dump(&self, token: &MonitoredToken) -> Result<bool> {
        if !token.dev_monitor_active || token.creator_address.is_empty() {
            return Ok(false);
        }
        
        if token.dev_initial_balance == 0 {
            return Ok(false);
        }
        
        let current_balance = self.get_token_balance(
            &token.creator_address, 
            &token.mint_address
        ).await?;
        
        let sold = token.dev_initial_balance.saturating_sub(current_balance);
        let sold_percent = (sold as f64 / token.dev_initial_balance as f64) * 100.0;
        
        if sold_percent >= 30.0 {
            warn!("🚨 DEV DUMP: {} sold {:.1}% of tokens ({} → {})", 
                &token.creator_address[..8], sold_percent, 
                token.dev_initial_balance, current_balance);
            return Ok(true);
        }
        
        Ok(false)
    }
    
    /// Zwraca statystyki monitoringu
    pub async fn get_stats(&self) -> MonitorStats {
        let tokens = self.monitored_tokens.read().await;
        
        let mut total_unrealized_pnl = 0.0;
        let mut positions_in_profit = 0;
        let mut positions_in_loss = 0;
        
        for (_, token) in tokens.iter() {
            if let Some(first) = token.price_history.first() {
                let pnl = ((token.last_price - first.price) / first.price) * 100.0;
                total_unrealized_pnl += pnl;
                
                if pnl > 0.0 {
                    positions_in_profit += 1;
                } else {
                    positions_in_loss += 1;
                }
            }
        }
        
        MonitorStats {
            active_positions: tokens.len(),
            positions_in_profit,
            positions_in_loss,
            total_unrealized_pnl_percent: total_unrealized_pnl,
        }
    }
    
    /// === ML ONLINE LEARNING ===
    /// Sends trade result to ML service for weight adjustment.
    /// This allows the model to learn from actual trading outcomes.
    async fn train_ml_model(&self, creator_win_rate: f64, pnl_percent: f64, is_profitable: bool) {
        // Get ML service URL from config
        let ml_url = match &self.config.ml.service_url {
            Some(url) => url.clone(),
            None => return, // No ML service configured
        };
        
        if !self.config.ml.enabled {
            return;
        }
        
        // Build feature scores (normalized 0-1)
        // We use simplified features since we don't have full velocity data at exit time
        let mut features = std::collections::HashMap::new();
        features.insert("creator_history".to_string(), creator_win_rate);
        features.insert("velocity_pattern".to_string(), 0.5); // Neutral - unknown at exit
        features.insert("volume_acceleration".to_string(), 0.5);
        features.insert("buyer_diversity".to_string(), 0.5);
        features.insert("social_momentum".to_string(), 0.5);
        features.insert("price_stability".to_string(), 0.5);
        features.insert("time_pattern".to_string(), 0.5);
        
        #[derive(serde::Serialize)]
        struct TrainRequest {
            features: std::collections::HashMap<String, f64>,
            result: String,
            pnl_percent: f64,
        }
        
        let request = TrainRequest {
            features,
            result: if is_profitable { "PROFIT".to_string() } else { "LOSS".to_string() },
            pnl_percent,
        };
        
        // Fire-and-forget async call to ML service
        let client = reqwest::Client::new();
        let train_url = format!("{}/train", ml_url);
        
        tokio::spawn(async move {
            match client
                .post(&train_url)
                .json(&request)
                .timeout(Duration::from_secs(2))
                .send()
                .await
            {
                Ok(resp) if resp.status().is_success() => {
                    info!("🧠 ML TRAINED: {} ({:+.1}%)", 
                        if is_profitable { "PROFIT" } else { "LOSS" },
                        pnl_percent
                    );
                }
                Ok(resp) => {
                    debug!("ML train response: {}", resp.status());
                }
                Err(e) => {
                    debug!("ML train failed (non-critical): {}", e);
                }
            }
        });
    }
}

/// Statystyki monitora
#[derive(Debug, Clone)]
pub struct MonitorStats {
    pub active_positions: usize,
    pub positions_in_profit: usize,
    pub positions_in_loss: usize,
    pub total_unrealized_pnl_percent: f64,
}

/// Zewnętrzne API do pobierania cen (alternatywa dla on-chain)
pub struct ExternalPriceProvider {
    http_client: reqwest::Client,
    dexscreener: DexScreenerClient,
}

impl ExternalPriceProvider {
    pub fn new() -> Self {
        Self {
            http_client: reqwest::Client::builder()
                .timeout(Duration::from_secs(5))
                .build()
                .expect("Failed to create HTTP client"),
            dexscreener: DexScreenerClient::new(),
        }
    }
    
    /// Pobiera cenę z Birdeye API
    pub async fn get_price_birdeye(&self, mint_address: &str) -> Result<f64> {
        let url = format!(
            "https://public-api.birdeye.so/public/price?address={}",
            mint_address
        );
        
        let response = self.http_client
            .get(&url)
            .send()
            .await
            .context("Failed to fetch Birdeye price")?;
        
        #[derive(Deserialize)]
        struct BirdeyeResponse {
            data: Option<BirdeyeData>,
        }
        
        #[derive(Deserialize)]
        struct BirdeyeData {
            value: f64,
        }
        
        let data: BirdeyeResponse = response.json().await?;
        
        data.data
            .map(|d| d.value)
            .ok_or_else(|| anyhow::anyhow!("No price data from Birdeye"))
    }
    
    /// Pobiera cenę z DexScreener
    pub async fn get_price_dexscreener(&self, mint_address: &str) -> Result<f64> {
        let token_data = self.dexscreener.get_token(mint_address).await?;
        
        if let Some(token) = token_data {
            if token.price_usd > 0.0 {
                return Ok(token.price_usd);
            }
        }
        
        Err(anyhow::anyhow!("No price data from DexScreener"))
    }

    /// Pobiera cenę z Jupiter API
    pub async fn get_price_jupiter(&self, mint_address: &str) -> Result<f64> {
        let url = format!(
            "https://price.jup.ag/v4/price?ids={}",
            mint_address
        );
        
        let response = self.http_client
            .get(&url)
            .send()
            .await
            .context("Failed to fetch Jupiter price")?;
        
        #[derive(Deserialize)]
        struct JupiterResponse {
            data: HashMap<String, JupiterPriceData>,
        }
        
        #[derive(Deserialize)]
        struct JupiterPriceData {
            price: f64,
        }
        
        let data: JupiterResponse = response.json().await?;
        
        data.data
            .get(mint_address)
            .map(|d| d.price)
            .ok_or_else(|| anyhow::anyhow!("No price data from Jupiter"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_price_point() {
        let point = PricePoint {
            timestamp: chrono::Utc::now(),
            price: 0.00001,
            volume_sol: Some(10.5),
        };
        
        assert!(point.price > 0.0);
    }
}
