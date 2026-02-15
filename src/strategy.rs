//! # Advanced Trading Strategy Module
//! 
//! Moduł integrujący wszystkie zaawansowane funkcje:
//! - Jito Bundles
//! - Social Signals (Twitter)
//! - Confidence-Based Kelly Sizing
//! - Partial & Scaled Exits
//! - Helius gRPC Detection
//! - AI/ML Predictive Scoring (2026 NEW)
//! - Multi-Provider Bundles (2026 NEW)
//! - V5.0 EXTREME MODE:
//!   - Flash Loan All-In Swarm
//!   - Dev Wallet Frontrunning
//!   - Cross-Chain Bridge Arbitrage
//! 
//! Ten moduł łączy wszystkie komponenty w spójną strategię.

use crate::config::Config;
use crate::detector::NewToken;
use crate::filter::{TokenAnalysis, TokenFilter};
use crate::jito::{JitoBundleManager, TipPriority};
use crate::ml_predictor::{MLPredictor, MLPrediction};  // NEW: AI/ML
use crate::multi_bundle::MultiBundleManager;           // NEW: Multi-Provider
use crate::social::{SocialChecker, TokenScore};
use crate::trader::{Position, Trader};

// V5.0 EXTREME MODE IMPORTS
use crate::flash_loan::FlashLoanManager;
use crate::dev_watcher::DevWalletWatcher;
use crate::wormhole_bridge::WormholeBridgeManager;

use anyhow::Result;
use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::{debug, error, info, warn};

/// Poziomy pewności dla tokenów
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ConfidenceLevel {
    /// Bardzo niska pewność (0-20%) - skip
    VeryLow,
    /// Niska pewność (20-40%) - minimalny bet
    Low,
    /// Średnia pewność (40-60%) - standardowy bet
    Medium,
    /// Wysoka pewność (60-80%) - zwiększony bet
    High,
    /// Bardzo wysoka pewność (80-100%) - maksymalny bet
    VeryHigh,
}

impl ConfidenceLevel {
    /// Konwertuje score (0-100) na poziom pewności
    pub fn from_score(score: f64) -> Self {
        match score {
            s if s < 20.0 => ConfidenceLevel::VeryLow,
            s if s < 40.0 => ConfidenceLevel::Low,
            s if s < 60.0 => ConfidenceLevel::Medium,
            s if s < 80.0 => ConfidenceLevel::High,
            _ => ConfidenceLevel::VeryHigh,
        }
    }
    
    /// Mnożnik rozmiaru pozycji dla danego poziomu
    pub fn position_multiplier(&self) -> f64 {
        match self {
            ConfidenceLevel::VeryLow => 0.0, // Skip
            ConfidenceLevel::Low => 0.5,
            ConfidenceLevel::Medium => 1.0,
            ConfidenceLevel::High => 1.5,
            ConfidenceLevel::VeryHigh => 2.0,
        }
    }
    
    /// Zwraca odpowiedni poziom tipu Jito
    pub fn jito_tip_priority(&self) -> TipPriority {
        match self {
            ConfidenceLevel::VeryLow => TipPriority::Low,
            ConfidenceLevel::Low => TipPriority::Low,
            ConfidenceLevel::Medium => TipPriority::Medium,
            ConfidenceLevel::High => TipPriority::High,
            ConfidenceLevel::VeryHigh => TipPriority::Ultra,
        }
    }
}

/// Kompletna analiza tokena z wszystkimi sygnałami
#[derive(Debug, Clone)]
pub struct CompleteTokenAnalysis {
    /// Podstawowa analiza z filtra
    pub filter_analysis: TokenAnalysis,
    
    /// Wynik social (Twitter/X)
    pub social_score: Option<TokenScore>,
    
    /// Creator reputation score (0-100)
    pub creator_score: f64,
    
    /// Velocity score (jak szybko rośnie) 
    pub velocity_score: f64,
    
    /// ML Prediction (2026 NEW) - AI/ML pump/rug prediction
    pub ml_prediction: Option<MLPrediction>,
    
    /// Końcowy score (0-100)
    pub final_score: f64,
    
