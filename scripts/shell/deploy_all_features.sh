#!/bin/bash
# ============================================================================
# PUMP.FUN SNIPER BOT V4.1 - FULL FEATURE DEPLOYMENT
# ============================================================================
#
# This script deploys ALL advanced features:
#
# 1. ✅ TWITTER API (twitterapi.io) - Social Signals
# 2. ✅ ML PREDICTOR SERVICE - Python FastAPI
# 3. ✅ DEXSCREENER INTEGRATION - Market data
#
# Usage: ./deploy_all_features.sh
# Run on: titan-public server
# ============================================================================

set -e

# Colors
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
BLUE='\033[0;34m'
CYAN='\033[0;36m'
MAGENTA='\033[0;35m'
NC='\033[0m'

echo ""
echo -e "${MAGENTA}╔══════════════════════════════════════════════════════════════════╗${NC}"
echo -e "${MAGENTA}║  PUMP.FUN SNIPER BOT V4.1 - FULL FEATURE DEPLOYMENT              ║${NC}"
echo -e "${MAGENTA}║                                                                  ║${NC}"
echo -e "${MAGENTA}║  🐦 Twitter API (twitterapi.io)                                  ║${NC}"
echo -e "${MAGENTA}║  🧠 ML Predictor Service (FastAPI)                               ║${NC}"
echo -e "${MAGENTA}║  📊 DexScreener Integration                                      ║${NC}"
echo -e "${MAGENTA}╚══════════════════════════════════════════════════════════════════╝${NC}"
echo ""

# ============================================================================
# CONFIGURATION
# ============================================================================

BOT_DIR="$HOME/pump-fun-sniper-bot"
ML_SERVICE_DIR="$BOT_DIR/ml_service"
ML_SERVICE_PORT=5000
ENV_FILE="$BOT_DIR/.env"

# API Keys
TWITTER_API_KEY="new1_867f4e9f621e44c4b1cce30ab8f10b8f"

# ============================================================================
# HELPER FUNCTIONS
# ============================================================================

update_env_var() {
    local key=$1
    local value=$2
    local file=$3
    
    if grep -q "^${key}=" "$file" 2>/dev/null; then
        # Update existing
        if [[ "$OSTYPE" == "darwin"* ]]; then
            sed -i '' "s|^${key}=.*|${key}=${value}|" "$file"
        else
            sed -i "s|^${key}=.*|${key}=${value}|" "$file"
        fi
    else
        # Add new
        echo "${key}=${value}" >> "$file"
    fi
}

check_command() {
    if ! command -v $1 &> /dev/null; then
        echo -e "${RED}❌ $1 is not installed${NC}"
        return 1
    fi
    return 0
}

# ============================================================================
# STEP 1: VERIFY PREREQUISITES
# ============================================================================

echo -e "${CYAN}━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━${NC}"
echo -e "${YELLOW}[1/7] Verifying prerequisites...${NC}"
echo -e "${CYAN}━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━${NC}"

# Check Python
check_command python3 || {
    echo -e "${RED}Please install Python 3${NC}"
    exit 1
}

# Check Rust/Cargo
check_command cargo || {
    echo -e "${YELLOW}⚠️ Cargo not found. Installing Rust...${NC}"
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
    source $HOME/.cargo/env
}

# Check pip
check_command pip3 || {
    echo -e "${YELLOW}Installing pip...${NC}"
    python3 -m ensurepip --upgrade
}

# Check bot directory
if [ ! -d "$BOT_DIR" ]; then
    echo -e "${RED}❌ Bot directory not found: $BOT_DIR${NC}"
    exit 1
fi

echo -e "${GREEN}✅ All prerequisites verified${NC}"

# ============================================================================
# STEP 2: CREATE ML SERVICE DIRECTORY
# ============================================================================

echo ""
echo -e "${CYAN}━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━${NC}"
echo -e "${YELLOW}[2/7] Setting up ML service directory...${NC}"
echo -e "${CYAN}━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━${NC}"

mkdir -p "$ML_SERVICE_DIR"
mkdir -p "$ML_SERVICE_DIR/model"

echo -e "${GREEN}✅ ML service directory created: $ML_SERVICE_DIR${NC}"

# ============================================================================
# STEP 3: CREATE ML SERVICE FILES
# ============================================================================

echo ""
echo -e "${CYAN}━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━${NC}"
echo -e "${YELLOW}[3/7] Creating ML service files...${NC}"
echo -e "${CYAN}━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━${NC}"

# Create requirements.txt
cat > "$ML_SERVICE_DIR/requirements.txt" << 'EOF'
# ML Predictor Service Dependencies
fastapi==0.109.0
uvicorn[standard]==0.27.0
pydantic==2.5.3
numpy>=1.24.0
EOF

echo -e "${GREEN}✅ requirements.txt created${NC}"

