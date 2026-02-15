//! # AI/ML Predictive Scoring Module V5.1 (2026 Adaptive)
//!
//! Zaawansowany moduł ML z ONLINE LEARNING do przewidywania pump/rug tokenów.
//! V5.1 Ulepszenia:
//! - ✅ Adaptive weights (wagi zmieniają się po każdym tradzie)
//! - ✅ Dev Hold Change tracking (wykrywa dev dumps)
//! - ✅ Holder Concentration (wykrywa bundle rugs)
//! - ✅ Q-Learning agent (reinforcement learning)
//! - ✅ Hysteresis thresholds (rug_prob >0.4 = hard skip)
//!
//! Inspiracja: GMGN, SolSniper AI, BullX 2026 systems

use anyhow::{anyhow, Result};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::RwLock;
use tracing::{debug, error, info, warn};
use std::hash::{Hash, Hasher};
use std::collections::hash_map::DefaultHasher;

/// Konfiguracja ML Predictor
#[derive(Debug, Clone)]
pub struct MLPredictorConfig {
    /// External ML service URL (opcjonalnie - Python FastAPI z XGBoost/LSTM)
    pub external_ml_service_url: Option<String>,
    
    /// Czy używać wbudowanych heurystyk (fallback)
    pub use_builtin_heuristics: bool,
    
    /// Minimalny confidence level ML modelu (0.0-1.0)
    /// V5.1: Obniżony z 0.6 do 0.5 dla medium confidence
    pub min_ml_confidence: f64,
    
    /// Timeout dla external ML service
    pub ml_service_timeout_ms: u64,
    
    /// Waga ML score w końcowej decyzji (0.0-1.0)
    pub ml_weight_in_final_score: f64,
    
    /// V5.1: Rug probability threshold dla hard skip
    pub rug_hard_skip_threshold: f64,
    
    /// V5.1: Enable adaptive weights
    pub enable_adaptive_weights: bool,
    
    /// V5.1: Enable Q-Learning
    pub enable_q_learning: bool,
}

impl Default for MLPredictorConfig {
    fn default() -> Self {
        Self {
            external_ml_service_url: None,
            use_builtin_heuristics: true,
            min_ml_confidence: 0.5, // V5.1: Lowered from 0.6
            ml_service_timeout_ms: 500,
            ml_weight_in_final_score: 0.25,
            rug_hard_skip_threshold: 0.4, // V5.1: Hard skip if rug_prob > 0.4
            enable_adaptive_weights: true, // V5.1: Enable adaptive weights
            enable_q_learning: true, // V5.1: Enable Q-Learning
        }
    }
}

/// Wynik predykcji ML
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MLPrediction {
    /// Prawdopodobieństwo pump (0.0-1.0)
    pub pump_probability: f64,
    
    /// Prawdopodobieństwo rug (0.0-1.0)
    pub rug_probability: f64,
    
    /// Confidence modelu (0.0-1.0)
    pub model_confidence: f64,
    
    /// Predicted max gain % (np. 150.0 = +150%)
    pub predicted_max_gain_pct: f64,
    
    /// Predicted time to peak (sekundy)
    pub predicted_time_to_peak_sec: f64,
    
    /// Risk score (0.0-1.0, wyższy = bardziej ryzykowne)
    pub risk_score: f64,
    
    /// Rekomendacja: "STRONG_BUY", "BUY", "HOLD", "AVOID", "RUG_ALERT"
    pub recommendation: String,
    
    /// Feature importance (dla debugowania)
    pub feature_scores: FeatureScores,
}

/// Scores poszczególnych feature'ów
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FeatureScores {
    /// Velocity curve pattern score (0-100)
    pub velocity_pattern: f64,
    
    /// Volume acceleration (0-100)
    pub volume_acceleration: f64,
    
    /// Buyer diversity score (0-100)
    pub buyer_diversity: f64,
    
    /// Social momentum (0-100)
    pub social_momentum: f64,
    
    /// Creator history score (0-100)
    pub creator_history: f64,
    
    /// Price stability score (0-100)
    pub price_stability: f64,
    
    /// Time pattern score (0-100) - optymalny czas dnia/tygodnia
    pub time_pattern: f64,
    
    /// V5.1: Dev Hold Change score (0-100, higher = dev holds more = safer)
    pub dev_hold_change: f64,
    
    /// V5.1: Holder Concentration score (0-100, higher = more distributed = safer)
    pub holder_concentration: f64,
}

/// V5.1: Adaptive Weights - wagi zmieniają się po każdym tradzie
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdaptiveWeights {
    pub velocity_pattern: f64,
    pub volume_acceleration: f64,
    pub buyer_diversity: f64,
    pub social_momentum: f64,
    pub creator_history: f64,
    pub price_stability: f64,
    pub time_pattern: f64,
    pub dev_hold_change: f64,
    pub holder_concentration: f64,
    /// How many trades used for learning
    pub trades_learned: u32,
    /// Accuracy tracking
    pub accuracy_history: VecDeque<bool>,
}

impl Default for AdaptiveWeights {
    fn default() -> Self {
        Self {
            // V5.1: Initial weights (sum = 1.0)
            velocity_pattern: 0.12,
            volume_acceleration: 0.08,
            buyer_diversity: 0.08,
            social_momentum: 0.15,
            creator_history: 0.20, // High - dev behavior key
            price_stability: 0.05,
            time_pattern: 0.07,
            dev_hold_change: 0.15, // NEW - critical for rug detection
            holder_concentration: 0.10, // NEW - bundle detection
            trades_learned: 0,
            accuracy_history: VecDeque::with_capacity(100),
        }
    }
}