    /// Poziom pewności
    pub confidence: ConfidenceLevel,
    
    /// Rekomendowany rozmiar pozycji (SOL)
    pub recommended_size_sol: f64,
    
    /// Czy kupić
    pub should_buy: bool,
    
    /// Powód decyzji
    pub decision_reason: String,
}

/// Główny strategy engine
pub struct StrategyEngine {
    /// Konfiguracja
    config: Arc<Config>,
    
    /// Trader
    trader: Arc<Trader>,
    
    /// Token Filter
    filter: Arc<TokenFilter>,
    
    /// Social Checker (opcjonalny)
    social_checker: Option<Arc<SocialChecker>>,
    
    /// Jito Bundle Manager (opcjonalny)
    jito_manager: Option<Arc<JitoBundleManager>>,
    
    /// ML Predictor (2026 NEW) - AI/ML pump/rug prediction
    ml_predictor: Option<Arc<MLPredictor>>,
    
    /// Multi-Bundle Manager (2026 NEW) - Jito + Nozomi + FastLanes
    multi_bundle: Option<Arc<MultiBundleManager>>,
    
    // V5.0 EXTREME MODE COMPONENTS
    /// Flash Loan Manager - leveraged atomic trades
    flash_loan: Option<Arc<FlashLoanManager>>,
    
    /// Dev Wallet Watcher - frontrun launches
    dev_watcher: Option<Arc<DevWalletWatcher>>,
    
    /// Wormhole Bridge - cross-chain arbitrage
    bridge: Option<Arc<WormholeBridgeManager>>,
    
    /// Bazowy rozmiar pozycji (SOL)
    base_position_size: f64,
    
    /// Minimalny score do zakupu
    min_score_to_buy: f64,
    
    /// Cache ostatnich analiz
    analysis_cache: Arc<RwLock<std::collections::HashMap<String, CompleteTokenAnalysis>>>,
}

impl StrategyEngine {
    /// Tworzy nowy StrategyEngine
    pub fn new(
        config: Arc<Config>,
        trader: Arc<Trader>,
        filter: Arc<TokenFilter>,
        base_position_size: f64,
    ) -> Self {
        Self {
            config,
            trader,
            filter,
            social_checker: None,
            jito_manager: None,
            ml_predictor: None,      // NEW
            multi_bundle: None,      // NEW
            flash_loan: None,        // V5.0 EXTREME
            dev_watcher: None,       // V5.0 EXTREME
            bridge: None,            // V5.0 EXTREME
            base_position_size,
            min_score_to_buy: 40.0, // V5.0: Lowered from 60 to allow STRONG_BUY signals
            analysis_cache: Arc::new(RwLock::new(std::collections::HashMap::new())),
        }
    }
    
    /// Dodaje Social Checker
    pub fn with_social_checker(mut self, checker: Arc<SocialChecker>) -> Self {
        self.social_checker = Some(checker);
        self
    }
    
    /// Dodaje Jito Bundle Manager
    pub fn with_jito_manager(mut self, manager: Arc<JitoBundleManager>) -> Self {
        self.jito_manager = Some(manager);
        self
    }
    
    /// Dodaje ML Predictor (2026 AI/ML)
    pub fn with_ml_predictor(mut self, predictor: Arc<MLPredictor>) -> Self {
        self.ml_predictor = Some(predictor);
        info!("🧠 ML Predictor enabled - AI pump/rug detection active");
        self
    }
    
    /// Dodaje Multi-Bundle Manager (2026 Anti-MEV)
    pub fn with_multi_bundle(mut self, manager: Arc<MultiBundleManager>) -> Self {
        self.multi_bundle = Some(manager);
        info!("🚀 Multi-Bundle enabled - Jito + Nozomi routing active");
        self
    }
    
    // V5.0 EXTREME MODE BUILDERS
    
    /// Dodaje Flash Loan Manager (EXTREME - 50x leverage)
    pub fn with_flash_loan(mut self, manager: Arc<FlashLoanManager>) -> Self {
        self.flash_loan = Some(manager);
        warn!("⚡ FLASH LOAN ENABLED - EXTREME RISK MODE ACTIVE");
        self
    }
    
