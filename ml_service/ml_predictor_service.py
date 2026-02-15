#!/usr/bin/env python3
"""
ML Predictor Service for Pump.fun Sniper Bot
=============================================

FastAPI service for real-time pump/rug token prediction.
Uses XGBoost model trained on historical Pump.fun data.

Features:
- Velocity curve analysis (LSTM-inspired)
- XGBoost classification
- Real-time prediction (<100ms latency)
- Feature importance tracking

API Endpoints:
- POST /predict - Main prediction endpoint
- GET /health - Health check
- GET /stats - Model statistics

Author: Filip Śliwa
Date: 2026-01-30
"""

import os
import sys
import json
import time
import pickle
import logging
import numpy as np
from datetime import datetime, timezone
from typing import Optional, List, Tuple, Dict, Any
from dataclasses import dataclass, field
from collections import defaultdict

import uvicorn
from fastapi import FastAPI, HTTPException, BackgroundTasks
from fastapi.middleware.cors import CORSMiddleware
from pydantic import BaseModel, Field

# Configure logging
logging.basicConfig(
    level=logging.INFO,
    format='%(asctime)s | %(levelname)s | %(message)s',
    handlers=[
        logging.StreamHandler(sys.stdout)
    ]
)
logger = logging.getLogger(__name__)

# ============================================================================
# CONFIGURATION
# ============================================================================

MODEL_PATH = os.getenv("ML_MODEL_PATH", "./model/xgboost_pump_predictor.pkl")
PORT = int(os.getenv("ML_SERVICE_PORT", "5000"))
HOST = os.getenv("ML_SERVICE_HOST", "0.0.0.0")

# Feature weights (tuned from historical analysis)
FEATURE_WEIGHTS = {
    "velocity_pattern": 0.20,
    "volume_acceleration": 0.15,
    "buyer_diversity": 0.15,
    "social_momentum": 0.10,
    "creator_history": 0.20,
    "price_stability": 0.10,
    "time_pattern": 0.10,
}

# Thresholds
PUMP_PROBABILITY_THRESHOLD = 0.6
RUG_PROBABILITY_THRESHOLD = 0.4
MIN_CONFIDENCE = 0.5

# ============================================================================
# DATA MODELS
# ============================================================================

class VelocityDataPoint(BaseModel):
    """Single velocity data point (timestamp_offset, sol_pumped)"""
    timestamp_offset: float = Field(alias=0)
    sol_pumped: float = Field(alias=1)
    
    class Config:
        populate_by_name = True

class PredictionRequest(BaseModel):
    """Request for ML prediction"""
    mint_address: str
    sol_pumped: float
    price: float
    buyer_count: int
    tx_count: int
    creator_win_rate: float = 0.5
    social_score: float = 0.5
    token_age_sec: float = 0.0
    velocity_data: List[Tuple[float, float]] = []  # [(timestamp_offset, sol_pumped), ...]

class FeatureScores(BaseModel):
    """Individual feature scores (0-100)"""
    velocity_pattern: float = 0.0
    volume_acceleration: float = 0.0
    buyer_diversity: float = 0.0
    social_momentum: float = 0.0
    creator_history: float = 0.0
    price_stability: float = 0.0
    time_pattern: float = 0.0

class PredictionResponse(BaseModel):
    """ML Prediction result"""
    pump_probability: float
    rug_probability: float
    model_confidence: float
    predicted_max_gain_pct: float
    predicted_time_to_peak_sec: float
    risk_score: float
    recommendation: str  # "STRONG_BUY", "BUY", "HOLD", "AVOID", "RUG_ALERT"
    feature_scores: FeatureScores

class HealthResponse(BaseModel):
    """Health check response"""
    status: str
    model_loaded: bool
    uptime_seconds: float
    predictions_served: int
    avg_latency_ms: float

# ============================================================================
# ML PREDICTOR ENGINE
# ============================================================================