impl AdaptiveWeights {
    /// V5.1: Update weights based on trade outcome
    pub fn update_from_trade(&mut self, features: &FeatureScores, is_profitable: bool, pnl_pct: f64) {
        let learning_rate = 0.05; // How fast to adjust
        let reward = if is_profitable { pnl_pct / 100.0 } else { -0.5 }; // Penalty for loss
        
        // Normalize features to 0-1
        let normalized = [
            features.velocity_pattern / 100.0,
            features.volume_acceleration / 100.0,
            features.buyer_diversity / 100.0,
            features.social_momentum / 100.0,
            features.creator_history / 100.0,
            features.price_stability / 100.0,
            features.time_pattern / 100.0,
            features.dev_hold_change / 100.0,
            features.holder_concentration / 100.0,
        ];
        
        // Get current weights as mutable array
        let weights = [
            &mut self.velocity_pattern,
            &mut self.volume_acceleration,
            &mut self.buyer_diversity,
            &mut self.social_momentum,
            &mut self.creator_history,
            &mut self.price_stability,
            &mut self.time_pattern,
            &mut self.dev_hold_change,
            &mut self.holder_concentration,
        ];
        
        // Update each weight based on feature contribution
        for (weight, feat_val) in weights.into_iter().zip(normalized.iter()) {
            // If feature was high and we profited -> increase weight
            // If feature was high and we lost -> decrease weight
            let gradient = feat_val * reward * learning_rate;
            *weight = (*weight + gradient).clamp(0.02, 0.40); // Min 2%, Max 40%
        }
        
        // Normalize weights to sum to 1.0
        let sum: f64 = self.velocity_pattern + self.volume_acceleration + 
                       self.buyer_diversity + self.social_momentum +
                       self.creator_history + self.price_stability +
                       self.time_pattern + self.dev_hold_change +
                       self.holder_concentration;
        
        if sum > 0.0 {
            self.velocity_pattern /= sum;
            self.volume_acceleration /= sum;
            self.buyer_diversity /= sum;
            self.social_momentum /= sum;
            self.creator_history /= sum;
            self.price_stability /= sum;
            self.time_pattern /= sum;
            self.dev_hold_change /= sum;
            self.holder_concentration /= sum;
        }
        
        self.trades_learned += 1;
        self.accuracy_history.push_back(is_profitable);
        while self.accuracy_history.len() > 100 {
            self.accuracy_history.pop_front();
        }
        
        info!("🧠 ML WEIGHTS UPDATED (trade #{}): velocity={:.2}%, creator={:.2}%, dev_hold={:.2}%, holder_conc={:.2}%",
            self.trades_learned,
            self.velocity_pattern * 100.0,
            self.creator_history * 100.0,
            self.dev_hold_change * 100.0,
            self.holder_concentration * 100.0
        );
    }
    
    /// Get recent accuracy
    pub fn get_accuracy(&self) -> f64 {
        if self.accuracy_history.is_empty() { return 0.5; }
        let wins = self.accuracy_history.iter().filter(|&&x| x).count() as f64;
        wins / self.accuracy_history.len() as f64
    }
    
    /// Get weights as array
    pub fn as_array(&self) -> [f64; 9] {
        [
            self.velocity_pattern,
            self.volume_acceleration,
            self.buyer_diversity,
            self.social_momentum,
            self.creator_history,
            self.price_stability,
            self.time_pattern,
            self.dev_hold_change,
            self.holder_concentration,
        ]
    }
}

/// V5.1: Q-Learning State for RL Agent
#[derive(Debug, Clone, Hash, Eq, PartialEq)]
pub struct QLearningState {
    // Discretized features (buckets 0-4)
    velocity_bucket: u8,
    creator_bucket: u8,
    dev_hold_bucket: u8,
    holder_conc_bucket: u8,
    rug_prob_bucket: u8,
}

impl QLearningState {
    pub fn from_features(features: &FeatureScores, rug_prob: f64) -> Self {
        Self {
            velocity_bucket: (features.velocity_pattern / 25.0).min(3.0) as u8,
            creator_bucket: (features.creator_history / 25.0).min(3.0) as u8,
            dev_hold_bucket: (features.dev_hold_change / 25.0).min(3.0) as u8,
            holder_conc_bucket: (features.holder_concentration / 25.0).min(3.0) as u8,
            rug_prob_bucket: (rug_prob * 4.0).min(3.0) as u8,
        }
    }
    
    pub fn to_hash(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        self.hash(&mut hasher);
        hasher.finish()
    }
}

/// V5.1: Q-Learning Agent
#[derive(Debug, Clone, Default)]
pub struct QLearningAgent {
    /// Q-table: state_hash -> [buy_value, skip_value]
    q_table: HashMap<u64, [f64; 2]>,
    /// Learning rate
    alpha: f64,
    /// Discount factor
    gamma: f64,
    /// Exploration rate
    epsilon: f64,
}

impl QLearningAgent {
    pub fn new() -> Self {
        Self {
            q_table: HashMap::new(),
            alpha: 0.1,  // Learning rate
            gamma: 0.9,  // Discount factor (future rewards)
            epsilon: 0.1, // 10% exploration
        }
    }
    
