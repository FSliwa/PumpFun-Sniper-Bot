#!/bin/bash
# ============================================================================
# PUMP.FUN SNIPER BOT - ML Service Deployment Script
# ============================================================================
# 
# This script deploys:
# 1. ML Predictor Python service (FastAPI)
# 2. Updates .env with Twitter API and ML settings
# 3. Rebuilds and restarts the Rust bot
#
# Usage: ./deploy_ml_service.sh
# ============================================================================

set -e

# Colors
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
BLUE='\033[0;34m'
NC='\033[0m' # No Color

echo -e "${BLUE}═══════════════════════════════════════════════════════════════════${NC}"
echo -e "${BLUE}   PUMP.FUN SNIPER BOT - ML Service Deployment                     ${NC}"
echo -e "${BLUE}═══════════════════════════════════════════════════════════════════${NC}"
echo ""

# Configuration
BOT_DIR="$HOME/pump-fun-sniper-bot"
ML_SERVICE_DIR="$BOT_DIR/ml_service"
ML_SERVICE_PORT=5000
TWITTER_API_KEY="new1_867f4e9f621e44c4b1cce30ab8f10b8f"

# ============================================================================
# STEP 1: Verify directories
# ============================================================================
echo -e "${YELLOW}[1/6] Verifying directories...${NC}"

if [ ! -d "$BOT_DIR" ]; then
    echo -e "${RED}ERROR: Bot directory not found at $BOT_DIR${NC}"
    exit 1
fi

mkdir -p "$ML_SERVICE_DIR"
mkdir -p "$ML_SERVICE_DIR/model"
echo -e "${GREEN}✅ Directories verified${NC}"

# ============================================================================
# STEP 2: Copy ML service files
# ============================================================================
echo -e "${YELLOW}[2/6] Copying ML service files...${NC}"

# This script should be run from where the ml_predictor_service.py is located
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

if [ -f "$SCRIPT_DIR/ml_predictor_service.py" ]; then
    cp "$SCRIPT_DIR/ml_predictor_service.py" "$ML_SERVICE_DIR/"
    cp "$SCRIPT_DIR/requirements.txt" "$ML_SERVICE_DIR/"
    echo -e "${GREEN}✅ ML service files copied${NC}"
else
    echo -e "${RED}ERROR: ml_predictor_service.py not found in $SCRIPT_DIR${NC}"
    exit 1
fi

# ============================================================================
# STEP 3: Set up Python virtual environment
# ============================================================================
echo -e "${YELLOW}[3/6] Setting up Python environment...${NC}"

cd "$ML_SERVICE_DIR"

if [ ! -d "venv" ]; then
    python3 -m venv venv
    echo -e "${GREEN}✅ Virtual environment created${NC}"
else
    echo -e "${BLUE}ℹ️ Virtual environment already exists${NC}"
fi

source venv/bin/activate
pip install --upgrade pip > /dev/null 2>&1
pip install -r requirements.txt > /dev/null 2>&1
echo -e "${GREEN}✅ Dependencies installed${NC}"

# ============================================================================
# STEP 4: Update .env configuration
# ============================================================================
echo -e "${YELLOW}[4/6] Updating .env configuration...${NC}"

ENV_FILE="$BOT_DIR/.env"

# Function to update or add env var
update_env() {
    local key=$1
    local value=$2
    if grep -q "^${key}=" "$ENV_FILE" 2>/dev/null; then
        sed -i "s|^${key}=.*|${key}=${value}|" "$ENV_FILE"
    else
        echo "${key}=${value}" >> "$ENV_FILE"
    fi
}

# Update Twitter API
update_env "TWITTER_API_KEY" "$TWITTER_API_KEY"

# Update ML Predictor settings
update_env "ENABLE_ML_PREDICTOR" "true"
update_env "ML_SERVICE_URL" "http://localhost:$ML_SERVICE_PORT"
update_env "ML_WEIGHT" "0.25"
update_env "ML_MIN_CONFIDENCE" "0.6"

echo -e "${GREEN}✅ .env updated with Twitter API and ML settings${NC}"

# ============================================================================
# STEP 5: Start ML service
# ============================================================================
echo -e "${YELLOW}[5/6] Starting ML service...${NC}"

# Kill existing ML service if running
pkill -f "ml_predictor_service.py" 2>/dev/null || true
sleep 1

# Start ML service in background
cd "$ML_SERVICE_DIR"
source venv/bin/activate
nohup python ml_predictor_service.py > ml_service.log 2>&1 &
ML_PID=$!

# Wait for service to start
sleep 3

# Check if service is running
if curl -s "http://localhost:$ML_SERVICE_PORT/health" > /dev/null 2>&1; then
    echo -e "${GREEN}✅ ML service started (PID: $ML_PID)${NC}"
else
    echo -e "${YELLOW}⚠️ ML service starting... checking again${NC}"
    sleep 3
    if curl -s "http://localhost:$ML_SERVICE_PORT/health" > /dev/null 2>&1; then
        echo -e "${GREEN}✅ ML service started (PID: $ML_PID)${NC}"
    else
        echo -e "${RED}❌ ML service failed to start. Check logs: $ML_SERVICE_DIR/ml_service.log${NC}"
        tail -20 "$ML_SERVICE_DIR/ml_service.log"
    fi
fi

# ============================================================================
# STEP 6: Rebuild and restart bot
# ============================================================================
echo -e "${YELLOW}[6/6] Rebuilding bot...${NC}"

cd "$BOT_DIR"

# Stop bot
sudo systemctl stop pump-sniper 2>/dev/null || true

# Rebuild
cargo build --release

# Start bot
sudo systemctl start pump-sniper

echo -e "${GREEN}✅ Bot rebuilt and restarted${NC}"

# ============================================================================
# VERIFICATION
# ============================================================================
echo ""
echo -e "${BLUE}═══════════════════════════════════════════════════════════════════${NC}"
echo -e "${BLUE}   DEPLOYMENT COMPLETE - Verification                              ${NC}"
echo -e "${BLUE}═══════════════════════════════════════════════════════════════════${NC}"
echo ""

# Check ML service
echo -e "${YELLOW}ML Service Status:${NC}"
curl -s "http://localhost:$ML_SERVICE_PORT/health" | python3 -m json.tool 2>/dev/null || echo "Service not responding"
echo ""

# Check bot logs for new features
echo -e "${YELLOW}Bot Log (checking for Social/ML):${NC}"
sleep 5
sudo journalctl -u pump-sniper -n 30 --no-pager | grep -E "Social|ML|Twitter|Predictor" || echo "No matching logs yet"

echo ""
echo -e "${GREEN}═══════════════════════════════════════════════════════════════════${NC}"
echo -e "${GREEN}   DEPLOYMENT SUCCESSFUL!                                          ${NC}"
echo -e "${GREEN}═══════════════════════════════════════════════════════════════════${NC}"
echo ""
echo -e "   ML Service:     http://localhost:$ML_SERVICE_PORT"
echo -e "   Twitter API:    Configured (twitterapi.io)"
echo -e "   Bot Status:     systemctl status pump-sniper"
echo -e "   Bot Logs:       sudo journalctl -u pump-sniper -f"
echo -e "   ML Logs:        tail -f $ML_SERVICE_DIR/ml_service.log"
echo ""