class MLPredictorEngine:
    """
    XGBoost-based ML predictor with heuristic fallback.
    
    Feature Engineering:
    1. Velocity Pattern - LSTM-inspired curve analysis
    2. Volume Acceleration - Second derivative of SOL pumped
    3. Buyer Diversity - Unique buyers vs total transactions
    4. Social Momentum - External social score
    5. Creator History - Win rate from historical data
    6. Price Stability - Volatility measure
    7. Time Pattern - Time of day/week effects
    """
    
    def __init__(self):
        self.model = None
        self.model_loaded = False
        self.start_time = time.time()
        self.predictions_count = 0
        self.total_latency_ms = 0.0
        self.prediction_cache: Dict[str, Tuple[PredictionResponse, float]] = {}
        
        # Try to load trained model
        self._load_model()
    
    def _load_model(self):
        """Attempt to load pre-trained XGBoost model"""
        if os.path.exists(MODEL_PATH):
            try:
                with open(MODEL_PATH, 'rb') as f:
                    self.model = pickle.load(f)
                self.model_loaded = True
                logger.info(f"✅ Loaded XGBoost model from {MODEL_PATH}")
            except Exception as e:
                logger.warning(f"⚠️ Failed to load model: {e}, using heuristics")
                self.model_loaded = False
        else:
            logger.info(f"ℹ️ No model file at {MODEL_PATH}, using heuristics")
            self.model_loaded = False
    
    def extract_features(self, req: PredictionRequest) -> Dict[str, float]:
        """
        Extract features from request data.
        
        Returns dict of normalized feature values (0.0 - 1.0)
        """
        features = {}
        
        # === 1. Velocity Pattern Analysis ===
        velocity_score = self._analyze_velocity_pattern(req.velocity_data)
        features["velocity_pattern"] = velocity_score
        
        # === 2. Volume Acceleration ===
        volume_accel = self._calculate_volume_acceleration(req.velocity_data, req.sol_pumped)
        features["volume_acceleration"] = volume_accel
        
        # === 3. Buyer Diversity ===
        if req.tx_count > 0:
            diversity = min(1.0, req.buyer_count / max(1, req.tx_count * 0.7))
        else:
            diversity = 0.5  # Unknown
        features["buyer_diversity"] = diversity
        
        # === 4. Social Momentum ===
        features["social_momentum"] = req.social_score
        
        # === 5. Creator History ===
        # Transform win rate to score (0.5 = neutral, >0.5 = good, <0.5 = bad)
        creator_score = req.creator_win_rate
        features["creator_history"] = creator_score
        
        # === 6. Price Stability ===
        stability = self._calculate_price_stability(req.velocity_data)
        features["price_stability"] = stability
        
        # === 7. Time Pattern ===
        time_score = self._analyze_time_pattern()
        features["time_pattern"] = time_score
        
        return features
    
    def _analyze_velocity_pattern(self, velocity_data: List[Tuple[float, float]]) -> float:
        """
        Analyze velocity curve pattern (LSTM-inspired).
        
        Good patterns:
        - Steady organic growth
        - Increasing buyer interest
        
        Bad patterns:
        - Spike and crash
        - Dev dump signature
        - Artificial pump
        """
        if len(velocity_data) < 3:
            return 0.5  # Not enough data
        
        try:
            # Convert to numpy arrays
            times = np.array([d[0] for d in velocity_data])
            volumes = np.array([d[1] for d in velocity_data])
            
            # Calculate first derivative (growth rate)
            if len(times) > 1:
                dt = np.diff(times)
                dt[dt == 0] = 0.001  # Avoid division by zero
                growth_rate = np.diff(volumes) / dt
                
                # Healthy growth: positive, not too spiky
                avg_growth = np.mean(growth_rate)
                growth_std = np.std(growth_rate)
                
                # Score based on growth pattern
                if avg_growth > 0 and growth_std < avg_growth * 2:
                    # Steady organic growth
                    score = min(1.0, 0.5 + (avg_growth / 10.0))
                elif avg_growth > 0 and growth_std > avg_growth * 3:
                    # Spiky, potentially manipulated
                    score = 0.3
                elif avg_growth < 0:
                    # Declining - bad sign
                    score = 0.2
                else:
                    score = 0.5
                
                return float(np.clip(score, 0.0, 1.0))
            
        except Exception as e:
            logger.warning(f"Velocity analysis error: {e}")
        
        return 0.5
    
    def _calculate_volume_acceleration(
        self, 
        velocity_data: List[Tuple[float, float]], 
        current_sol: float
    ) -> float:
        """
        Calculate volume acceleration (second derivative).
        
        Positive acceleration = growing interest
        Negative acceleration = fading interest
        """
        if len(velocity_data) < 5:
            # Use current volume as proxy
            if current_sol < 0.5:
                return 0.6  # Early, potentially good
            elif current_sol < 2.0:
                return 0.7  # Sweet spot
            elif current_sol < 5.0:
                return 0.5  # Getting crowded
            else:
                return 0.3  # Too late
        
        try:
            volumes = np.array([d[1] for d in velocity_data[-10:]])  # Last 10 points
            
            # Calculate second derivative
            if len(volumes) >= 3:
                first_deriv = np.diff(volumes)
                second_deriv = np.diff(first_deriv)
                
                avg_accel = np.mean(second_deriv)
                
                # Positive acceleration is good
                if avg_accel > 0.01:
                    return min(1.0, 0.6 + avg_accel * 10)
                elif avg_accel < -0.01:
                    return max(0.0, 0.4 + avg_accel * 5)
                else:
                    return 0.5
        except:
            pass
        
        return 0.5
    
    def _calculate_price_stability(self, velocity_data: List[Tuple[float, float]]) -> float:
        """
        Calculate price stability (less volatility = more stable).
        
        High stability can be good (organic growth) or bad (no interest).
        """
        if len(velocity_data) < 5:
            return 0.5
        
        try:
            volumes = np.array([d[1] for d in velocity_data])
            
            # Calculate coefficient of variation
            mean_vol = np.mean(volumes)
            if mean_vol > 0:
                cv = np.std(volumes) / mean_vol
                # Low CV = stable, High CV = volatile
                stability = 1.0 - min(1.0, cv / 2.0)
                return float(np.clip(stability, 0.0, 1.0))
        except:
            pass
        
        return 0.5
    
    def _analyze_time_pattern(self) -> float:
        """
        Analyze current time for trading patterns.
        
        Best times:
        - US market hours (14:00-22:00 UTC)
        - Early week (Mon-Wed)
        
        Worst times:
        - Late night US (02:00-10:00 UTC)
        - Weekend (Sat-Sun)
        """
        now = datetime.now(timezone.utc)
        hour = now.hour
        weekday = now.weekday()  # 0=Mon, 6=Sun
        
        # Hour score (US market hours)
        if 14 <= hour <= 22:
            hour_score = 0.8
        elif 10 <= hour <= 14:
            hour_score = 0.6
        else:
            hour_score = 0.4
        
        # Day score
        if weekday < 3:  # Mon-Wed
            day_score = 0.8
        elif weekday < 5:  # Thu-Fri
            day_score = 0.6
        else:  # Weekend
            day_score = 0.4
        
        return (hour_score + day_score) / 2
    
    def predict(self, req: PredictionRequest) -> PredictionResponse:
        """
        Main prediction function.
        
        Uses XGBoost model if available, otherwise heuristics.
        """
        start_time = time.time()
        
        # Check cache (5 second TTL)
        cache_key = req.mint_address
        if cache_key in self.prediction_cache:
            cached, timestamp = self.prediction_cache[cache_key]
            if time.time() - timestamp < 5.0:
                return cached
        
        # Extract features
        features = self.extract_features(req)
        
        # Calculate feature scores (0-100 scale for display)
        feature_scores = FeatureScores(
            velocity_pattern=features["velocity_pattern"] * 100,
            volume_acceleration=features["volume_acceleration"] * 100,
            buyer_diversity=features["buyer_diversity"] * 100,
            social_momentum=features["social_momentum"] * 100,
            creator_history=features["creator_history"] * 100,
            price_stability=features["price_stability"] * 100,
            time_pattern=features["time_pattern"] * 100,
        )
        
        # === ML Prediction ===
        if self.model_loaded and self.model is not None:
            # Use trained XGBoost model
            pump_prob, rug_prob, confidence = self._xgboost_predict(features)
        else:
            # Use heuristic ensemble
            pump_prob, rug_prob, confidence = self._heuristic_predict(features)
        
        # === Calculate derived metrics ===
        
        # Risk score
        risk_score = rug_prob * 0.6 + (1.0 - features["creator_history"]) * 0.2 + (1.0 - features["buyer_diversity"]) * 0.2
        risk_score = float(np.clip(risk_score, 0.0, 1.0))
        
        # Predicted max gain
        if pump_prob > 0.7:
            predicted_gain = 50.0 + pump_prob * 100  # 50-150%
        elif pump_prob > 0.5:
            predicted_gain = 20.0 + pump_prob * 50  # 20-75%
        else:
            predicted_gain = pump_prob * 30  # 0-30%
        
        # Predicted time to peak
        if features["velocity_pattern"] > 0.7:
            time_to_peak = 60.0  # Fast token, peak in 1 min
        elif features["velocity_pattern"] > 0.5:
            time_to_peak = 180.0  # Medium, peak in 3 min
        else:
            time_to_peak = 600.0  # Slow, peak in 10 min
        
        # === Recommendation ===
        if rug_prob > 0.7:
            recommendation = "RUG_ALERT"
        elif pump_prob > 0.75 and confidence > 0.7:
            recommendation = "STRONG_BUY"
        elif pump_prob > 0.6 and confidence > 0.5:
            recommendation = "BUY"
        elif pump_prob > 0.4:
            recommendation = "HOLD"
        else:
            recommendation = "AVOID"
        
        # Build response
        response = PredictionResponse(
            pump_probability=round(pump_prob, 4),
            rug_probability=round(rug_prob, 4),
            model_confidence=round(confidence, 4),
            predicted_max_gain_pct=round(predicted_gain, 2),
            predicted_time_to_peak_sec=round(time_to_peak, 1),
            risk_score=round(risk_score, 4),
            recommendation=recommendation,
            feature_scores=feature_scores,
        )
        
        # Update stats
        latency_ms = (time.time() - start_time) * 1000
        self.predictions_count += 1
        self.total_latency_ms += latency_ms
        
        # Cache result
        self.prediction_cache[cache_key] = (response, time.time())
        
        # Log
        logger.info(
            f"🧠 Prediction: {req.mint_address[:8]}... | "
            f"Pump: {pump_prob*100:.1f}% | Rug: {rug_prob*100:.1f}% | "
            f"{recommendation} | Latency: {latency_ms:.1f}ms"
        )
        
        return response
    
    def _xgboost_predict(self, features: Dict[str, float]) -> Tuple[float, float, float]:
        """Use trained XGBoost model for prediction"""
        try:
            # Prepare feature vector
            feature_vector = np.array([[
                features["velocity_pattern"],
                features["volume_acceleration"],
                features["buyer_diversity"],
                features["social_momentum"],
                features["creator_history"],
                features["price_stability"],
                features["time_pattern"],
            ]])
            
            # Get prediction probability
            proba = self.model.predict_proba(feature_vector)[0]
            
            # Assuming binary classification: [not_pump, pump]
            pump_prob = float(proba[1]) if len(proba) > 1 else float(proba[0])
            rug_prob = 1.0 - pump_prob  # Simplified
            
            # Confidence from prediction certainty
            confidence = max(pump_prob, rug_prob)
            
            return pump_prob, rug_prob, confidence
            
        except Exception as e:
            logger.warning(f"XGBoost prediction failed: {e}, falling back to heuristics")
            return self._heuristic_predict(features)
    
    def _heuristic_predict(self, features: Dict[str, float]) -> Tuple[float, float, float]:
        """
        Heuristic ensemble prediction (fallback).
        
        Weighted average of feature scores.
        """
        # Weighted score
        weighted_sum = 0.0
        total_weight = 0.0
        
        for feature_name, weight in FEATURE_WEIGHTS.items():
            if feature_name in features:
                weighted_sum += features[feature_name] * weight
                total_weight += weight
        
        if total_weight > 0:
            base_score = weighted_sum / total_weight
        else:
            base_score = 0.5
        
        # Convert to probabilities
        pump_prob = base_score
        rug_prob = 1.0 - base_score
        
        # Adjust based on specific signals
        
        # Strong creator history boost
        if features.get("creator_history", 0.5) > 0.7:
            pump_prob = min(1.0, pump_prob * 1.2)
        elif features.get("creator_history", 0.5) < 0.3:
            rug_prob = min(1.0, rug_prob * 1.3)
        
        # Social momentum boost
        if features.get("social_momentum", 0.5) > 0.8:
            pump_prob = min(1.0, pump_prob * 1.15)
        
        # Velocity pattern impact
        if features.get("velocity_pattern", 0.5) < 0.3:
            rug_prob = min(1.0, rug_prob * 1.2)
        
        # Normalize
        total = pump_prob + rug_prob
        if total > 0:
            pump_prob /= total
            rug_prob /= total
        
        # Confidence based on feature agreement
        feature_values = list(features.values())
        feature_std = np.std(feature_values) if len(feature_values) > 1 else 0.3
        confidence = 1.0 - min(1.0, feature_std * 2)
        confidence = max(MIN_CONFIDENCE, confidence)
        
        return float(pump_prob), float(rug_prob), float(confidence)
    
    def get_health(self) -> HealthResponse:
        """Get service health status"""
        uptime = time.time() - self.start_time
        avg_latency = (
            self.total_latency_ms / self.predictions_count 
            if self.predictions_count > 0 
            else 0.0
        )
        
        return HealthResponse(
            status="healthy",
            model_loaded=self.model_loaded,
            uptime_seconds=round(uptime, 2),
            predictions_served=self.predictions_count,
            avg_latency_ms=round(avg_latency, 2),
        )