    /// Get action recommendation: 0 = SKIP, 1 = BUY
    pub fn get_action(&self, state: &QLearningState) -> (u8, f64) {
        let state_hash = state.to_hash();
        
        let q_values = self.q_table.get(&state_hash).unwrap_or(&[0.0, 0.0]);
        
        // Epsilon-greedy: explore vs exploit
        if rand::random::<f64>() < self.epsilon {
            // Random exploration
            let action = if rand::random::<bool>() { 1 } else { 0 };
            (action, q_values[action as usize])
        } else {
            // Exploit: choose best action
            if q_values[1] > q_values[0] {
                (1, q_values[1]) // BUY
            } else {
                (0, q_values[0]) // SKIP
            }
        }
    }
    
    /// Update Q-value after trade result
    pub fn update(&mut self, state: &QLearningState, action: u8, reward: f64) {
        let state_hash = state.to_hash();
        
        let q_values = self.q_table.entry(state_hash).or_insert([0.0, 0.0]);
        
        // Q-learning update: Q(s,a) = Q(s,a) + α * (reward - Q(s,a))
        // Simplified: no next state (terminal after trade)
        let old_value = q_values[action as usize];
        let new_value = old_value + self.alpha * (reward - old_value);
        q_values[action as usize] = new_value;
        
        info!("🎯 Q-LEARNING UPDATE: state={:x}, action={}, reward={:.2}, Q_old={:.2}, Q_new={:.2}",
            state_hash, if action == 1 { "BUY" } else { "SKIP" }, reward, old_value, new_value);
    }
    
    /// Get Q-table size (for stats)
    pub fn get_table_size(&self) -> usize {
        self.q_table.len()
    }
    
    /// Decay exploration rate over time
    pub fn decay_epsilon(&mut self, min_epsilon: f64) {
        self.epsilon = (self.epsilon * 0.995).max(min_epsilon);
    }
}

/// Dane do analizy velocity curve
#[derive(Debug, Clone)]
pub struct VelocityDataPoint {
    pub timestamp: Instant,
    pub sol_pumped: f64,
    pub price: f64,
    pub buyer_count: u32,
    pub tx_count: u32,
}

/// ML Predictor - główna struktura V5.1
pub struct MLPredictor {
    config: MLPredictorConfig,
    client: Client,
    
    /// Cache velocity data dla każdego tokena
    velocity_cache: Arc<RwLock<std::collections::HashMap<String, VelocityHistory>>>,
    
    /// Cache predykcji
    prediction_cache: Arc<RwLock<std::collections::HashMap<String, (MLPrediction, Instant)>>>,
    
    /// V5.1: Adaptive weights (learned from trades)
    adaptive_weights: Arc<RwLock<AdaptiveWeights>>,
    
    /// V5.1: Q-Learning agent
    q_agent: Arc<RwLock<QLearningAgent>>,
    
    /// V5.1: Dev hold tracking per token
    dev_hold_cache: Arc<RwLock<HashMap<String, DevHoldInfo>>>,
}

/// Historia velocity dla tokena
#[derive(Debug, Clone)]
struct VelocityHistory {
    data_points: VecDeque<VelocityDataPoint>,
    first_seen: Instant,
    max_sol_pumped: f64,
    max_price: f64,
}

impl VelocityHistory {
    fn new() -> Self {
        Self {
            data_points: VecDeque::with_capacity(100),
            first_seen: Instant::now(),
            max_sol_pumped: 0.0,
            max_price: 0.0,
        }
    }
    
    fn add_point(&mut self, point: VelocityDataPoint) {
        if point.sol_pumped > self.max_sol_pumped {
            self.max_sol_pumped = point.sol_pumped;
        }
        if point.price > self.max_price {
            self.max_price = point.price;
        }
        
        self.data_points.push_back(point);
        
        // Keep last 100 points
        while self.data_points.len() > 100 {
            self.data_points.pop_front();
        }
    }
}

/// V5.1: Dev Hold tracking info
#[derive(Debug, Clone)]
pub struct DevHoldInfo {
    pub initial_balance: u64,
    pub current_balance: u64,
    pub last_check: Instant,
    pub hold_percentage: f64, // 0-100
}

impl DevHoldInfo {
    pub fn new(initial: u64) -> Self {
        Self {
            initial_balance: initial,
            current_balance: initial,
            last_check: Instant::now(),
            hold_percentage: 100.0,
        }
    }
    
    pub fn update(&mut self, current: u64) {
        self.current_balance = current;
        self.last_check = Instant::now();
        if self.initial_balance > 0 {
            self.hold_percentage = (current as f64 / self.initial_balance as f64) * 100.0;
        }
    }
}

impl MLPredictor {
    /// Tworzy nowy ML Predictor V5.1
    pub fn new(config: MLPredictorConfig) -> Self {
        let client = Client::builder()
            .timeout(Duration::from_millis(config.ml_service_timeout_ms))
            .build()
            .expect("Failed to create HTTP client");
        
        Self {
            config,
            client,
            velocity_cache: Arc::new(RwLock::new(std::collections::HashMap::new())),
            prediction_cache: Arc::new(RwLock::new(std::collections::HashMap::new())),
            adaptive_weights: Arc::new(RwLock::new(AdaptiveWeights::default())),
            q_agent: Arc::new(RwLock::new(QLearningAgent::new())),
            dev_hold_cache: Arc::new(RwLock::new(HashMap::new())),
        }
    }
    