    /// Dodaje Dev Wallet Watcher (frontrunning)
    pub fn with_dev_watcher(mut self, watcher: Arc<DevWalletWatcher>) -> Self {
        self.dev_watcher = Some(watcher);
        info!("👁️ Dev Watcher enabled - frontrun detection active");
        self
    }
    
    /// Dodaje Wormhole Bridge (cross-chain arb)
    pub fn with_bridge(mut self, bridge: Arc<WormholeBridgeManager>) -> Self {
        self.bridge = Some(bridge);
        info!("🌉 Wormhole Bridge enabled - cross-chain arbitrage active");
        self
    }
    
    /// Główna analiza tokena - łączy wszystkie sygnały
    pub async fn analyze_token(
        &self,
        token: &NewToken,
        creator_wr: Option<f64>,
        velocity_sol_per_sec: f64,
    ) -> Result<CompleteTokenAnalysis> {
        // 1. Szybki filtr (zwraca bool)
        let quick_passed = self.filter.quick_filter(token);
        if !quick_passed {
            return Ok(CompleteTokenAnalysis {
                filter_analysis: TokenAnalysis {
                    mint_address: token.mint_address.clone(),
                    safety_score: 0.0,
                    passed: false,
                    rejection_reason: Some("Quick filter failed".to_string()),
                    checks: Default::default(),
                    warnings: vec![],
                },
                social_score: None,
                creator_score: 0.0,
                velocity_score: 0.0,
                ml_prediction: None,  // NEW
                final_score: 0.0,
                confidence: ConfidenceLevel::VeryLow,
                recommended_size_sol: 0.0,
                should_buy: false,
                decision_reason: "Quick filter failed".to_string(),
            });
        }
        
        // 2. Pełna analiza filtra (async)
        let filter_analysis = self.filter.analyze_token(token).await?;
        
        // 3. Social signals (jeśli dostępne)
        let social_score = if let Some(ref checker) = self.social_checker {
            let name = token.name.clone().unwrap_or_else(|| token.mint_address.clone());
            let symbol = token.symbol.clone().unwrap_or_default();
            match checker.check_token(&symbol, Some(&name)).await {
                Ok(signal) => {
                    // Convert SocialSignal to TokenScore
                    Some(TokenScore::new(
                        1.0,  // filter score (passed)
                        signal.hype_score,  // social score
                        0.0,  // creator score (unknown here)
                        0.0,  // velocity score (calculated separately)
                    ))
                }
                Err(e) => {
                    info!("📱 Social check failed for {}: {:?}", name, e);
                    None
                }
            }
        } else {
            None
        };
        
        // 4. Creator score (0-100)
        let creator_score = match creator_wr {
            Some(wr) if wr >= 0.0 => wr * 100.0, // WR 0.0-1.0 -> 0-100
            _ => 50.0, // Unknown creator = neutral
        };
        
        // 5. Velocity score (SOL/sec) - BOOSTED for better signal
        // 0.1+ SOL/sec = gorący token, 0.5+ = bardzo gorący
        // Boost: multiply by 200 instead of 100 to make velocity more impactful
        let velocity_score = (velocity_sol_per_sec * 200.0).min(100.0);
        
        // 6. ML Prediction (2026 AI/ML) - get pump/rug probability
        let ml_prediction = if let Some(ref predictor) = self.ml_predictor {
            // Get token age from detected_at
            let token_age_sec = (chrono::Utc::now() - token.detected_at).num_seconds().max(0) as f64;
            
            // Get social score for ML
            let social_for_ml = social_score.as_ref().map(|s| s.social_score);
            
            // Get sol_pumped from token data
            let sol_pumped = token.sol_pumped_before_us;
            let buyer_count = token.buyers_before_us;
            
            match predictor.predict(
                &token.mint_address,
                sol_pumped,
                0.0, // current_price - would need from bonding curve
                buyer_count,
                buyer_count, // tx_count estimate = buyer_count
                creator_wr,
                social_for_ml,
                token_age_sec,
            ).await {
                Ok(pred) => {
                    // Log ML prediction
                    info!(
                        "🧠 ML: {} | Pump: {:.1}% | Rug: {:.1}% | {} | Conf: {:.0}%",
                        token.mint_address.chars().take(8).collect::<String>(),
                        pred.pump_probability * 100.0,
                        pred.rug_probability * 100.0,
                        pred.recommendation,
                        pred.model_confidence * 100.0
                    );
                    Some(pred)
                }
                Err(e) => {
                    debug!("ML prediction failed for {}: {}", token.mint_address, e);
                    None
                }
            }
        } else {
            None
        };
        
        // 7. Oblicz końcowy score (z ML jeśli dostępne)
        let final_score = self.calculate_final_score_with_ml(
            &filter_analysis,
            &social_score,
            creator_score,
            velocity_score,
            &ml_prediction,
        );
        
        let confidence = ConfidenceLevel::from_score(final_score);
        
        // 7. Oblicz rozmiar pozycji
        let kelly_multiplier = if let Some(ref social) = social_score {
            social.get_kelly_multiplier()
        } else {
            1.0
        };
        
        let recommended_size = self.base_position_size 
            * confidence.position_multiplier() 
            * kelly_multiplier;
        
        // 8. Decyzja o zakupie (z ML rug alert)
        let ml_blocks_buy = ml_prediction.as_ref()
            .map(|p| p.recommendation == "RUG_ALERT" || p.rug_probability > 0.6)
            .unwrap_or(false);
        
        let should_buy = final_score >= self.min_score_to_buy 
            && filter_analysis.passed
            && confidence != ConfidenceLevel::VeryLow
            && !ml_blocks_buy;  // ML can block risky tokens
        
        let decision_reason = self.generate_decision_reason(
            &filter_analysis,
            &social_score,
            creator_score,
            velocity_score,
            final_score,
            should_buy,
        );
        
        let analysis = CompleteTokenAnalysis {
            filter_analysis,
            social_score,
            creator_score,
            velocity_score,
            ml_prediction,  // NEW: include ML prediction
            final_score,
            confidence,
            recommended_size_sol: recommended_size,
            should_buy,
            decision_reason,
        };
        
        // Cache result
        {
            let mut cache = self.analysis_cache.write().await;
            cache.insert(token.mint_address.clone(), analysis.clone());
        }
        
        Ok(analysis)
    }
    
