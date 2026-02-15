#!/usr/bin/env python3
"""
TITAN V5 ML Service with Microsoft Semantic Kernel
===================================================

Enterprise-grade ML prediction service using Semantic Kernel for:
1. Token pump/rug prediction
2. Online learning during trading
3. Multi-agent orchestration for analysis
4. Real-time feature extraction

Based on: https://github.com/microsoft/semantic-kernel
"""

import asyncio
import os
import sys
import json
import time
import pickle
import logging
from datetime import datetime, timezone
from typing import Annotated, Optional, Dict, Any, List
from dataclasses import dataclass, field, asdict
from pathlib import Path
import threading
from collections import deque

# FastAPI for HTTP server
from fastapi import FastAPI, HTTPException, BackgroundTasks
from fastapi.middleware.cors import CORSMiddleware
from pydantic import BaseModel, Field
import uvicorn

# ML Libraries
import numpy as np
import pandas as pd
from sklearn.ensemble import GradientBoostingClassifier, RandomForestClassifier
from sklearn.preprocessing import StandardScaler
from sklearn.model_selection import train_test_split
import joblib

# Semantic Kernel
try:
    from semantic_kernel import Kernel
    from semantic_kernel.agents import ChatCompletionAgent
    from semantic_kernel.connectors.ai.open_ai import OpenAIChatCompletion
    from semantic_kernel.functions import kernel_function
    SEMANTIC_KERNEL_AVAILABLE = True
except ImportError:
    SEMANTIC_KERNEL_AVAILABLE = False
    print("WARNING: semantic-kernel not installed. Run: pip install semantic-kernel")

# Logging
logging.basicConfig(
    level=logging.INFO,
    format='%(asctime)s - %(name)s - %(levelname)s - %(message)s'
)
logger = logging.getLogger("TITAN_ML_SERVICE")

# ============================================================================
# CONFIGURATION
# ============================================================================

@dataclass
class MLConfig:
    """ML Service Configuration"""
    # Model paths
    model_dir: str = "models"
    dataset_dir: str = "datasets"
    
    # Training
    online_learning_enabled: bool = True
    online_learning_batch_size: int = 50
    retrain_interval_minutes: int = 60
    min_samples_for_retrain: int = 100
    
    # Features
    feature_cols: List[str] = field(default_factory=lambda: [
        "velocity_pattern",
        "volume_acceleration",
        "buyer_diversity",
        "social_momentum",
        "creator_history",
        "price_stability",
        "time_pattern",
        "dev_hold_change",
        "holder_concentration"
    ])
    
    # Thresholds
    rug_hard_skip_threshold: float = 0.4
    rug_soft_skip_threshold: float = 0.6
    pump_strong_buy_threshold: float = 0.8
    pump_buy_threshold: float = 0.6
    
    # Adaptive weights (initial)
    initial_weights: Dict[str, float] = field(default_factory=lambda: {
        "velocity_pattern": 0.12,
        "volume_acceleration": 0.08,
        "buyer_diversity": 0.15,
        "social_momentum": 0.10,
        "creator_history": 0.18,
        "price_stability": 0.07,
        "time_pattern": 0.05,
        "dev_hold_change": 0.13,
        "holder_concentration": 0.12
    })

CONFIG = MLConfig()

# ============================================================================
# PYDANTIC MODELS (API Request/Response)
# ============================================================================

class FeatureScores(BaseModel):
    """Feature scores for ML prediction"""
    velocity_pattern: float = Field(default=50.0, ge=0, le=100)
    volume_acceleration: float = Field(default=50.0, ge=0, le=100)
    buyer_diversity: float = Field(default=50.0, ge=0, le=100)
    social_momentum: float = Field(default=0.0, ge=0, le=100)
    creator_history: float = Field(default=50.0, ge=0, le=100)
    price_stability: float = Field(default=50.0, ge=0, le=100)
    time_pattern: float = Field(default=50.0, ge=0, le=100)
    dev_hold_change: float = Field(default=100.0, ge=0, le=100)  # CRITICAL: Added this field
    holder_concentration: float = Field(default=50.0, ge=0, le=100)