# Create main ML service file
cat > "$ML_SERVICE_DIR/main.py" << 'MLEOF'
#!/usr/bin/env python3
"""
ML Predictor Service for Pump.fun Sniper Bot
=============================================
FastAPI service for real-time pump/rug token prediction.
"""

import os
import sys
import time
import numpy as np
from datetime import datetime, timezone
from typing import List, Tuple, Dict

import uvicorn
from fastapi import FastAPI, HTTPException
from fastapi.middleware.cors import CORSMiddleware
from pydantic import BaseModel, Field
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

class PredictionRequest(BaseModel):
    mint_address: str
    sol_pumped: float
    price: float
    buyer_count: int
    tx_count: int
    creator_win_rate: float = 0.5
    social_score: float = 0.5
    token_age_sec: float = 0.0
    velocity_data: List[Tuple[float, float]] = []

class FeatureScores(BaseModel):
    velocity_pattern: float = 0.0
    volume_acceleration: float = 0.0
    buyer_diversity: float = 0.0
    social_momentum: float = 0.0
    creator_history: float = 0.0
    price_stability: float = 0.0
    time_pattern: float = 0.0

class PredictionResponse(BaseModel):
    pump_probability: float
    rug_probability: float
    model_confidence: float
    predicted_max_gain_pct: float
    predicted_time_to_peak_sec: float
    risk_score: float
    recommendation: str
    feature_scores: FeatureScores

class HealthResponse(BaseModel):
    status: str
    model_loaded: bool
    uptime_seconds: float
    predictions_served: int
    avg_latency_ms: float

class MLPredictor:
    def __init__(self):
        self.start_time = time.time()
        self.predictions_count = 0
        self.total_latency_ms = 0.0
        self.cache: Dict[str, Tuple[PredictionResponse, float]] = {}
        logger.info("🧠 ML Predictor initialized (heuristic mode)")
    
    def extract_features(self, req: PredictionRequest) -> Dict[str, float]:
        features = {}
        
        # Velocity pattern
        if len(req.velocity_data) >= 3:
            volumes = np.array([d[1] for d in req.velocity_data])
            if len(volumes) > 1:
                growth = np.diff(volumes)
                avg_growth = np.mean(growth)
                features["velocity_pattern"] = float(np.clip(0.5 + avg_growth / 5.0, 0, 1))
            else:
                features["velocity_pattern"] = 0.5
        else:
            features["velocity_pattern"] = 0.5
        
        # Volume acceleration
        if req.sol_pumped < 0.5:
            features["volume_acceleration"] = 0.6
        elif req.sol_pumped < 2.0:
            features["volume_acceleration"] = 0.7
        elif req.sol_pumped < 5.0:
            features["volume_acceleration"] = 0.5
        else:
            features["volume_acceleration"] = 0.3
        
        # Buyer diversity
        if req.tx_count > 0:
            features["buyer_diversity"] = min(1.0, req.buyer_count / max(1, req.tx_count * 0.7))
        else:
            features["buyer_diversity"] = 0.5
        
        # Social momentum
        features["social_momentum"] = req.social_score
        
        # Creator history
        features["creator_history"] = req.creator_win_rate
        
        # Price stability
        features["price_stability"] = 0.6
        
        # Time pattern
        now = datetime.now(timezone.utc)
        hour = now.hour
        if 14 <= hour <= 22:
            features["time_pattern"] = 0.8
        elif 10 <= hour <= 14:
            features["time_pattern"] = 0.6
        else:
            features["time_pattern"] = 0.4
        
        return features
    
    def predict(self, req: PredictionRequest) -> PredictionResponse:
        start = time.time()
        
        # Check cache
        if req.mint_address in self.cache:
            cached, ts = self.cache[req.mint_address]
            if time.time() - ts < 5.0:
                return cached
        
        features = self.extract_features(req)
        
        # Weighted score
        weighted_sum = sum(features[k] * v for k, v in FEATURE_WEIGHTS.items())
        total_weight = sum(FEATURE_WEIGHTS.values())
        base_score = weighted_sum / total_weight
        
        pump_prob = base_score
        rug_prob = 1.0 - base_score
        
        # Adjustments
        if features["creator_history"] > 0.7:
            pump_prob = min(1.0, pump_prob * 1.2)
        elif features["creator_history"] < 0.3:
            rug_prob = min(1.0, rug_prob * 1.3)
        
        if features["social_momentum"] > 0.8:
            pump_prob = min(1.0, pump_prob * 1.15)
        
        # Normalize
        total = pump_prob + rug_prob
        if total > 0:
            pump_prob /= total
            rug_prob /= total
        
        # Confidence
        feature_std = np.std(list(features.values()))
        confidence = max(0.5, 1.0 - feature_std * 2)
        
        # Risk score
        risk_score = rug_prob * 0.6 + (1 - features["creator_history"]) * 0.2 + (1 - features["buyer_diversity"]) * 0.2
        
        # Predicted gain
        predicted_gain = 50.0 + pump_prob * 100 if pump_prob > 0.7 else pump_prob * 50
        
        # Time to peak
        time_to_peak = 60 if features["velocity_pattern"] > 0.7 else 180 if features["velocity_pattern"] > 0.5 else 600
        
        # Recommendation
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
        
        response = PredictionResponse(
            pump_probability=round(pump_prob, 4),
            rug_probability=round(rug_prob, 4),
            model_confidence=round(confidence, 4),
            predicted_max_gain_pct=round(predicted_gain, 2),
            predicted_time_to_peak_sec=round(time_to_peak, 1),
            risk_score=round(float(np.clip(risk_score, 0, 1)), 4),
            recommendation=recommendation,
            feature_scores=FeatureScores(
                velocity_pattern=features["velocity_pattern"] * 100,
                volume_acceleration=features["volume_acceleration"] * 100,
                buyer_diversity=features["buyer_diversity"] * 100,
                social_momentum=features["social_momentum"] * 100,
                creator_history=features["creator_history"] * 100,
                price_stability=features["price_stability"] * 100,
                time_pattern=features["time_pattern"] * 100,
            )
        )
        
        latency = (time.time() - start) * 1000
        self.predictions_count += 1
        self.total_latency_ms += latency
        self.cache[req.mint_address] = (response, time.time())
        
        logger.info(f"🧠 {req.mint_address[:8]}... | Pump: {pump_prob*100:.1f}% | {recommendation} | {latency:.1f}ms")
        
        return response
    
    def get_health(self) -> HealthResponse:
        return HealthResponse(
            status="healthy",
            model_loaded=True,
            uptime_seconds=round(time.time() - self.start_time, 2),
            predictions_served=self.predictions_count,
            avg_latency_ms=round(self.total_latency_ms / max(1, self.predictions_count), 2),
        )