    /// Oblicza końcowy score tokena (0-100)
    fn calculate_final_score(
        &self,
        filter: &TokenAnalysis,
        social: &Option<TokenScore>,
        creator_score: f64,
        velocity_score: f64,
    ) -> f64 {
        // 2026 Trend Weights:
        // - Filter safety: 20% (reduced)
        // - Social hype: 40% (high - key indicator)
        // - Creator rep: 15% (reduced)
        // - Velocity: 25% (INCREASED - real pump detection)
        
        let filter_score = if filter.passed { 
            filter.safety_score * 100.0  // safety_score is 0.0-1.0, convert to 0-100
        } else { 
            0.0 
        };
        
        // social_score is 0.0-1.0, convert to 0-100 scale
        let social_hype = social.as_ref()
            .map(|s| s.social_score * 100.0)
            .unwrap_or(50.0); // Neutral if no social data
        
        let weighted_score = 
            filter_score * 0.20 +        // Was 0.25 - reduced
            social_hype * 0.40 +          // Key indicator
            creator_score * 0.15 +        // Was 0.20 - reduced
            velocity_score * 0.25;        // Was 0.15 - INCREASED for real pump detection
        
        weighted_score.clamp(0.0, 100.0)
    }
    
    /// Oblicza końcowy score z ML prediction (2026 AI/ML Enhanced)
    fn calculate_final_score_with_ml(
        &self,
        filter: &TokenAnalysis,
        social: &Option<TokenScore>,
        creator_score: f64,
        velocity_score: f64,
        ml_prediction: &Option<MLPrediction>,
    ) -> f64 {
        // Base score from traditional signals
        let base_score = self.calculate_final_score(filter, social, creator_score, velocity_score);
        
        // If ML prediction available, blend it with base score
        if let Some(ref ml) = ml_prediction {
            // 2026 Weights with ML:
            // - Traditional signals: 75%
            // - ML prediction: from config (dynamic based on confidence)
            
            let base_ml_weight = self.config.ml.weight; // Use config ML_WEIGHT
            let ml_weight = if ml.model_confidence > 0.8 {
                base_ml_weight * 1.6  // High confidence: 160% of config weight
            } else if ml.model_confidence > 0.6 {
                base_ml_weight  // Normal: use config weight
            } else {
                base_ml_weight * 0.6  // Low confidence: 60% of config weight
            };
            
            // ML score = pump_probability * 100 (adjusted by risk)
            let ml_score = (ml.pump_probability * 100.0) * (1.0 - ml.risk_score * 0.5);
            
            // Blend scores
            let blended = base_score * (1.0 - ml_weight) + ml_score * ml_weight;
            
            // Apply ML recommendation modifiers
            let final_score = match ml.recommendation.as_str() {
                "STRONG_BUY" => blended * 1.2,  // Boost score
                "BUY" => blended * 1.1,
                "HOLD" => blended,
                "AVOID" => blended * 0.7,       // Reduce score
                "RUG_ALERT" => blended * 0.3,   // Heavy penalty
                _ => blended,
            };
            
            final_score.clamp(0.0, 100.0)
        } else {
            // No ML, use base score only
            base_score
        }
    }
    