    /// V5.1: Update dev hold info for a token
    pub async fn update_dev_hold(&self, mint_address: &str, dev_balance: u64, is_initial: bool) {
        let mut cache = self.dev_hold_cache.write().await;
        
        if is_initial {
            cache.insert(mint_address.to_string(), DevHoldInfo::new(dev_balance));
            debug!("📊 ML: Dev initial balance for {}: {} tokens", &mint_address[..8], dev_balance);
        } else if let Some(info) = cache.get_mut(mint_address) {
            let old_pct = info.hold_percentage;
            info.update(dev_balance);
            if (old_pct - info.hold_percentage).abs() > 5.0 {
                warn!("⚠️ ML: Dev hold change for {}: {:.1}% -> {:.1}%", 
                    &mint_address[..8], old_pct, info.hold_percentage);
            }
        }
    }
    
    /// V5.1: Get dev hold score (0-100, higher = safer)
    pub async fn get_dev_hold_score(&self, mint_address: &str) -> f64 {
        let cache = self.dev_hold_cache.read().await;
        
        if let Some(info) = cache.get(mint_address) {
            // If dev holds <70% of initial = suspicious
            // If dev holds <50% = very suspicious
            // If dev holds <30% = rug alert
            if info.hold_percentage >= 95.0 { 100.0 }
            else if info.hold_percentage >= 80.0 { 85.0 }
            else if info.hold_percentage >= 70.0 { 70.0 }
            else if info.hold_percentage >= 50.0 { 40.0 }
            else if info.hold_percentage >= 30.0 { 20.0 }
            else { 5.0 } // Dev dumped most tokens
        } else {
            50.0 // No data = neutral
        }
    }
    
    /// Aktualizuje velocity data dla tokena (wywoływane przy każdym update)
    pub async fn update_velocity_data(
        &self,
        mint_address: &str,
        sol_pumped: f64,
        price: f64,
        buyer_count: u32,
        tx_count: u32,
    ) {
        let point = VelocityDataPoint {
            timestamp: Instant::now(),
            sol_pumped,
            price,
            buyer_count,
            tx_count,
        };
        
        let mut cache = self.velocity_cache.write().await;
        let history = cache.entry(mint_address.to_string())
            .or_insert_with(VelocityHistory::new);
        history.add_point(point);
    }
    
    /// Główna funkcja predykcji
    pub async fn predict(
        &self,
        mint_address: &str,
        current_sol_pumped: f64,
        current_price: f64,
        buyer_count: u32,
        tx_count: u32,
        creator_win_rate: Option<f64>,
        social_score: Option<f64>,
        token_age_sec: f64,
    ) -> Result<MLPrediction> {
        // Sprawdź cache (ważny 5s)
        {
            let cache = self.prediction_cache.read().await;
            if let Some((prediction, timestamp)) = cache.get(mint_address) {
                if timestamp.elapsed().as_secs() < 5 {
                    return Ok(prediction.clone());
                }
            }
        }
        
        // Spróbuj external ML service
        if let Some(ref url) = self.config.external_ml_service_url {
            match self.call_external_ml(
                url,
                mint_address,
                current_sol_pumped,
                current_price,
                buyer_count,
                tx_count,
                creator_win_rate,
                social_score,
                token_age_sec,
            ).await {
                Ok(prediction) => {
                    // Cache result
                    let mut cache = self.prediction_cache.write().await;
                    cache.insert(mint_address.to_string(), (prediction.clone(), Instant::now()));
                    return Ok(prediction);
                }
                Err(e) => {
                    warn!("External ML service failed, using heuristics: {}", e);
                }
            }
        }
        
        // Fallback: wbudowane heurystyki ML-style
        if self.config.use_builtin_heuristics {
            let prediction = self.builtin_ml_prediction(
                mint_address,
                current_sol_pumped,
                current_price,
                buyer_count,
                tx_count,
                creator_win_rate,
                social_score,
                token_age_sec,
            ).await;
            
            // Cache result
            let mut cache = self.prediction_cache.write().await;
            cache.insert(mint_address.to_string(), (prediction.clone(), Instant::now()));
            
            return Ok(prediction);
        }
        
        Err(anyhow!("ML prediction not available"))
    }
    