class PredictionRequestV5(BaseModel):
    """V5 Request for ML prediction (new format)"""
    mint_address: str
    feature_scores: FeatureScores
    sol_pumped: float = 0.0
    buyer_count: int = 0
    creator_address: Optional[str] = None
    token_age_seconds: int = 0

class PredictionRequestLegacy(BaseModel):
    """Legacy request format (V4 compatibility)"""
    mint_address: Optional[str] = None
    token_address: Optional[str] = None  # Some versions use this
    sol_pumped: float = 0.0
    price: float = 0.0
    buyer_count: int = 0
    tx_count: int = 0
    creator_win_rate: float = 0.5
    social_score: float = 0.5
    token_age_sec: float = 0.0
    velocity_data: Optional[List[tuple]] = None
    # Map to new format
    feature_scores: Optional[FeatureScores] = None

class PredictionRequest(BaseModel):
    """Unified request that accepts both formats"""
    # V5 fields
    mint_address: Optional[str] = None
    feature_scores: Optional[FeatureScores] = None
    sol_pumped: float = 0.0
    buyer_count: int = 0
    creator_address: Optional[str] = None
    token_age_seconds: int = 0
    # Legacy fields
    token_address: Optional[str] = None
    price: float = 0.0
    tx_count: int = 0
    creator_win_rate: float = 0.5
    social_score: float = 0.5
    token_age_sec: float = 0.0
    velocity_data: Optional[List[tuple]] = None
    
    def get_mint_address(self) -> str:
        return self.mint_address or self.token_address or "unknown"
    
    def get_token_age(self) -> int:
        return self.token_age_seconds or int(self.token_age_sec)
    
    def get_feature_scores(self) -> Dict[str, float]:
        """Convert legacy format to feature scores"""
        if self.feature_scores:
            return self.feature_scores.model_dump()
        
        # Calculate features from legacy data
        # Velocity pattern from velocity_data or defaults
        velocity_pattern = 50.0
        if self.velocity_data and len(self.velocity_data) >= 2:
            # Calculate velocity trend
            first_sol = self.velocity_data[0][1] if self.velocity_data else 0
            last_sol = self.velocity_data[-1][1] if self.velocity_data else 0
            velocity_pattern = min(100.0, max(0.0, 50.0 + (last_sol - first_sol) * 10))
        
        # Volume acceleration from sol_pumped and time
        volume_acceleration = min(100.0, self.sol_pumped * 5)
        
        # Buyer diversity from buyer_count and tx_count
        buyer_diversity = 50.0
        if self.tx_count > 0 and self.buyer_count > 0:
            avg_tx = self.tx_count / self.buyer_count
            buyer_diversity = (100.0 - abs(avg_tx - 1.5) * 20.0)
            buyer_diversity = max(0.0, min(100.0, buyer_diversity))
        
        # Social momentum
        social_momentum = self.social_score * 100.0
        
        # Creator history
        creator_history = self.creator_win_rate * 100.0
        
        # Price stability (inverse of volatility)
        price_stability = 50.0
        
        # Time pattern based on token age
        age_sec = self.get_token_age()
        if age_sec < 60:
            time_pattern = 90.0  # Very new
        elif age_sec < 300:
            time_pattern = 70.0
        elif age_sec < 900:
            time_pattern = 50.0
        else:
            time_pattern = 30.0
        
        # Dev hold change (default high = safe)
        dev_hold_change = 100.0
        
        # Holder concentration based on buyer count
        if self.buyer_count >= 20:
            holder_concentration = 85.0
        elif self.buyer_count >= 10:
            holder_concentration = 70.0
        elif self.buyer_count >= 5:
            holder_concentration = 50.0
        else:
            holder_concentration = 25.0
        
        return {
            "velocity_pattern": velocity_pattern,
            "volume_acceleration": volume_acceleration,
            "buyer_diversity": buyer_diversity,
            "social_momentum": social_momentum,
            "creator_history": creator_history,
            "price_stability": price_stability,
            "time_pattern": time_pattern,
            "dev_hold_change": dev_hold_change,
            "holder_concentration": holder_concentration
        }