    /// Generuje czytelny powód decyzji
    fn generate_decision_reason(
        &self,
        filter: &TokenAnalysis,
        social: &Option<TokenScore>,
        creator_score: f64,
        velocity_score: f64,
        final_score: f64,
        should_buy: bool,
    ) -> String {
        let mut reasons = Vec::new();
        
        if !filter.passed {
            reasons.push(format!("❌ Filter: unsafe"));
        } else {
            reasons.push(format!("✅ Filter: safe ({:.0})", filter.safety_score * 100.0));
        }
        
        if let Some(ref s) = social {
            let hype = s.social_score * 100.0;
            if hype >= 70.0 {
                reasons.push(format!("🔥 Social: HIGH hype ({:.0})", hype));
            } else if hype >= 40.0 {
                reasons.push(format!("📊 Social: medium hype ({:.0})", hype));
            } else {
                reasons.push(format!("❄️ Social: low hype ({:.0})", hype));
            }
        } else {
            reasons.push("📊 Social: N/A".to_string());
        }
        
        if creator_score >= 70.0 {
            reasons.push(format!("⭐ Creator: trusted ({:.0}%)", creator_score));
        } else if creator_score >= 40.0 {
            reasons.push(format!("👤 Creator: neutral ({:.0}%)", creator_score));
        } else {
            reasons.push(format!("⚠️ Creator: risky ({:.0}%)", creator_score));
        }
        
        if velocity_score >= 50.0 {
            reasons.push(format!("🚀 Velocity: HOT ({:.1})", velocity_score));
        }
        
        let decision = if should_buy { "✅ BUY" } else { "❌ SKIP" };
        
        format!("{} (Score: {:.1}/100) | {}", 
            decision, final_score, reasons.join(" | "))
    }
    
    /// Wykonuje zakup z Jito bundle (jeśli dostępny)
    pub async fn execute_buy(
        &self,
        token: &NewToken,
        analysis: &CompleteTokenAnalysis,
    ) -> Result<Option<Position>> {
        if !analysis.should_buy {
            info!("Skipping buy for {}: {}", token.mint_address, analysis.decision_reason);
            return Ok(None);
        }
        
        let tip_priority = analysis.confidence.jito_tip_priority();
        
        info!(
            "🎯 BUYING {} | Score: {:.1} | Size: {:.3} SOL | Tip: {:?}",
            token.mint_address, 
            analysis.final_score,
            analysis.recommended_size_sol,
            tip_priority
        );
        
        // Użyj Jito jeśli dostępne
        if let Some(ref jito) = self.jito_manager {
            // W przyszłości: użyj jito.send_bundle() zamiast standardowego send
            debug!("Jito bundle would be used with priority: {:?}", tip_priority);
        }
        
        // Wykonaj zakup przez trader (użyj fast_buy)
        let position = self.trader.fast_buy(token, None).await?;
        
        Ok(Some(position))
    }
    