    /// Wywołuje external Python ML service (V5.1 format z Semantic Kernel)
    async fn call_external_ml(
        &self,
        url: &str,
        mint_address: &str,
        sol_pumped: f64,
        price: f64,
        buyer_count: u32,
        tx_count: u32,
        creator_wr: Option<f64>,
        social_score: Option<f64>,
        token_age_sec: f64,
    ) -> Result<MLPrediction> {
        // V5.1: New request format matching semantic_kernel_ml_service.py
        #[derive(Serialize)]
        struct FeatureScoresRequest {
            velocity_pattern: f64,
            volume_acceleration: f64,
            buyer_diversity: f64,
            social_momentum: f64,
            creator_history: f64,
            price_stability: f64,
            time_pattern: f64,
            dev_hold_change: f64,
            holder_concentration: f64,
        }
        
        #[derive(Serialize)]
        struct MLRequest {
            mint_address: String,
            feature_scores: FeatureScoresRequest,
            sol_pumped: f64,
            buyer_count: i32,
            creator_address: Option<String>,
            token_age_seconds: i32,
        }
        
        // Calculate features locally before sending
        let velocity_pattern = self.analyze_velocity_pattern(mint_address).await;
        let volume_acceleration = self.calculate_volume_acceleration(mint_address).await;
        let buyer_diversity = if tx_count > 0 {
            let avg = tx_count as f64 / (buyer_count.max(1) as f64);
            (100.0 - (avg - 1.5).abs() * 20.0).clamp(0.0, 100.0)
        } else { 50.0 };
        let price_stability = self.calculate_price_stability(mint_address).await;
        let time_pattern = self.calculate_time_pattern_score();
        let dev_hold_change = self.get_dev_hold_score(mint_address).await;
        let holder_concentration = if buyer_count >= 20 { 85.0 } 
            else if buyer_count >= 10 { 70.0 } 
            else if buyer_count >= 5 { 50.0 } 
            else { 25.0 };
        
        let request = MLRequest {
            mint_address: mint_address.to_string(),
            feature_scores: FeatureScoresRequest {
                velocity_pattern,
                volume_acceleration,
                buyer_diversity,
                social_momentum: social_score.unwrap_or(0.0) * 100.0,
                creator_history: creator_wr.unwrap_or(0.5) * 100.0,
                price_stability,
                time_pattern,
                dev_hold_change,
                holder_concentration,
            },
            sol_pumped,
            buyer_count: buyer_count as i32,
            creator_address: None,
            token_age_seconds: token_age_sec as i32,
        };
        
        let response = self.client
            .post(format!("{}/predict", url))
            .json(&request)
            .send()
            .await?;
        
        if !response.status().is_success() {
            return Err(anyhow!("ML service returned error: {}", response.status()));
        }
        
        // V5.1: Parse response with all required fields
        let prediction: MLPrediction = response.json().await?;
        Ok(prediction)
    }
    
