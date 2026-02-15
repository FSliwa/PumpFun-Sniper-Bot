#!/bin/bash
# TITAN V5 ML Service Deployment Script
# ======================================

set -e

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SERVER="titan-public"
REMOTE_DIR="/root/ml_service"

echo "=================================================="
echo "TITAN V5 ML Service Deployment"
echo "=================================================="

# 1. Install dependencies locally
echo ""
echo "[1/6] Installing local dependencies..."
cd "$SCRIPT_DIR"
pip install -r requirements.txt --quiet

# 2. Generate dataset if not exists
echo ""
echo "[2/6] Checking dataset..."
if [ ! -f "datasets/massive_dataset_10M_*.parquet" ]; then
    echo "Generating 10M sample dataset (this may take a while)..."
    python generate_massive_dataset_v2.py --target 10000000 --workers 8
else
    echo "Dataset already exists."
fi

# 3. Create remote directory
echo ""
echo "[3/6] Setting up remote server..."
ssh $SERVER "mkdir -p $REMOTE_DIR/models $REMOTE_DIR/datasets"

# 4. Copy files to server
echo ""
echo "[4/6] Copying files to server..."
scp semantic_kernel_ml_service.py $SERVER:$REMOTE_DIR/
scp requirements.txt $SERVER:$REMOTE_DIR/
scp generate_massive_dataset_v2.py $SERVER:$REMOTE_DIR/

# Copy models if exist
if [ -d "models" ]; then
    scp -r models/* $SERVER:$REMOTE_DIR/models/ 2>/dev/null || true
fi

# 5. Install dependencies on server
echo ""
echo "[5/6] Installing dependencies on server..."
ssh $SERVER "cd $REMOTE_DIR && pip3 install -r requirements.txt --quiet"

# 6. Create systemd service
echo ""
echo "[6/6] Creating systemd service..."
ssh $SERVER "cat > /etc/systemd/system/titan-ml.service << 'EOF'
[Unit]
Description=TITAN V5 ML Service
After=network.target

[Service]
Type=simple
User=root
WorkingDirectory=/root/ml_service
ExecStart=/usr/bin/python3 /root/ml_service/semantic_kernel_ml_service.py --host 0.0.0.0 --port 8765
Restart=always
RestartSec=10
Environment=PYTHONUNBUFFERED=1

[Install]
WantedBy=multi-user.target
EOF"

ssh $SERVER "systemctl daemon-reload && systemctl enable titan-ml && systemctl restart titan-ml"

echo ""
echo "=================================================="
echo "DEPLOYMENT COMPLETE"
echo "=================================================="
echo ""
echo "ML Service running at: http://$SERVER:8765"
echo ""
echo "Commands:"
echo "  View logs:    ssh $SERVER 'journalctl -u titan-ml -f'"
echo "  Status:       ssh $SERVER 'systemctl status titan-ml'"
echo "  Restart:      ssh $SERVER 'systemctl restart titan-ml'"
echo "  Health check: curl http://$SERVER:8765/health"
echo ""
