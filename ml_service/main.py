#!/usr/bin/env python3
"""
ML Predictor Service for Pump.fun Sniper Bot (Starlette version)
With ONLINE LEARNING (Adaptive Weights) - Model learns from trade results!

Uses Starlette instead of FastAPI to avoid Pydantic compatibility issues on Python 3.13
"""

import os
import sys
import time
import json
import numpy as np
from datetime import datetime, timezone
from pathlib import Path
from threading import Lock

import uvicorn
from starlette.applications import Starlette
from starlette.responses import JSONResponse
from starlette.routing import Route
from starlette.requests import Request

import logging

logging.basicConfig(level=logging.INFO, format='%(asctime)s | %(levelname)s | %(message)s')
logger = logging.getLogger(__name__)

PORT = int(os.getenv("ML_SERVICE_PORT", "5000"))
HOST = os.getenv("ML_SERVICE_HOST", "0.0.0.0")

# Path for persistent weights storage
WEIGHTS_FILE = Path(__file__).parent / "model_weights.json"
TRAINING_LOG = Path(__file__).parent / "training_history.jsonl"

# Default weights (used if no saved weights exist)
DEFAULT_WEIGHTS = {
    "velocity_pattern": 0.20,
    "volume_acceleration": 0.15,
    "buyer_diversity": 0.15,
    "social_momentum": 0.10,
    "creator_history": 0.20,
    "price_stability": 0.10,
    "time_pattern": 0.10,
}

# Learning parameters
LEARNING_RATE = 0.15  # How fast to adapt (AGGRESSIVE - 3x faster learning)
MIN_WEIGHT = 0.05     # Minimum weight for any feature (increased to prevent dead features)
MAX_WEIGHT = 0.35     # Maximum weight for any feature (slightly reduced for balance)
WEIGHT_DECAY = 0.001  # Slight decay towards default (prevents overfitting)


def load_weights() -> dict:
    """Load weights from file or return defaults"""
    if WEIGHTS_FILE.exists():
        try:
            with open(WEIGHTS_FILE, "r") as f:
                data = json.load(f)
                weights = data.get("weights", DEFAULT_WEIGHTS.copy())
                logger.info(f"Loaded weights from {WEIGHTS_FILE}")
                return weights
        except Exception as e:
            logger.warning(f"Failed to load weights: {e}, using defaults")
    return DEFAULT_WEIGHTS.copy()


def save_weights(weights: dict, stats: dict = None):
    """Save weights to file with metadata"""
    data = {
        "weights": weights,
        "updated_at": datetime.now(timezone.utc).isoformat(),
        "stats": stats or {},
    }
    try:
        with open(WEIGHTS_FILE, "w") as f:
            json.dump(data, f, indent=2)
        logger.info(f"Saved weights to {WEIGHTS_FILE}")
    except Exception as e:
        logger.error(f"Failed to save weights: {e}")


def log_training_event(event: dict):
    """Append training event to history log (for analysis)"""
    try:
        with open(TRAINING_LOG, "a") as f:
            event["timestamp"] = datetime.now(timezone.utc).isoformat()
            f.write(json.dumps(event) + "\n")
    except Exception as e:
        logger.warning(f"Failed to log training event: {e}")