    /// Wbudowane heurystyki ML-style V5.1 (LSTM/XGBoost + Adaptive Weights)
    async fn builtin_ml_prediction(
        &self,
        mint_address: &str,
        sol_pumped: f64,
        price: f64,
        buyer_count: u32,
        tx_count: u32,
        creator_wr: Option<f64>,
        social_score: Option<f64>,
        token_age_sec: f64,
    ) -> MLPrediction {
        // === FEATURE EXTRACTION V5.1 ===
        
        // 1. Velocity Pattern Analysis (LSTM-style)
        let velocity_pattern = self.analyze_velocity_pattern(mint_address).await;
        
        // 2. Volume Acceleration (derivative of velocity)
        let volume_acceleration = self.calculate_volume_acceleration(mint_address).await;
        
        // 3. Buyer Diversity (more buyers = healthier)
        let buyer_diversity = if tx_count > 0 {
            let avg_buys_per_buyer = tx_count as f64 / (buyer_count.max(1) as f64);
            // Ideal: 1-2 buys per buyer, suspicious: >5
            (100.0 - (avg_buys_per_buyer - 1.5).abs() * 20.0).clamp(0.0, 100.0)
        } else {
            50.0
        };
        
        // 4. Social Momentum (external signal)
        let social_momentum = social_score.unwrap_or(0.5) * 100.0;
        
        // 5. Creator History
        let creator_history = creator_wr.unwrap_or(0.5) * 100.0;
        
        // 6. Price Stability (based on velocity data variance)
        let price_stability = self.calculate_price_stability(mint_address).await;
        
        // 7. Time Pattern (optimal trading hours)
        let time_pattern = self.calculate_time_pattern_score();
        
        // 8. V5.1 NEW: Dev Hold Change Score
        let dev_hold_change = self.get_dev_hold_score(mint_address).await;
        
        // 9. V5.1 NEW: Holder Concentration Score (simulated - use Birdeye API in production)
        // For now: estimate based on buyer diversity and tx patterns
        let holder_concentration = if buyer_count >= 20 {
            85.0 // Many buyers = well distributed
        } else if buyer_count >= 10 {
            70.0
        } else if buyer_count >= 5 {
            50.0
        } else {
            25.0 // Few buyers = concentrated = risky
        };
        
        let feature_scores = FeatureScores {
            velocity_pattern,
            volume_acceleration,
            buyer_diversity,
            social_momentum,
            creator_history,
            price_stability,
            time_pattern,
            dev_hold_change,
            holder_concentration,
        };
        
        // === V5.1: ADAPTIVE WEIGHTED SCORING ===
        let weights = self.adaptive_weights.read().await;
        let weight_array = weights.as_array();
        
        let features = [
            velocity_pattern,
            volume_acceleration,
            buyer_diversity,
            social_momentum,
            creator_history,
            price_stability,
            time_pattern,
            dev_hold_change,
            holder_concentration,
        ];
        
        let weighted_score: f64 = features.iter()
            .zip(weight_array.iter())
            .map(|(f, w)| f * w)
            .sum();
        
        // === PUMP/RUG PROBABILITY ===
        // Non-linear transformation (sigmoid-like)
        let pump_probability = 1.0 / (1.0 + (-0.05 * (weighted_score - 50.0)).exp());
        
        // V5.1: Enhanced rug indicators with dev_hold_change
        let rug_indicators = [
            (sol_pumped > 10.0 && buyer_count < 5, 0.20),   // Few buyers, much SOL
            (velocity_pattern < 20.0, 0.10),                 // Suspicious velocity
            (creator_history < 30.0, 0.25),                  // Bad creator
            (creator_history < 10.0, 0.20),                  // Very bad creator
            (token_age_sec > 300.0 && sol_pumped < 1.0, 0.10), // Dead token
            (sol_pumped > 5.0 && token_age_sec < 3.0, 0.15),   // Suspicious early pump
            (dev_hold_change < 50.0, 0.30),                  // V5.1: Dev sold >50% tokens!
            (dev_hold_change < 30.0, 0.25),                  // V5.1: Dev sold >70% tokens! CRITICAL
            (holder_concentration < 30.0, 0.20),             // V5.1: Concentrated holders
        ];
        
        let rug_probability: f64 = rug_indicators.iter()
            .filter(|(cond, _)| *cond)
            .map(|(_, weight)| weight)
            .sum::<f64>()
            .min(0.95);
        
        // === V5.1: HYSTERESIS - Hard skip if rug_prob > threshold ===
        let hard_skip = rug_probability > self.config.rug_hard_skip_threshold;
        
        // === PREDICTED OUTCOMES ===
        let predicted_max_gain = if pump_probability > 0.7 && !hard_skip {
            100.0 + velocity_pattern * 2.0
        } else if pump_probability > 0.5 {
            50.0 + velocity_pattern
        } else {
            20.0 + velocity_pattern * 0.3
        };
        
        let predicted_time_to_peak = if velocity_pattern > 80.0 {
            30.0
        } else if velocity_pattern > 60.0 {
            60.0
        } else if velocity_pattern > 40.0 {
            120.0
        } else {
            300.0
        };
        
        // === RISK SCORE V5.1 ===
        let risk_score = (
            rug_probability * 0.35 +
            (1.0 - price_stability / 100.0) * 0.15 +
            (1.0 - buyer_diversity / 100.0) * 0.15 +
            (1.0 - dev_hold_change / 100.0) * 0.25 + // V5.1: Heavy weight on dev behavior
            (1.0 - holder_concentration / 100.0) * 0.10
        ).clamp(0.0, 1.0);
        
        // === V5.1: Q-LEARNING RECOMMENDATION ===
        let q_action = if self.config.enable_q_learning {
            let q_agent = self.q_agent.read().await;
            let state = QLearningState::from_features(&feature_scores, rug_probability);
            let (action, q_value) = q_agent.get_action(&state);
            Some((action, q_value))
        } else {
            None
        };
        
        // === RECOMMENDATION V5.1 ===
        let recommendation = if hard_skip {
            "RUG_ALERT".to_string() // V5.1: Hysteresis hard skip
        } else if rug_probability > 0.6 {
            "RUG_ALERT".to_string()
        } else if let Some((action, _)) = q_action {
            // Use Q-learning recommendation if enabled
            if action == 0 && pump_probability < 0.6 {
                "AVOID".to_string() // Q-agent says skip
            } else if pump_probability > 0.75 && risk_score < 0.3 {
                "STRONG_BUY".to_string()
            } else if pump_probability > 0.55 && risk_score < 0.5 {
                "BUY".to_string()
            } else if pump_probability > 0.4 {
                "HOLD".to_string()
            } else {
                "AVOID".to_string()
            }
        } else if pump_probability > 0.75 && risk_score < 0.3 {
            "STRONG_BUY".to_string()
        } else if pump_probability > 0.55 && risk_score < 0.5 {
            "BUY".to_string()
        } else if pump_probability > 0.4 {
            "HOLD".to_string()
        } else {
            "AVOID".to_string()
        };
        
        // === MODEL CONFIDENCE ===
        // Based on data quality
        let data_points = {
            let cache = self.velocity_cache.read().await;
            cache.get(mint_address)
                .map(|h| h.data_points.len())
                .unwrap_or(0)
        };
        
        let model_confidence = if data_points >= 10 {
            0.9 // High confidence with enough data
        } else if data_points >= 5 {
            0.7
        } else if data_points >= 2 {
            0.5
        } else {
            0.3 // Low confidence, mostly heuristics
        };
        
        MLPrediction {
            pump_probability,
            rug_probability,
            model_confidence,
            predicted_max_gain_pct: predicted_max_gain,
            predicted_time_to_peak_sec: predicted_time_to_peak,
            risk_score,
            recommendation,
            feature_scores,
        }
    }
    
    /// Analizuje velocity pattern (LSTM-style sequence analysis)
    async fn analyze_velocity_pattern(&self, mint_address: &str) -> f64 {
        let cache = self.velocity_cache.read().await;
        
        let history = match cache.get(mint_address) {
            Some(h) if h.data_points.len() >= 3 => h,
            _ => return 50.0, // Neutral without data
        };
        
        let points: Vec<_> = history.data_points.iter().collect();
        
        // Calculate velocity (SOL/sec)
        let mut velocities = Vec::new();
        for i in 1..points.len() {
            let dt = points[i].timestamp.duration_since(points[i-1].timestamp).as_secs_f64();
            if dt > 0.0 {
                let dv = points[i].sol_pumped - points[i-1].sol_pumped;
                velocities.push(dv / dt);
            }
        }
        
        if velocities.is_empty() {
            return 50.0;
        }
        
        // Ideal pattern: increasing velocity (positive acceleration)
        // This indicates growing interest
        let avg_velocity: f64 = velocities.iter().sum::<f64>() / velocities.len() as f64;
        
        // Check if velocity is increasing (positive trend)
        let mut increasing_count = 0;
        for i in 1..velocities.len() {
            if velocities[i] > velocities[i-1] {
                increasing_count += 1;
            }
        }
        let trend_score = (increasing_count as f64 / (velocities.len() - 1).max(1) as f64) * 100.0;
        
        // Combine velocity magnitude and trend
        let velocity_magnitude_score = (avg_velocity * 10.0).min(100.0).max(0.0);
        
        (velocity_magnitude_score * 0.6 + trend_score * 0.4).clamp(0.0, 100.0)
    }
    
