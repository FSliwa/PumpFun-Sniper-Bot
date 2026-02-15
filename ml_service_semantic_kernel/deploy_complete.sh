#!/bin/bash
# TITAN V5 Complete ML + Bot Deployment
# ======================================
# 
# Deploys:
# 1. ML Service (Semantic Kernel based)
# 2. Online Learning Daemon
# 3. Updated Rust bot code
# 4. Configuration updates

set -e

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SERVER="titan-public"
ML_DIR="/root/ml_service"
BOT_DIR="/root/pump-fun-sniper-bot"

echo "=================================================="
echo "TITAN V5 Complete Deployment"
echo "=================================================="
echo "Server: $SERVER"
echo "ML Directory: $ML_DIR"
echo "Bot Directory: $BOT_DIR"
echo "=================================================="

# 1. Create directories on server
echo ""
echo "[1/8] Creating directories..."
ssh $SERVER "mkdir -p $ML_DIR/models $ML_DIR/datasets $ML_DIR/logs"

# 2. Copy ML Service files
echo ""
echo "[2/8] Copying ML Service files..."
scp "$SCRIPT_DIR/semantic_kernel_ml_service.py" $SERVER:$ML_DIR/
scp "$SCRIPT_DIR/generate_massive_dataset_v2.py" $SERVER:$ML_DIR/
scp "$SCRIPT_DIR/backtest_runner.py" $SERVER:$ML_DIR/
scp "$SCRIPT_DIR/online_learning_daemon.py" $SERVER:$ML_DIR/
scp "$SCRIPT_DIR/requirements.txt" $SERVER:$ML_DIR/

# 3. Install Python dependencies on server
echo ""
echo "[3/8] Installing Python dependencies..."
ssh $SERVER "pip3 install --quiet fastapi uvicorn pydantic numpy pandas scikit-learn joblib pyarrow requests httpx python-dotenv 2>/dev/null || pip3 install fastapi uvicorn pydantic numpy pandas scikit-learn joblib pyarrow requests httpx python-dotenv"

# Try to install semantic-kernel (may fail on older Python)
ssh $SERVER "pip3 install --quiet semantic-kernel 2>/dev/null || echo 'semantic-kernel not installed (requires Python 3.10+)'"

# 4. Create ML Service systemd unit
echo ""
echo "[4/8] Creating ML Service systemd unit..."
ssh $SERVER "cat > /etc/systemd/system/titan-ml.service << 'EOF'
[Unit]
Description=TITAN V5 ML Service with Semantic Kernel
After=network.target

[Service]
Type=simple
User=root
WorkingDirectory=/root/ml_service
ExecStart=/usr/bin/python3 /root/ml_service/semantic_kernel_ml_service.py --host 0.0.0.0 --port 8765
Restart=always
RestartSec=10
Environment=PYTHONUNBUFFERED=1
StandardOutput=journal
StandardError=journal

[Install]
WantedBy=multi-user.target
EOF"

# 5. Create Online Learning Daemon systemd unit
echo ""
echo "[5/8] Creating Online Learning Daemon..."
ssh $SERVER "cat > /etc/systemd/system/titan-learning.service << 'EOF'
[Unit]
Description=TITAN V5 Online Learning Daemon
After=titan-ml.service pump-sniper.service
Requires=titan-ml.service

[Service]
Type=simple
User=root
WorkingDirectory=/root/ml_service
ExecStart=/usr/bin/python3 /root/ml_service/online_learning_daemon.py --db /root/pump-sniper/trades.db --ml-url http://localhost:8765 --interval 30
Restart=always
RestartSec=30
Environment=PYTHONUNBUFFERED=1
StandardOutput=journal
StandardError=journal

[Install]
WantedBy=multi-user.target
EOF"

# 6. Update bot configuration for ML service
echo ""
echo "[6/8] Updating bot configuration..."
ssh $SERVER "cd $BOT_DIR && if [ -f config.toml ]; then
    # Add/update ML service URL if not present
    grep -q 'external_ml_service_url' config.toml || echo '
[ml]
external_ml_service_url = \"http://localhost:8765\"
use_builtin_heuristics = true
min_ml_confidence = 0.5
ml_service_timeout_ms = 500
ml_weight_in_final_score = 0.25
rug_hard_skip_threshold = 0.4
enable_adaptive_weights = true
enable_q_learning = true
' >> config.toml
    echo 'Config updated'
else
    echo 'No config.toml found'
fi"

# 7. Reload systemd and start services
echo ""
echo "[7/8] Starting services..."
ssh $SERVER "systemctl daemon-reload && \
    systemctl enable titan-ml titan-learning && \
    systemctl restart titan-ml && \
    sleep 3 && \
    systemctl restart titan-learning"

# 8. Verify services
echo ""
echo "[8/8] Verifying services..."
sleep 3

ML_STATUS=$(ssh $SERVER "curl -s http://localhost:8765/health 2>/dev/null || echo 'OFFLINE'")
BOT_STATUS=$(ssh $SERVER "systemctl is-active pump-sniper 2>/dev/null || echo 'not installed'")
LEARN_STATUS=$(ssh $SERVER "systemctl is-active titan-learning 2>/dev/null || echo 'stopped'")

echo ""
echo "=================================================="
echo "DEPLOYMENT COMPLETE"
echo "=================================================="
echo ""
echo "Service Status:"
echo "  ML Service:     $ML_STATUS"
echo "  Bot:            $BOT_STATUS"
echo "  Learning Daemon: $LEARN_STATUS"
echo ""
echo "Commands:"
echo "  ML logs:        ssh $SERVER 'journalctl -u titan-ml -f'"
echo "  Learning logs:  ssh $SERVER 'journalctl -u titan-learning -f'"
echo "  Bot logs:       ssh $SERVER 'journalctl -u pump-sniper -f'"
echo "  ML status:      curl http://$SERVER:8765/status"
echo ""
echo "ML Service Endpoints:"
echo "  Health:         http://$SERVER:8765/health"
echo "  Status:         http://$SERVER:8765/status"
echo "  Predict:        POST http://$SERVER:8765/predict"
echo "  Trade Outcome:  POST http://$SERVER:8765/trade_outcome"
echo ""
