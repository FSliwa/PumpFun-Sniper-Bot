#!/usr/bin/env python3
"""
ML Predictor Service for Pump.fun Sniper Bot (Starlette version)
Uses Starlette instead of FastAPI to avoid Pydantic compatibility issues on Python 3.13
"""

import os
import sys
import time
import json
import numpy as np
from datetime import datetime, timezone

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

FEATURE_WEIGHTS = {
    "velocity_pattern": 0.20,
    "volume_acceleration": 0.15,
    "buyer_diversity": 0.15,
    "social_momentum": 0.10,
    "creator_history": 0.20,
    "price_stability": 0.10,
    "time_pattern": 0.10,
}

class MLPredictor:
    def __init__(self):
        self.start_time = time.time()
        self.predictions_count = 0
        self.total_latency_ms = 0.0
        self.cache = {}
        logger.info("ML Predictor initialized (heuristic mode)")
    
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
        
        weighted_sum = sum(features[k] * v for k, v in FEATURE_WEIGHTS.items())
        total_weight = sum(FEATURE_WEIGHTS.values())
        base_score = weighted_sum / total_weight
        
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
            "feature_scores": {
                "velocity_pattern": features["velocity_pattern"] * 100,
                "volume_acceleration": features["volume_acceleration"] * 100,
                "buyer_diversity": features["buyer_diversity"] * 100,
                "social_momentum": features["social_momentum"] * 100,
                "creator_history": features["creator_history"] * 100,
                "price_stability": features["price_stability"] * 100,
                "time_pattern": features["time_pattern"] * 100,
            }
        }
        
        latency = (time.time() - start) * 1000
        self.predictions_count += 1
        self.total_latency_ms += latency
        self.cache[mint_address] = (response, time.time())
        
        logger.info(f"ML {mint_address[:8]}... | Pump: {pump_prob*100:.1f}% | {recommendation} | {latency:.1f}ms")
        
        return response
    
    def get_health(self):
        return {
            "status": "healthy",
            "model_loaded": True,
            "uptime_seconds": round(time.time() - self.start_time, 2),
            "predictions_served": self.predictions_count,
            "avg_latency_ms": round(self.total_latency_ms / max(1, self.predictions_count), 2),
        }

predictor = MLPredictor()

async def health(request):
    return JSONResponse(predictor.get_health())

async def root(request):
    return JSONResponse({"service": "Pump.fun ML Predictor", "status": "running", "version": "1.0.0"})

async def predict_endpoint(request):
    try:
        body = await request.json()
        result = predictor.predict(body)
        return JSONResponse(result)
    except Exception as e:
        logger.error(f"Error: {e}")
        return JSONResponse({"error": str(e)}, status_code=500)

app = Starlette(routes=[
    Route("/", root),
    Route("/health", health),
    Route("/predict", predict_endpoint, methods=["POST"]),
])

if __name__ == "__main__":
    logger.info(f"Starting ML Service on {HOST}:{PORT}")
    uvicorn.run(app, host=HOST, port=PORT, log_level="info")