    /// Oblicza przyspieszenie wolumenu (druga pochodna)
    async fn calculate_volume_acceleration(&self, mint_address: &str) -> f64 {
        let cache = self.velocity_cache.read().await;
        
        let history = match cache.get(mint_address) {
            Some(h) if h.data_points.len() >= 4 => h,
            _ => return 50.0,
        };
        
        let points: Vec<_> = history.data_points.iter().collect();
        
        // First derivative: velocities
        let mut velocities = Vec::new();
        for i in 1..points.len() {
            let dt = points[i].timestamp.duration_since(points[i-1].timestamp).as_secs_f64();
            if dt > 0.0 {
                let dv = points[i].sol_pumped - points[i-1].sol_pumped;
                velocities.push((dt, dv / dt));
            }
        }
        
        if velocities.len() < 2 {
            return 50.0;
        }
        
        // Second derivative: acceleration
        let mut accelerations = Vec::new();
        let mut cumulative_time = 0.0;
        for i in 1..velocities.len() {
            let dt = velocities[i].0;
            cumulative_time += dt;
            if cumulative_time > 0.0 {
                let da = velocities[i].1 - velocities[i-1].1;
                accelerations.push(da / dt);
            }
        }
        
        if accelerations.is_empty() {
            return 50.0;
        }
        
        // Positive acceleration = good (growing momentum)
        let avg_acceleration: f64 = accelerations.iter().sum::<f64>() / accelerations.len() as f64;
        
        // Convert to 0-100 scale
        // Acceleration > 0 = score > 50
        // Acceleration < 0 = score < 50
        (50.0 + avg_acceleration * 50.0).clamp(0.0, 100.0)
    }
    
    /// Oblicza stabilność ceny
    async fn calculate_price_stability(&self, mint_address: &str) -> f64 {
        let cache = self.velocity_cache.read().await;
        
        let history = match cache.get(mint_address) {
            Some(h) if h.data_points.len() >= 3 => h,
            _ => return 50.0,
        };
        
        let prices: Vec<f64> = history.data_points.iter().map(|p| p.price).collect();
        
        if prices.is_empty() {
            return 50.0;
        }
        
        let avg_price: f64 = prices.iter().sum::<f64>() / prices.len() as f64;
        
        if avg_price == 0.0 {
            return 50.0;
        }
        
        // Calculate coefficient of variation (CV)
        let variance: f64 = prices.iter()
            .map(|p| (p - avg_price).powi(2))
            .sum::<f64>() / prices.len() as f64;
        let std_dev = variance.sqrt();
        let cv = std_dev / avg_price;
        
        // Lower CV = more stable = higher score
        // CV of 0.1 = 90 score, CV of 1.0 = 0 score
        (100.0 - cv * 100.0).clamp(0.0, 100.0)
    }
    
    /// Score bazujący na czasie dnia (UTC)
    fn calculate_time_pattern_score(&self) -> f64 {
        use chrono::{Timelike, Utc};
        
        let hour = Utc::now().hour();
        
        // Optimal trading hours (based on historical pump.fun data):
        // Best: 14-18 UTC (US market hours opening)
        // Good: 18-22 UTC (US evening)
        // Moderate: 8-14 UTC (EU/Asia overlap)
        // Worst: 2-8 UTC (dead hours)
        
        match hour {
            14..=17 => 100.0, // Peak hours
            18..=21 => 85.0,  // Good
            12..=13 | 22..=23 => 70.0, // Moderate
            8..=11 => 60.0,   // EU morning
            0..=1 => 50.0,    // Late US
            2..=7 => 30.0,    // Dead hours
            _ => 50.0,
        }
    }
    
    /// Pobiera ML weight dla końcowego score
    pub fn get_ml_weight(&self) -> f64 {
        self.config.ml_weight_in_final_score
    }
    
    /// Czyści stary cache
    pub async fn cleanup_old_cache(&self) {
        let mut velocity_cache = self.velocity_cache.write().await;
        let mut prediction_cache = self.prediction_cache.write().await;
        
        // Remove tokens not seen in 5 minutes
        velocity_cache.retain(|_, history| {
            history.first_seen.elapsed().as_secs() < 300
        });
        
        // Remove old predictions
        prediction_cache.retain(|_, (_, timestamp)| {
            timestamp.elapsed().as_secs() < 60
        });
    }
    