    /// Pobiera cached analizę dla tokena
    pub async fn get_cached_analysis(&self, mint_address: &str) -> Option<CompleteTokenAnalysis> {
        let cache = self.analysis_cache.read().await;
        cache.get(mint_address).cloned()
    }
    
    /// Czyści cache
    pub async fn clear_cache(&self) {
        let mut cache = self.analysis_cache.write().await;
        cache.clear();
    }
    
    // ================================================================
    // V5.0 EXTREME MODE FUNCTIONS
    // ================================================================
    
    /// Execute flash loan swarm if conditions met (EXTREME RISK)
    pub async fn execute_flash_loan_swarm(
        &self,
        token: &NewToken,
        analysis: &CompleteTokenAnalysis,
    ) -> Result<Option<crate::flash_loan::FlashLoanResult>> {
        let flash_loan = match &self.flash_loan {
            Some(fl) => fl,
            None => return Ok(None),
        };
        
        // Check if ML prediction justifies flash loan risk
        let ml_pred = match &analysis.ml_prediction {
            Some(p) => p,
            None => {
                debug!("Flash loan skipped: no ML prediction");
                return Ok(None);
            }
        };
        
        // Only trigger on very high confidence
        if !flash_loan.should_trigger(ml_pred.model_confidence, ml_pred.pump_probability) {
            debug!(
                "Flash loan skipped: confidence {:.2}% / pump {:.2}% too low",
                ml_pred.model_confidence * 100.0,
                ml_pred.pump_probability * 100.0
            );
            return Ok(None);
        }
        
        warn!(
            "⚡ FLASH LOAN SWARM TRIGGERED for {} | Confidence: {:.1}% | Pump: {:.1}%",
            token.mint_address,
            ml_pred.model_confidence * 100.0,
            ml_pred.pump_probability * 100.0
        );
        
        let result = flash_loan.execute_flash_loan_swarm(
            token,
            self.base_position_size,
            ml_pred.model_confidence,
        ).await?;
        
        Ok(Some(result))
    }
    
    /// Check for cross-chain arbitrage opportunity
    pub async fn check_cross_chain_arb(
        &self,
        token_mint: &str,
        solana_price: f64,
    ) -> Result<Option<(crate::wormhole_bridge::DestinationChain, f64)>> {
        let bridge = match &self.bridge {
            Some(b) => b,
            None => return Ok(None),
        };
        
        bridge.check_arbitrage_opportunity(token_mint, solana_price).await
    }
    
    /// Execute cross-chain bridge for arbitrage
    pub async fn execute_bridge_arb(
        &self,
        token_mint: &str,
        amount: u64,
        destination: crate::wormhole_bridge::DestinationChain,
    ) -> Result<crate::wormhole_bridge::BridgeTransfer> {
        let bridge = self.bridge.as_ref()
            .ok_or_else(|| anyhow::anyhow!("Bridge not configured"))?;
        
        info!(
            "🌉 Executing bridge arbitrage: {} → {}",
            token_mint, destination.name()
        );
        
        bridge.bridge_to_chain(token_mint, amount, Some(destination)).await
    }
    
    /// Start dev wallet watcher for frontrunning
    pub async fn start_dev_watcher(&self) -> Result<()> {
        let watcher = self.dev_watcher.as_ref()
            .ok_or_else(|| anyhow::anyhow!("Dev watcher not configured"))?;
        
        watcher.load_known_devs().await?;
        watcher.start_grpc_watcher().await?;
        
        Ok(())
    }
    
    /// Get dev watcher top tracked developers
    pub async fn get_top_devs(&self, limit: usize) -> Option<Vec<crate::dev_watcher::DevProfile>> {
        if let Some(ref watcher) = self.dev_watcher {
            Some(watcher.get_top_devs(limit).await)
        } else {
            None
        }
    }
}