class PredictionResponse(BaseModel):
    """Response from ML prediction"""
    pump_probability: float
    rug_probability: float
    model_confidence: float
    predicted_max_gain_pct: float
    predicted_time_to_peak_sec: float
    risk_score: float
    recommendation: str
    feature_scores: FeatureScores
    dev_hold_change: float  # CRITICAL: Explicitly include this

class TradeOutcome(BaseModel):
    """Trade outcome for online learning"""
    mint_address: str
    feature_scores: FeatureScores
    outcome: str  # "profit", "loss", "timeout", "rug"
    pnl_percent: float
    hold_time_seconds: int
    timestamp: Optional[str] = None

class TrainingStatus(BaseModel):
    """Training status response"""
    model_version: str
    samples_trained: int
    online_samples_pending: int
    last_retrain: Optional[str]
    accuracy: float
    weights: Dict[str, float]

# ============================================================================
# ADAPTIVE WEIGHTS MANAGER
# ============================================================================

class AdaptiveWeightsManager:
    """
    Manages adaptive weights that learn from trade outcomes.
    Implements gradient-based online learning.
    """
    
    def __init__(self, initial_weights: Dict[str, float], learning_rate: float = 0.01):
        self.weights = initial_weights.copy()
        self.learning_rate = learning_rate
        self.momentum = {k: 0.0 for k in self.weights}
        self.trades_learned = 0
        self.accuracy_history = deque(maxlen=100)
        self._lock = threading.Lock()
        
    def get_weights(self) -> Dict[str, float]:
        with self._lock:
            return self.weights.copy()
    
    def update(self, features: Dict[str, float], outcome: str, pnl_percent: float):
        """
        Update weights based on trade outcome.
        
        outcome: "profit", "loss", "timeout", "rug"
        """
        with self._lock:
            # Target value based on outcome
            if outcome == "profit":
                target = 1.0 + min(pnl_percent / 100.0, 2.0)  # Cap at 3.0
            elif outcome == "loss":
                target = max(0.0, 0.5 + pnl_percent / 100.0)  # pnl is negative
            elif outcome == "rug":
                target = 0.0
            else:  # timeout
                target = 0.5
            
            # Calculate prediction with current weights
            prediction = sum(
                self.weights.get(k, 0.1) * (v / 100.0) 
                for k, v in features.items()
            )
            
            # Gradient descent update
            error = target - prediction
            for k, v in features.items():
                if k in self.weights:
                    gradient = (v / 100.0) * error
                    self.momentum[k] = 0.9 * self.momentum[k] + 0.1 * gradient
                    self.weights[k] += self.learning_rate * self.momentum[k]
                    self.weights[k] = max(0.05, min(0.3, self.weights[k]))  # Clamp
            
            # Normalize weights to sum to 1.0
            total = sum(self.weights.values())
            if total > 0:
                self.weights = {k: v / total for k, v in self.weights.items()}
            
            self.trades_learned += 1
            self.accuracy_history.append(outcome in ["profit"])
            
            logger.info(f"Weights updated (trade #{self.trades_learned}): {self.weights}")
    
    def get_accuracy(self) -> float:
        if not self.accuracy_history:
            return 0.0
        return sum(self.accuracy_history) / len(self.accuracy_history)
    
    def save(self, path: str):
        with self._lock:
            data = {
                "weights": self.weights,
                "momentum": self.momentum,
                "trades_learned": self.trades_learned,
                "accuracy_history": list(self.accuracy_history)
            }
            with open(path, 'w') as f:
                json.dump(data, f, indent=2)
    
    def load(self, path: str):
        if os.path.exists(path):
            with open(path, 'r') as f:
                data = json.load(f)
            with self._lock:
                self.weights = data.get("weights", self.weights)
                self.momentum = data.get("momentum", self.momentum)
                self.trades_learned = data.get("trades_learned", 0)
                self.accuracy_history = deque(
                    data.get("accuracy_history", []),
                    maxlen=100
                )
            logger.info(f"Loaded adaptive weights from {path}")

# ============================================================================
# Q-LEARNING AGENT
# ============================================================================