class MLPredictor:
    def __init__(self):
        self.start_time = time.time()
        self.predictions_count = 0
        self.total_latency_ms = 0.0
        self.cache = {}
        self.weights_lock = Lock()
        
        # Load persistent weights
        self.feature_weights = load_weights()
        
        # Training statistics
        self.training_stats = {
            "total_trains": 0,
            "profitable_trades": 0,
            "losing_trades": 0,
            "last_train_at": None,
        }
        
        logger.info(f"ML Predictor initialized with ADAPTIVE WEIGHTS")
        logger.info(f"Current weights: {self.feature_weights}")
    
    def extract_features(self, req):
        features = {}
        velocity_data = req.get("velocity_data", [])
        
        if len(velocity_data) >= 3:
            volumes = np.array([d[1] if isinstance(d, (list, tuple)) else d for d in velocity_data])
            if len(volumes) > 1:
                growth = np.diff(volumes)
                avg_growth = np.mean(growth)
                features["velocity_pattern"] = float(np.clip(0.5 + avg_growth / 5.0, 0, 1))
            else:
                features["velocity_pattern"] = 0.5
        else:
            features["velocity_pattern"] = 0.5
        
        sol_pumped = req.get("sol_pumped", 1.0)
        if sol_pumped < 0.5:
            features["volume_acceleration"] = 0.6
        elif sol_pumped < 2.0:
            features["volume_acceleration"] = 0.7
        elif sol_pumped < 5.0:
            features["volume_acceleration"] = 0.5
        else:
            features["volume_acceleration"] = 0.3
        
        tx_count = req.get("tx_count", 1)
        buyer_count = req.get("buyer_count", 1)
        if tx_count > 0:
            features["buyer_diversity"] = min(1.0, buyer_count / max(1, tx_count * 0.7))
        else:
            features["buyer_diversity"] = 0.5
        
        features["social_momentum"] = req.get("social_score", 0.5)
        features["creator_history"] = req.get("creator_win_rate", 0.5)
        features["price_stability"] = 0.6
        
        now = datetime.now(timezone.utc)
        hour = now.hour
        if 14 <= hour <= 22:
            features["time_pattern"] = 0.8
        elif 10 <= hour <= 14:
            features["time_pattern"] = 0.6
        else:
            features["time_pattern"] = 0.4
        
        return features
    
    def predict(self, req):
        start = time.time()
        mint_address = req.get("mint_address", "unknown")
        
        if mint_address in self.cache:
            cached, ts = self.cache[mint_address]
            if time.time() - ts < 5.0:
                return cached
        
        features = self.extract_features(req)
        
        # Use adaptive weights (thread-safe read)
        with self.weights_lock:
            weights = self.feature_weights.copy()
        
        weighted_sum = sum(features.get(k, 0.5) * v for k, v in weights.items())
        total_weight = sum(weights.values())
        base_score = weighted_sum / total_weight if total_weight > 0 else 0.5
        
        pump_prob = base_score
        rug_prob = 1.0 - base_score
        
        if features["creator_history"] > 0.7:
            pump_prob = min(1.0, pump_prob * 1.2)
        elif features["creator_history"] < 0.3:
            rug_prob = min(1.0, rug_prob * 1.3)
        
        if features["social_momentum"] > 0.8:
            pump_prob = min(1.0, pump_prob * 1.15)
        
        total = pump_prob + rug_prob
        if total > 0:
            pump_prob /= total
            rug_prob /= total
        
        feature_std = np.std(list(features.values()))
        confidence = max(0.5, 1.0 - feature_std * 2)
        
        risk_score = rug_prob * 0.6 + (1 - features["creator_history"]) * 0.2 + (1 - features["buyer_diversity"]) * 0.2
        
        predicted_gain = 50.0 + pump_prob * 100 if pump_prob > 0.7 else pump_prob * 50
        
        time_to_peak = 60 if features["velocity_pattern"] > 0.7 else 180 if features["velocity_pattern"] > 0.5 else 600
        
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
        
        response = {
            "pump_probability": round(pump_prob, 4),
            "rug_probability": round(rug_prob, 4),
            "model_confidence": round(confidence, 4),
            "predicted_max_gain_pct": round(predicted_gain, 2),
            "predicted_time_to_peak_sec": round(time_to_peak, 1),
            "risk_score": round(float(np.clip(risk_score, 0, 1)), 4),
            "recommendation": recommendation,
            "feature_scores": {k: round(v * 100, 1) for k, v in features.items()},
            "current_weights": {k: round(v, 4) for k, v in weights.items()},  # Include for debugging
        }
        
        latency = (time.time() - start) * 1000
        self.predictions_count += 1
        self.total_latency_ms += latency
        self.cache[mint_address] = (response, time.time())
        
        logger.info(f"ML {mint_address[:8]}... | Pump: {pump_prob*100:.1f}% | {recommendation} | {latency:.1f}ms")
        
        return response
    
    def train(self, features: dict, result: str, pnl_percent: float = 0.0):
        """
        Update weights based on trade outcome.
        
        Args:
            features: dict of feature_name -> feature_value (0-1)
            result: "PROFIT" or "LOSS"
            pnl_percent: actual P&L percentage (optional, for weighted learning)
        """
        is_profit = result.upper() == "PROFIT"
        
        # Calculate learning intensity based on P&L magnitude
        # Bigger wins/losses = stronger signal
        intensity = min(1.0, abs(pnl_percent) / 50.0) if pnl_percent != 0 else 0.5
        effective_lr = LEARNING_RATE * (0.5 + intensity)
        
        with self.weights_lock:
            old_weights = self.feature_weights.copy()
            
            for feature_name, feature_value in features.items():
                if feature_name not in self.feature_weights:
                    continue
                
                current_weight = self.feature_weights[feature_name]
                
                # Feature was HIGH (>0.6) and trade was PROFITABLE
                # => This feature predicted correctly, INCREASE weight
                if feature_value > 0.6 and is_profit:
                    delta = effective_lr * (feature_value - 0.5)
                    self.feature_weights[feature_name] = min(MAX_WEIGHT, current_weight + delta)
                
                # Feature was HIGH (>0.6) and trade was LOSS
                # => This feature predicted wrongly, DECREASE weight
                elif feature_value > 0.6 and not is_profit:
                    delta = effective_lr * (feature_value - 0.5)
                    self.feature_weights[feature_name] = max(MIN_WEIGHT, current_weight - delta)
                
                # Feature was LOW (<0.4) and trade was PROFITABLE
                # => Low feature correctly predicted "don't trust high values" - slight increase
                elif feature_value < 0.4 and is_profit:
                    delta = effective_lr * 0.3 * (0.5 - feature_value)
                    self.feature_weights[feature_name] = min(MAX_WEIGHT, current_weight + delta)
                
                # Feature was LOW (<0.4) and trade was LOSS  
                # => Expected - no strong signal either way
                # Apply slight decay towards default
                default = DEFAULT_WEIGHTS.get(feature_name, 0.15)
                decay_delta = WEIGHT_DECAY * (default - current_weight)
                self.feature_weights[feature_name] += decay_delta
            
            # Normalize weights to sum to ~1.0
            total = sum(self.feature_weights.values())
            if total > 0:
                for k in self.feature_weights:
                    self.feature_weights[k] /= total
            
            new_weights = self.feature_weights.copy()
        
        # Update stats
        self.training_stats["total_trains"] += 1
        if is_profit:
            self.training_stats["profitable_trades"] += 1
        else:
            self.training_stats["losing_trades"] += 1
        self.training_stats["last_train_at"] = datetime.now(timezone.utc).isoformat()
        
        # Persist weights
        save_weights(new_weights, self.training_stats)
        
        # Log training event
        log_training_event({
            "result": result,
            "pnl_percent": pnl_percent,
            "features": features,
            "old_weights": old_weights,
            "new_weights": new_weights,
        })
        
        # Calculate weight changes for logging
        changes = {k: round(new_weights[k] - old_weights[k], 4) for k in new_weights}
        significant_changes = {k: v for k, v in changes.items() if abs(v) > 0.001}
        
        logger.info(f"🧠 TRAIN: {result} ({pnl_percent:+.1f}%) | Changes: {significant_changes}")
        
        return {
            "status": "weights_updated",
            "result": result,
            "pnl_percent": pnl_percent,
            "weight_changes": changes,
            "new_weights": new_weights,
            "training_stats": self.training_stats,
        }
    
    def get_health(self):
        return {
            "status": "healthy",
            "model_loaded": True,
            "mode": "ADAPTIVE_LEARNING",
            "uptime_seconds": round(time.time() - self.start_time, 2),
            "predictions_served": self.predictions_count,
            "avg_latency_ms": round(self.total_latency_ms / max(1, self.predictions_count), 2),
            "training_stats": self.training_stats,
            "current_weights": {k: round(v, 4) for k, v in self.feature_weights.items()},
        }
    
    def get_weights(self):
        with self.weights_lock:
            return self.feature_weights.copy()
    
    def reset_weights(self):
        """Reset weights to defaults (emergency)"""
        with self.weights_lock:
            self.feature_weights = DEFAULT_WEIGHTS.copy()
        save_weights(self.feature_weights, {"reset": True})
        logger.warning("⚠️ Weights reset to defaults!")
        return self.feature_weights