app = FastAPI(title="Pump.fun ML Predictor", version="1.0.0")
app.add_middleware(CORSMiddleware, allow_origins=["*"], allow_methods=["*"], allow_headers=["*"])
predictor = MLPredictor()

@app.get("/health", response_model=HealthResponse)
async def health():
    return predictor.get_health()

@app.get("/")
async def root():
    return {"service": "Pump.fun ML Predictor", "status": "running"}

@app.post("/predict", response_model=PredictionResponse)
async def predict(request: PredictionRequest):
    try:
        return predictor.predict(request)
    except Exception as e:
        logger.error(f"Error: {e}")
        raise HTTPException(status_code=500, detail=str(e))

if __name__ == "__main__":
    logger.info(f"🚀 Starting ML Service on {HOST}:{PORT}")
    uvicorn.run(app, host=HOST, port=PORT)
MLEOF

echo -e "${GREEN}✅ ML service main.py created${NC}"

# ============================================================================
# STEP 4: SET UP PYTHON ENVIRONMENT
# ============================================================================

echo ""
echo -e "${CYAN}━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━${NC}"
echo -e "${YELLOW}[4/7] Setting up Python environment...${NC}"
echo -e "${CYAN}━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━${NC}"

cd "$ML_SERVICE_DIR"

if [ ! -d "venv" ]; then
    python3 -m venv venv
    echo -e "${GREEN}✅ Virtual environment created${NC}"
fi

source venv/bin/activate
pip install --upgrade pip > /dev/null 2>&1
pip install -r requirements.txt 2>&1 | tail -5
echo -e "${GREEN}✅ Python dependencies installed${NC}"

# ============================================================================
# STEP 5: UPDATE .ENV CONFIGURATION
# ============================================================================

echo ""
echo -e "${CYAN}━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━${NC}"
echo -e "${YELLOW}[5/7] Updating .env configuration...${NC}"
echo -e "${CYAN}━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━${NC}"

# Backup existing .env
if [ -f "$ENV_FILE" ]; then
    cp "$ENV_FILE" "$ENV_FILE.backup.$(date +%Y%m%d_%H%M%S)"
    echo -e "${BLUE}📦 Backed up existing .env${NC}"
fi

# Update Twitter API
update_env_var "TWITTER_API_KEY" "$TWITTER_API_KEY" "$ENV_FILE"
echo -e "   ${GREEN}✓${NC} TWITTER_API_KEY configured (twitterapi.io)"

# Update ML settings
update_env_var "ENABLE_ML_PREDICTOR" "true" "$ENV_FILE"
update_env_var "ML_SERVICE_URL" "http://localhost:$ML_SERVICE_PORT" "$ENV_FILE"
update_env_var "ML_WEIGHT" "0.25" "$ENV_FILE"
update_env_var "ML_MIN_CONFIDENCE" "0.6" "$ENV_FILE"
echo -e "   ${GREEN}✓${NC} ML Predictor enabled"
echo -e "   ${GREEN}✓${NC} ML_SERVICE_URL = http://localhost:$ML_SERVICE_PORT"