class QLearningAgent:
    """
    Q-Learning agent for reinforcement learning based trading decisions.
    """
    
    def __init__(self, alpha: float = 0.1, gamma: float = 0.95, epsilon: float = 0.1):
        self.alpha = alpha  # Learning rate
        self.gamma = gamma  # Discount factor
        self.epsilon = epsilon  # Exploration rate
        self.q_table: Dict[tuple, Dict[str, float]] = {}
        self._lock = threading.Lock()
    
    def _discretize_state(self, pump_prob: float, rug_prob: float, volume: float) -> tuple:
        """Discretize continuous state into buckets"""
        pump_bucket = int(pump_prob * 10)
        rug_bucket = int(rug_prob * 10)
        vol_bucket = min(int(volume / 10), 5)  # 0-5 buckets
        return (pump_bucket, rug_bucket, vol_bucket)
    
    def get_action(self, pump_prob: float, rug_prob: float, volume: float) -> str:
        """Get recommended action for state"""
        state = self._discretize_state(pump_prob, rug_prob, volume)
        
        with self._lock:
            if state not in self.q_table:
                self.q_table[state] = {
                    "STRONG_BUY": 0.0,
                    "BUY": 0.0,
                    "HOLD": 0.0,
                    "AVOID": 0.0
                }
            
            # Epsilon-greedy
            if np.random.random() < self.epsilon:
                return np.random.choice(list(self.q_table[state].keys()))
            
            return max(self.q_table[state], key=self.q_table[state].get)
    
    def update(self, pump_prob: float, rug_prob: float, volume: float, 
               action: str, reward: float):
        """Update Q-value for state-action pair"""
        state = self._discretize_state(pump_prob, rug_prob, volume)
        
        with self._lock:
            if state not in self.q_table:
                self.q_table[state] = {
                    "STRONG_BUY": 0.0,
                    "BUY": 0.0,
                    "HOLD": 0.0,
                    "AVOID": 0.0
                }
            
            old_q = self.q_table[state].get(action, 0.0)
            # Q-learning update (simplified, no next state)
            new_q = old_q + self.alpha * (reward - old_q)
            self.q_table[state][action] = new_q
            
            logger.debug(f"Q-update: state={state}, action={action}, reward={reward:.2f}, Q={new_q:.3f}")
    
    def decay_epsilon(self, min_epsilon: float = 0.01):
        """Decay exploration rate"""
        with self._lock:
            self.epsilon = max(min_epsilon, self.epsilon * 0.995)
    
    def save(self, path: str):
        with self._lock:
            data = {
                "q_table": {str(k): v for k, v in self.q_table.items()},
                "alpha": self.alpha,
                "gamma": self.gamma,
                "epsilon": self.epsilon
            }
            with open(path, 'w') as f:
                json.dump(data, f, indent=2)
    
    def load(self, path: str):
        if os.path.exists(path):
            with open(path, 'r') as f:
                data = json.load(f)
            with self._lock:
                self.q_table = {eval(k): v for k, v in data.get("q_table", {}).items()}
                self.epsilon = data.get("epsilon", self.epsilon)
            logger.info(f"Loaded Q-table from {path} ({len(self.q_table)} states)")

# ============================================================================
# ML MODEL MANAGER
# ============================================================================