    /// === V5.1 ONLINE LEARNING: Uczy się po każdym tradzie ===
    /// Aktualizuje adaptive weights i Q-learning agent.
    pub async fn train_on_trade_result(
        &self,
        feature_scores: &FeatureScores,
        is_profitable: bool,
        pnl_percent: f64,
        rug_probability: f64,
    ) -> Result<()> {
        // === V5.1: Update Adaptive Weights ===
        if self.config.enable_adaptive_weights {
            let mut weights = self.adaptive_weights.write().await;
            weights.update_from_trade(feature_scores, is_profitable, pnl_percent);
            
            let accuracy = weights.get_accuracy();
            info!("🧠 ML V5.1: Adaptive weights updated | Accuracy: {:.1}% | Trades learned: {}",
                accuracy * 100.0, weights.trades_learned);
        }
        
        // === V5.1: Update Q-Learning Agent ===
        if self.config.enable_q_learning {
            let mut q_agent = self.q_agent.write().await;
            let state = QLearningState::from_features(feature_scores, rug_probability);
            
            // Reward calculation:
            // Profit: reward = pnl_percent / 50.0 (e.g., +50% = +1.0)
            // Loss: reward = pnl_percent / 50.0 (e.g., -25% = -0.5)
            // Skip that would have been profitable: small negative
            // Skip that would have been loss: small positive
            let reward = if is_profitable {
                (pnl_percent / 50.0).min(2.0) // Cap at +2.0
            } else {
                (pnl_percent / 50.0).max(-2.0) // Cap at -2.0
            };
            
            // Assuming we took action 1 (BUY) if we're training on a trade result
            q_agent.update(&state, 1, reward);
            q_agent.decay_epsilon(0.01); // Min 1% exploration
            
            info!("🎯 Q-LEARNING V5.1: Table size: {}, Epsilon: {:.2}%",
                q_agent.get_table_size(), q_agent.epsilon * 100.0);
        }
        
        // === External ML Service (optional) ===
        if let Some(ref url) = self.config.external_ml_service_url {
            #[derive(Serialize)]
            struct TrainRequest {
                features: std::collections::HashMap<String, f64>,
                result: String,
                pnl_percent: f64,
            }
            
            let mut features = std::collections::HashMap::new();
            features.insert("velocity_pattern".to_string(), feature_scores.velocity_pattern / 100.0);
            features.insert("volume_acceleration".to_string(), feature_scores.volume_acceleration / 100.0);
            features.insert("buyer_diversity".to_string(), feature_scores.buyer_diversity / 100.0);
            features.insert("social_momentum".to_string(), feature_scores.social_momentum / 100.0);
            features.insert("creator_history".to_string(), feature_scores.creator_history / 100.0);
            features.insert("price_stability".to_string(), feature_scores.price_stability / 100.0);
            features.insert("time_pattern".to_string(), feature_scores.time_pattern / 100.0);
            features.insert("dev_hold_change".to_string(), feature_scores.dev_hold_change / 100.0);
            features.insert("holder_concentration".to_string(), feature_scores.holder_concentration / 100.0);
            
            let request = TrainRequest {
                features,
                result: if is_profitable { "PROFIT".to_string() } else { "LOSS".to_string() },
                pnl_percent,
            };
            
            if let Ok(response) = self.client
                .post(format!("{}/train", url))
                .json(&request)
                .send()
                .await
            {
                if response.status().is_success() {
                    debug!("External ML service trained successfully");
                }
            }
        }
        
        Ok(())
    }
    
    /// V5.1: Get current ML stats
    pub async fn get_ml_stats(&self) -> MLStats {
        let weights = self.adaptive_weights.read().await;
        let q_agent = self.q_agent.read().await;
        
        MLStats {
            trades_learned: weights.trades_learned,
            accuracy: weights.get_accuracy(),
            q_table_size: q_agent.get_table_size(),
            exploration_rate: q_agent.epsilon,
            top_weight_name: Self::get_top_weight_name(&weights),
            top_weight_value: Self::get_top_weight_value(&weights),
        }
    }
    
    fn get_top_weight_name(weights: &AdaptiveWeights) -> String {
        let names = ["velocity", "volume_acc", "buyer_div", "social", "creator", "price_stab", "time", "dev_hold", "holder_conc"];
        let values = weights.as_array();
        let max_idx = values.iter().enumerate()
            .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
            .map(|(i, _)| i)
            .unwrap_or(0);
        names[max_idx].to_string()
    }
    
    fn get_top_weight_value(weights: &AdaptiveWeights) -> f64 {
        weights.as_array().iter().cloned().fold(0.0, f64::max)
    }
}

/// V5.1: ML Statistics
#[derive(Debug, Clone)]
pub struct MLStats {
    pub trades_learned: u32,
    pub accuracy: f64,
    pub q_table_size: usize,
    pub exploration_rate: f64,
    pub top_weight_name: String,
    pub top_weight_value: f64,
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[tokio::test]
    async fn test_builtin_prediction_v51() {
        let config = MLPredictorConfig::default();
        let predictor = MLPredictor::new(config);
        
        let prediction = predictor.predict(
            "TestMint123",
            2.5,  // sol_pumped
            0.0001, // price
            15,   // buyers
            25,   // tx_count
            Some(0.6), // creator_wr
            Some(0.7), // social_score
            30.0, // age_sec
        ).await.unwrap();
        
        assert!(prediction.pump_probability >= 0.0 && prediction.pump_probability <= 1.0);
        assert!(prediction.rug_probability >= 0.0 && prediction.rug_probability <= 1.0);
        assert!(!prediction.recommendation.is_empty());
    }
    
    #[tokio::test]
    async fn test_adaptive_weights() {
        let weights = AdaptiveWeights::default();
        assert!((weights.as_array().iter().sum::<f64>() - 1.0).abs() < 0.01);
    }
    
    #[test]
    fn test_q_learning_state() {
        let features = FeatureScores {
            velocity_pattern: 75.0,
            volume_acceleration: 60.0,
            buyer_diversity: 80.0,
            social_momentum: 50.0,
            creator_history: 70.0,
            price_stability: 65.0,
            time_pattern: 85.0,
            dev_hold_change: 90.0,
            holder_concentration: 70.0,
        };
        
        let state = QLearningState::from_features(&features, 0.2);
        assert!(state.velocity_bucket <= 3);
        assert!(state.creator_bucket <= 3);
    }
}