/// Exit strategy configuration
#[derive(Debug, Clone)]
pub struct ScaledExitConfig {
    /// Pierwszy partial TP: % zysku i % pozycji do sprzedania
    pub first_tp: (f64, f64), // e.g., (100%, 30%)
    
    /// Drugi partial TP
    pub second_tp: (f64, f64), // e.g., (200%, 30%)
    
    /// Trailing stop offset (% od peak)
    pub trailing_stop_offset: f64, // e.g., 20%
    
    /// Trailing stop activation (min % profit)
    pub trailing_stop_activation: f64, // e.g., 50%
    
    /// Stagnation exit (seconds without growth)
    pub stagnation_seconds: u64, // e.g., 30s
    
    /// Hard stop loss (max loss %)
    pub hard_stop_loss: f64, // e.g., -30%
    
    /// Time-based exit (max hold seconds)
    pub max_hold_seconds: u64, // e.g., 300s (5 min)
}

impl Default for ScaledExitConfig {
    fn default() -> Self {
        Self {
            first_tp: (100.0, 30.0),       // +100% → sell 30%
            second_tp: (200.0, 30.0),      // +200% → sell 30%
            trailing_stop_offset: 20.0,    // 20% od peak
            trailing_stop_activation: 50.0, // Aktywuje przy +50%
            stagnation_seconds: 30,        // 30s bez wzrostu
            hard_stop_loss: -30.0,         // -30% max loss
            max_hold_seconds: 300,         // 5 min max hold
        }
    }
}

impl ScaledExitConfig {
    /// Agresywna strategia (szybsze wyjście)
    pub fn aggressive() -> Self {
        Self {
            first_tp: (50.0, 50.0),         // +50% → sell 50%
            second_tp: (100.0, 30.0),       // +100% → sell 30%
            trailing_stop_offset: 15.0,     // 15% od peak
            trailing_stop_activation: 30.0, // Aktywuje przy +30%
            stagnation_seconds: 20,         // 20s bez wzrostu
            hard_stop_loss: -20.0,          // -20% max loss
            max_hold_seconds: 180,          // 3 min max hold
        }
    }
    
    /// Konserwatywna strategia (dłuższe trzymanie)
    pub fn conservative() -> Self {
        Self {
            first_tp: (200.0, 30.0),         // +200% → sell 30%
            second_tp: (400.0, 30.0),        // +400% → sell 30%
            trailing_stop_offset: 25.0,      // 25% od peak
            trailing_stop_activation: 100.0, // Aktywuje przy +100%
            stagnation_seconds: 60,          // 60s bez wzrostu
            hard_stop_loss: -40.0,           // -40% max loss
            max_hold_seconds: 600,           // 10 min max hold
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_confidence_levels() {
        assert_eq!(ConfidenceLevel::from_score(10.0), ConfidenceLevel::VeryLow);
        assert_eq!(ConfidenceLevel::from_score(30.0), ConfidenceLevel::Low);
        assert_eq!(ConfidenceLevel::from_score(50.0), ConfidenceLevel::Medium);
        assert_eq!(ConfidenceLevel::from_score(70.0), ConfidenceLevel::High);
        assert_eq!(ConfidenceLevel::from_score(90.0), ConfidenceLevel::VeryHigh);
    }
    
    #[test]
    fn test_position_multipliers() {
        assert_eq!(ConfidenceLevel::VeryLow.position_multiplier(), 0.0);
        assert_eq!(ConfidenceLevel::Medium.position_multiplier(), 1.0);
        assert_eq!(ConfidenceLevel::VeryHigh.position_multiplier(), 2.0);
    }
    
    #[test]
    fn test_scaled_exit_configs() {
        let default = ScaledExitConfig::default();
        assert_eq!(default.first_tp.0, 100.0);
        
        let aggressive = ScaledExitConfig::aggressive();
        assert_eq!(aggressive.first_tp.0, 50.0);
        
        let conservative = ScaledExitConfig::conservative();
        assert_eq!(conservative.first_tp.0, 200.0);
    }
}