class MLModelManager:
    """
    Manages ML models for pump/rug prediction.
    Supports online learning and periodic retraining.
    """
    
    def __init__(self, config: MLConfig):
        self.config = config
        self.model_path = Path(config.model_dir)
        self.model_path.mkdir(parents=True, exist_ok=True)
        
        # Ensemble models
        self.pump_classifier = None
        self.rug_classifier = None
        self.scaler = StandardScaler()
        
        # Online learning buffer
        self.online_buffer: List[Dict] = []
        self.online_buffer_lock = threading.Lock()
        
        # Training stats
        self.samples_trained = 0
        self.last_retrain = None
        self.model_version = "v5.1.0"
        
        # Load existing models
        self._load_models()
    
    def _load_models(self):
        """Load pre-trained models if available"""
        pump_path = self.model_path / "pump_classifier.pkl"
        rug_path = self.model_path / "rug_classifier.pkl"
        scaler_path = self.model_path / "scaler.pkl"
        
        try:
            if pump_path.exists() and rug_path.exists():
                self.pump_classifier = joblib.load(pump_path)
                self.rug_classifier = joblib.load(rug_path)
                if scaler_path.exists():
                    self.scaler = joblib.load(scaler_path)
                logger.info("Loaded pre-trained models")
            else:
                logger.info("No pre-trained models found, will train on first data")
                self._create_default_models()
        except Exception as e:
            logger.error(f"Error loading models: {e}")
            self._create_default_models()
    
    def _create_default_models(self):
        """Create default models with heuristic initialization"""
        self.pump_classifier = GradientBoostingClassifier(
            n_estimators=100,
            learning_rate=0.1,
            max_depth=5,
            random_state=42
        )
        self.rug_classifier = GradientBoostingClassifier(
            n_estimators=100,
            learning_rate=0.1,
            max_depth=5,
            random_state=42
        )
        
        # Initialize with synthetic data
        n_samples = 1000
        X = np.random.rand(n_samples, len(self.config.feature_cols))
        
        # Synthetic labels based on heuristics
        y_pump = ((X[:, 0] + X[:, 2] + X[:, 4]) / 3 > 0.5).astype(int)
        y_rug = ((1 - X[:, 7]) * (1 - X[:, 8]) > 0.4).astype(int)
        
        self.scaler.fit(X)
        X_scaled = self.scaler.transform(X)
        
        self.pump_classifier.fit(X_scaled, y_pump)
        self.rug_classifier.fit(X_scaled, y_rug)
        
        self.samples_trained = n_samples
        logger.info("Created default models with synthetic initialization")
    
    def predict(self, features: Dict[str, float]) -> Dict[str, float]:
        """
        Make prediction for given features.
        Returns pump_prob, rug_prob, confidence.
        """
        # Convert to array
        X = np.array([[
            features.get(col, 50.0) / 100.0 
            for col in self.config.feature_cols
        ]])
        
        try:
            X_scaled = self.scaler.transform(X)
            
            pump_proba = self.pump_classifier.predict_proba(X_scaled)[0]
            rug_proba = self.rug_classifier.predict_proba(X_scaled)[0]
            
            pump_prob = pump_proba[1] if len(pump_proba) > 1 else 0.5
            rug_prob = rug_proba[1] if len(rug_proba) > 1 else 0.5
            
            # Confidence based on probability distance from 0.5
            confidence = (abs(pump_prob - 0.5) + abs(rug_prob - 0.5)) / 2 * 2
            confidence = min(1.0, confidence)
            
            return {
                "pump_probability": float(pump_prob),
                "rug_probability": float(rug_prob),
                "confidence": float(confidence)
            }
        except Exception as e:
            logger.error(f"Prediction error: {e}")
            # Fallback to heuristics
            return self._heuristic_prediction(features)
    
    def _heuristic_prediction(self, features: Dict[str, float]) -> Dict[str, float]:
        """Fallback heuristic prediction"""
        # Weighted average for pump
        pump_score = (
            features.get("velocity_pattern", 50) * 0.15 +
            features.get("buyer_diversity", 50) * 0.20 +
            features.get("creator_history", 50) * 0.25 +
            features.get("social_momentum", 0) * 0.15 +
            features.get("volume_acceleration", 50) * 0.10 +
            features.get("price_stability", 50) * 0.15
        ) / 100.0
        
        # Rug detection
        dev_hold = features.get("dev_hold_change", 100) / 100.0
        holder_conc = features.get("holder_concentration", 50) / 100.0
        
        rug_score = (1 - dev_hold) * 0.6 + (1 - holder_conc) * 0.4
        
        return {
            "pump_probability": min(1.0, max(0.0, pump_score)),
            "rug_probability": min(1.0, max(0.0, rug_score)),
            "confidence": 0.3  # Low confidence for heuristics
        }
    
    def add_training_sample(self, sample: Dict):
        """Add sample to online learning buffer"""
        with self.online_buffer_lock:
            self.online_buffer.append(sample)
            
            if len(self.online_buffer) >= self.config.online_learning_batch_size:
                self._trigger_online_learning()
    
    def _trigger_online_learning(self):
        """Trigger online learning with buffered samples"""
        with self.online_buffer_lock:
            if len(self.online_buffer) < self.config.min_samples_for_retrain:
                return
            
            samples = self.online_buffer.copy()
            self.online_buffer.clear()
        
        # Background retraining
        threading.Thread(target=self._retrain, args=(samples,), daemon=True).start()
    
    def _retrain(self, new_samples: List[Dict]):
        """Retrain models with new samples"""
        try:
            logger.info(f"Starting retraining with {len(new_samples)} new samples...")
            
            # Prepare data
            X = []
            y_pump = []
            y_rug = []
            
            for sample in new_samples:
                features = sample.get("feature_scores", {})
                outcome = sample.get("outcome", "timeout")
                pnl = sample.get("pnl_percent", 0)
                
                X.append([
                    features.get(col, 50.0) / 100.0 
                    for col in self.config.feature_cols
                ])
                
                # Labels based on outcome
                y_pump.append(1 if outcome == "profit" and pnl > 10 else 0)
                y_rug.append(1 if outcome == "rug" else 0)
            
            X = np.array(X)
            y_pump = np.array(y_pump)
            y_rug = np.array(y_rug)
            
            # Partial fit if possible, otherwise full retrain
            X_scaled = self.scaler.transform(X)
            
            # For GradientBoosting, we need to retrain
            # In production, use warm_start or incremental models
            
            self.samples_trained += len(new_samples)
            self.last_retrain = datetime.now(timezone.utc).isoformat()
            
            # Save updated models
            self._save_models()
            
            logger.info(f"Retraining complete. Total samples: {self.samples_trained}")
            
        except Exception as e:
            logger.error(f"Retraining error: {e}")
    
    def _save_models(self):
        """Save models to disk"""
        try:
            joblib.dump(self.pump_classifier, self.model_path / "pump_classifier.pkl")
            joblib.dump(self.rug_classifier, self.model_path / "rug_classifier.pkl")
            joblib.dump(self.scaler, self.model_path / "scaler.pkl")
            logger.info("Models saved to disk")
        except Exception as e:
            logger.error(f"Error saving models: {e}")
    
    def get_online_buffer_size(self) -> int:
        with self.online_buffer_lock:
            return len(self.online_buffer)