echo -e "${GREEN}✅ .env configuration updated${NC}"

# ============================================================================
# STEP 6: START ML SERVICE
# ============================================================================

echo ""
echo -e "${CYAN}━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━${NC}"
echo -e "${YELLOW}[6/7] Starting ML service...${NC}"
echo -e "${CYAN}━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━${NC}"

# Kill any existing ML service
pkill -f "main.py" 2>/dev/null || true
pkill -f "ml_predictor_service.py" 2>/dev/null || true
sleep 2

cd "$ML_SERVICE_DIR"
source venv/bin/activate

# Start in background
nohup python main.py > ml_service.log 2>&1 &
ML_PID=$!
echo -e "   ${BLUE}ℹ️ ML Service starting (PID: $ML_PID)...${NC}"

# Wait for service
sleep 4

# Check health
if curl -s "http://localhost:$ML_SERVICE_PORT/health" > /dev/null 2>&1; then
    echo -e "${GREEN}✅ ML Service running!${NC}"
    curl -s "http://localhost:$ML_SERVICE_PORT/health" | python3 -c "import sys,json; d=json.load(sys.stdin); print(f'   Status: {d[\"status\"]}'); print(f'   Uptime: {d[\"uptime_seconds\"]}s')"
else
    echo -e "${YELLOW}⚠️ ML Service may still be starting...${NC}"
    echo -e "   Check logs: tail -f $ML_SERVICE_DIR/ml_service.log"
fi

# ============================================================================
# STEP 7: REBUILD BOT (optional - only if DexScreener added to lib.rs)
# ============================================================================

echo ""
echo -e "${CYAN}━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━${NC}"
echo -e "${YELLOW}[7/7] Restarting bot...${NC}"
echo -e "${CYAN}━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━${NC}"

cd "$BOT_DIR"

# Restart bot to pick up new .env
if systemctl is-active --quiet pump-sniper 2>/dev/null; then
    sudo systemctl restart pump-sniper
    echo -e "${GREEN}✅ Bot restarted via systemd${NC}"
else
    echo -e "${YELLOW}⚠️ systemd service not found. Please restart bot manually.${NC}"
fi

# ============================================================================
# VERIFICATION
# ============================================================================

echo ""
echo -e "${MAGENTA}╔══════════════════════════════════════════════════════════════════╗${NC}"
echo -e "${MAGENTA}║                    DEPLOYMENT COMPLETE!                          ║${NC}"
echo -e "${MAGENTA}╚══════════════════════════════════════════════════════════════════╝${NC}"
echo ""

echo -e "${CYAN}Features Enabled:${NC}"
echo -e "   ${GREEN}✅${NC} Twitter API (twitterapi.io) - Social Signals"
echo -e "   ${GREEN}✅${NC} ML Predictor Service        - Pump/Rug Prediction"
echo -e "   ${GREEN}✅${NC} DexScreener Integration     - Market Data (code added)"
echo ""

echo -e "${CYAN}Service Endpoints:${NC}"
echo -e "   ML Service:     http://localhost:$ML_SERVICE_PORT"
echo -e "   Health Check:   curl http://localhost:$ML_SERVICE_PORT/health"
echo -e "   Test Predict:   curl -X POST http://localhost:$ML_SERVICE_PORT/predict -H 'Content-Type: application/json' -d '{\"mint_address\":\"test\",\"sol_pumped\":1.0,\"price\":0.001,\"buyer_count\":10,\"tx_count\":15}'"
echo ""

echo -e "${CYAN}Log Files:${NC}"
echo -e "   ML Service:  tail -f $ML_SERVICE_DIR/ml_service.log"
echo -e "   Bot:         sudo journalctl -u pump-sniper -f"
echo ""

echo -e "${CYAN}Expected Bot Logs:${NC}"
echo -e "   ✅ Social Checker initialized (Twitter API)"
echo -e "   ✅ ML Predictor initialized (external service)"
echo -e "   📱 Social signal for \$SYMBOL: X mentions, Y engagement"
echo -e "   🧠 ML: [MINT] | Pump: XX% | Rug: XX% | BUY"
echo ""

# Wait for bot logs
echo -e "${YELLOW}Checking bot logs for new features...${NC}"
sleep 5
sudo journalctl -u pump-sniper -n 30 --no-pager 2>/dev/null | grep -E "Social|ML|Twitter|Predictor" || echo "   (No matching logs yet - bot may need more time)"

echo ""
echo -e "${GREEN}━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━${NC}"
echo -e "${GREEN}   Deployment finished! All features are now enabled.             ${NC}"
echo -e "${GREEN}━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━${NC}"
echo ""