# ============================================================================
# FASTAPI APPLICATION
# ============================================================================

app = FastAPI(
    title="Pump.fun ML Predictor",
    description="Real-time ML prediction for pump/rug tokens",
    version="1.0.0",
)

# CORS
app.add_middleware(
    CORSMiddleware,
    allow_origins=["*"],
    allow_credentials=True,
    allow_methods=["*"],
    allow_headers=["*"],
)

# Global engine
engine = MLPredictorEngine()

@app.get("/health", response_model=HealthResponse)
async def health_check():
    """Health check endpoint"""
    return engine.get_health()

@app.get("/")
async def root():
    """Root endpoint"""
    return {
        "service": "Pump.fun ML Predictor",
        "version": "1.0.0",
        "status": "running",
        "endpoints": ["/health", "/predict", "/stats"],
    }

@app.post("/predict", response_model=PredictionResponse)
async def predict(request: PredictionRequest):
    """
    Main prediction endpoint.
    
    Returns pump/rug probability and recommendation.
    """
    try:
        return engine.predict(request)
    except Exception as e:
        logger.error(f"Prediction error: {e}")
        raise HTTPException(status_code=500, detail=str(e))

@app.get("/stats")
async def get_stats():
    """Get prediction statistics"""
    health = engine.get_health()
    return {
        "predictions_served": health.predictions_served,
        "avg_latency_ms": health.avg_latency_ms,
        "uptime_seconds": health.uptime_seconds,
        "model_loaded": health.model_loaded,
        "cache_size": len(engine.prediction_cache),
        "feature_weights": FEATURE_WEIGHTS,
    }

# ============================================================================
# MAIN
# ============================================================================

if __name__ == "__main__":
    logger.info(f"🚀 Starting ML Predictor Service on {HOST}:{PORT}")
    logger.info(f"   Model path: {MODEL_PATH}")
    logger.info(f"   Model loaded: {engine.model_loaded}")
    
    uvicorn.run(
        app, 
        host=HOST, 
        port=PORT,
        log_level="info",
    )