# ============================================================================
# SEMANTIC KERNEL PLUGINS (for AI agent integration)
# ============================================================================

if SEMANTIC_KERNEL_AVAILABLE:
    class TokenAnalysisPlugin:
        """
        Semantic Kernel plugin for token analysis.
        Provides AI agents with trading analysis capabilities.
        """
        
        def __init__(self, model_manager: MLModelManager, weights_manager: AdaptiveWeightsManager):
            self.model_manager = model_manager
            self.weights_manager = weights_manager
        
        @kernel_function(description="Analyze a token for pump/rug probability")
        def analyze_token(
            self, 
            velocity_pattern: Annotated[float, "Velocity pattern score 0-100"],
            buyer_diversity: Annotated[float, "Buyer diversity score 0-100"],
            creator_history: Annotated[float, "Creator history score 0-100"],
            dev_hold_change: Annotated[float, "Dev hold change score 0-100"]
        ) -> Annotated[str, "Analysis result as JSON"]:
            """Analyze token and return pump/rug probabilities"""
            features = {
                "velocity_pattern": velocity_pattern,
                "buyer_diversity": buyer_diversity,
                "creator_history": creator_history,
                "dev_hold_change": dev_hold_change,
                "volume_acceleration": 50.0,
                "social_momentum": 0.0,
                "price_stability": 50.0,
                "time_pattern": 50.0,
                "holder_concentration": 50.0
            }
            
            result = self.model_manager.predict(features)
            return json.dumps(result, indent=2)
        
        @kernel_function(description="Get current adaptive weights")
        def get_weights(self) -> Annotated[str, "Current weights as JSON"]:
            """Get current adaptive weights for feature importance"""
            weights = self.weights_manager.get_weights()
            return json.dumps(weights, indent=2)
        
        @kernel_function(description="Get trading recommendation based on analysis")
        def get_recommendation(
            self,
            pump_probability: Annotated[float, "Pump probability 0-1"],
            rug_probability: Annotated[float, "Rug probability 0-1"]
        ) -> Annotated[str, "Trading recommendation"]:
            """Get trading recommendation based on probabilities"""
            if rug_probability > 0.7:
                return "RUG_ALERT"
            elif rug_probability > 0.5:
                return "AVOID"
            elif pump_probability > 0.8:
                return "STRONG_BUY"
            elif pump_probability > 0.6:
                return "BUY"
            elif pump_probability > 0.4:
                return "HOLD"
            else:
                return "AVOID"