predictor = MLPredictor()


# === ENDPOINTS ===

async def health(request):
    return JSONResponse(predictor.get_health())


async def root(request):
    return JSONResponse({
        "service": "Pump.fun ML Predictor",
        "status": "running",
        "version": "2.0.0-adaptive",
        "mode": "ONLINE_LEARNING",
    })


async def predict_endpoint(request):
    try:
        body = await request.json()
        result = predictor.predict(body)
        return JSONResponse(result)
    except Exception as e:
        logger.error(f"Predict error: {e}")
        return JSONResponse({"error": str(e)}, status_code=500)


async def train_endpoint(request):
    """
    Train the model with a trade result.
    
    Expected body:
    {
        "features": {
            "velocity_pattern": 0.7,
            "volume_acceleration": 0.5,
            ...
        },
        "result": "PROFIT" | "LOSS",
        "pnl_percent": 25.5  // optional
    }
    """
    try:
        body = await request.json()
        
        features = body.get("features", {})
        result = body.get("result", "LOSS")
        pnl_percent = body.get("pnl_percent", 0.0)
        
        if not features:
            return JSONResponse({"error": "No features provided"}, status_code=400)
        
        response = predictor.train(features, result, pnl_percent)
        return JSONResponse(response)
    
    except Exception as e:
        logger.error(f"Train error: {e}")
        return JSONResponse({"error": str(e)}, status_code=500)


async def weights_endpoint(request):
    """Get current weights"""
    return JSONResponse({
        "weights": predictor.get_weights(),
        "defaults": DEFAULT_WEIGHTS,
    })


async def reset_weights_endpoint(request):
    """Reset weights to defaults (POST only)"""
    if request.method != "POST":
        return JSONResponse({"error": "Use POST"}, status_code=405)
    
    new_weights = predictor.reset_weights()
    return JSONResponse({
        "status": "reset",
        "weights": new_weights,
    })


app = Starlette(routes=[
    Route("/", root),
    Route("/health", health),
    Route("/predict", predict_endpoint, methods=["POST"]),
    Route("/train", train_endpoint, methods=["POST"]),
    Route("/weights", weights_endpoint),
    Route("/weights/reset", reset_weights_endpoint, methods=["POST"]),
])


if __name__ == "__main__":
    logger.info(f"🚀 Starting ML Service v2.0 (ADAPTIVE) on {HOST}:{PORT}")
    logger.info(f"📊 Weights file: {WEIGHTS_FILE}")
    uvicorn.run(app, host=HOST, port=PORT, log_level="info")