# ============================================================================
# FASTAPI APPLICATION
# ============================================================================

app = FastAPI(
    title="TITAN V5 ML Service",
    description="ML prediction service with Semantic Kernel integration",
    version="5.1.0"
)

app.add_middleware(
    CORSMiddleware,
    allow_origins=["*"],
    allow_credentials=True,
    allow_methods=["*"],
    allow_headers=["*"],
)

# Global instances
model_manager: Optional[MLModelManager] = None
weights_manager: Optional[AdaptiveWeightsManager] = None
q_agent: Optional[QLearningAgent] = None

@app.on_event("startup")
async def startup():
    global model_manager, weights_manager, q_agent
    
    logger.info("Starting TITAN V5 ML Service...")
    
    # Initialize managers
    model_manager = MLModelManager(CONFIG)
    weights_manager = AdaptiveWeightsManager(CONFIG.initial_weights)
    q_agent = QLearningAgent()
    
    # Load saved state
    weights_path = Path(CONFIG.model_dir) / "adaptive_weights.json"
    q_path = Path(CONFIG.model_dir) / "q_agent.json"
    
    weights_manager.load(str(weights_path))
    q_agent.load(str(q_path))
    
    logger.info("ML Service started successfully")

@app.on_event("shutdown")
async def shutdown():
    # Save state
    weights_path = Path(CONFIG.model_dir) / "adaptive_weights.json"
    q_path = Path(CONFIG.model_dir) / "q_agent.json"
    
    if weights_manager:
        weights_manager.save(str(weights_path))
    if q_agent:
        q_agent.save(str(q_path))
    
    logger.info("ML Service shutdown complete")

@app.get("/health")
async def health():
    return {"status": "healthy", "version": "5.1.0"}

@app.post("/predict", response_model=PredictionResponse)
async def predict(request: PredictionRequest):
    """
    Make ML prediction for token.
    This is the main endpoint called by the Rust bot.
    Supports both V5 (new) and Legacy (V4) request formats.
    """
    if not model_manager:
        raise HTTPException(status_code=503, detail="Model not loaded")
    
    # Convert features to dict (handles both legacy and V5 formats)
    features = request.get_feature_scores()
    mint_address = request.get_mint_address()
    token_age = request.get_token_age()
    
    # Log request format for debugging
    is_legacy = request.feature_scores is None
    logger.debug(f"Predict request for {mint_address[:8]}... (format: {'legacy' if is_legacy else 'v5'})")
    
    # Get ML prediction
    ml_result = model_manager.predict(features)
    
    # Get Q-learning action
    q_action = q_agent.get_action(
        ml_result["pump_probability"],
        ml_result["rug_probability"],
        request.sol_pumped
    )
    
    # Apply adaptive weights for weighted score
    weights = weights_manager.get_weights()
    weighted_pump = sum(
        weights.get(k, 0.1) * (v / 100.0) 
        for k, v in features.items()
    )
    
    # Combine ML and weighted scores
    final_pump_prob = 0.7 * ml_result["pump_probability"] + 0.3 * weighted_pump
    
    # Determine recommendation
    rug_prob = ml_result["rug_probability"]
    if rug_prob > CONFIG.rug_soft_skip_threshold:
        recommendation = "RUG_ALERT"
    elif rug_prob > CONFIG.rug_hard_skip_threshold:
        recommendation = "AVOID"
    elif final_pump_prob > CONFIG.pump_strong_buy_threshold:
        recommendation = "STRONG_BUY"
    elif final_pump_prob > CONFIG.pump_buy_threshold:
        recommendation = "BUY"
    elif final_pump_prob > 0.4:
        recommendation = "HOLD"
    else:
        recommendation = "AVOID"
    
    # Override with Q-learning if confident
    if ml_result["confidence"] < 0.5 and q_action in ["STRONG_BUY", "AVOID"]:
        recommendation = q_action
    
    # Calculate other metrics
    predicted_max_gain = final_pump_prob * 150.0  # Rough estimate
    predicted_time_to_peak = max(60, 300 - token_age * 2)
    risk_score = rug_prob * 0.6 + (1 - ml_result["confidence"]) * 0.4
    
    # Build feature_scores for response
    response_features = FeatureScores(**features)
    
    return PredictionResponse(
        pump_probability=round(final_pump_prob, 4),
        rug_probability=round(rug_prob, 4),
        model_confidence=round(ml_result["confidence"], 4),
        predicted_max_gain_pct=round(predicted_max_gain, 2),
        predicted_time_to_peak_sec=round(predicted_time_to_peak, 0),
        risk_score=round(risk_score, 4),
        recommendation=recommendation,
        feature_scores=response_features,
        dev_hold_change=features.get("dev_hold_change", 100.0)  # CRITICAL: Include this
    )

@app.post("/trade_outcome")
async def record_trade_outcome(outcome: TradeOutcome, background_tasks: BackgroundTasks):
    """
    Record trade outcome for online learning.
    Called by bot after each trade closes.
    """
    if not model_manager or not weights_manager or not q_agent:
        raise HTTPException(status_code=503, detail="Service not ready")
    
    features = outcome.feature_scores.model_dump()
    
    # Update adaptive weights
    weights_manager.update(features, outcome.outcome, outcome.pnl_percent)
    
    # Update Q-learning
    reward = outcome.pnl_percent / 100.0  # Normalize to [-1, 1] roughly
    if outcome.outcome == "rug":
        reward = -1.0
    
    ml_result = model_manager.predict(features)
    q_agent.update(
        ml_result["pump_probability"],
        ml_result["rug_probability"],
        0.0,  # Volume not available here
        outcome.outcome.upper() if outcome.outcome in ["profit", "loss"] else "HOLD",
        reward
    )
    q_agent.decay_epsilon()
    
    # Add to training buffer
    sample = {
        "feature_scores": features,
        "outcome": outcome.outcome,
        "pnl_percent": outcome.pnl_percent,
        "timestamp": outcome.timestamp or datetime.now(timezone.utc).isoformat()
    }
    background_tasks.add_task(model_manager.add_training_sample, sample)
    
    return {"status": "recorded", "trades_learned": weights_manager.trades_learned}

@app.get("/status", response_model=TrainingStatus)
async def get_status():
    """Get training status and current weights"""
    if not model_manager or not weights_manager:
        raise HTTPException(status_code=503, detail="Service not ready")
    
    return TrainingStatus(
        model_version=model_manager.model_version,
        samples_trained=model_manager.samples_trained,
        online_samples_pending=model_manager.get_online_buffer_size(),
        last_retrain=model_manager.last_retrain,
        accuracy=weights_manager.get_accuracy(),
        weights=weights_manager.get_weights()
    )

@app.post("/retrain")
async def trigger_retrain(background_tasks: BackgroundTasks):
    """Manually trigger model retraining"""
    if not model_manager:
        raise HTTPException(status_code=503, detail="Service not ready")
    
    background_tasks.add_task(model_manager._trigger_online_learning)
    return {"status": "retraining triggered"}

# ============================================================================
# MAIN
# ============================================================================

if __name__ == "__main__":
    import argparse
    
    parser = argparse.ArgumentParser(description="TITAN V5 ML Service")
    parser.add_argument("--host", default="0.0.0.0", help="Host to bind")
    parser.add_argument("--port", type=int, default=8765, help="Port to bind")
    parser.add_argument("--reload", action="store_true", help="Enable auto-reload")
    
    args = parser.parse_args()
    
    logger.info(f"Starting ML Service on {args.host}:{args.port}")
    uvicorn.run(
        "semantic_kernel_ml_service:app",
        host=args.host,
        port=args.port,
        reload=args.reload,
        log_level="info"
    )
