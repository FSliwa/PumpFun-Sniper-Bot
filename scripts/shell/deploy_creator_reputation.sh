#!/bin/bash
# Deploy Creator Reputation System to pump-fun-sniper-bot
# Usage: Run this script ON THE SERVER (titan-cloudflare)

set -e

echo "🚀 Deploying Creator Reputation System..."

# Navigate to project directory
cd ~/pump-fun-sniper-bot

# Backup current version
echo "📦 Creating backup..."
cp src/database.rs src/database.rs.backup 2>/dev/null || true
cp src/trader.rs src/trader.rs.backup 2>/dev/null || true
cp src/main.rs src/main.rs.backup 2>/dev/null || true

# Extract archive (if you uploaded creator_reputation_update.tar.gz)
if [ -f "creator_reputation_update.tar.gz" ]; then
    echo "📂 Extracting archive..."
    tar -xzf creator_reputation_update.tar.gz
fi

# Build release version
echo "🔨 Building release version..."
cargo build --release

if [ $? -eq 0 ]; then
    echo "✅ Build successful!"
    
    # Stop service
    echo "🛑 Stopping pump-sniper service..."
    sudo systemctl stop pump-sniper
    
    # Restart service
    echo "▶️ Starting pump-sniper service..."
    sudo systemctl start pump-sniper
    
    # Wait for startup
    sleep 3
    
    # Check status
    echo "📊 Service status:"
    sudo systemctl status pump-sniper --no-pager | head -15
    
    echo ""
    echo "📜 Recent logs:"
    sudo journalctl -u pump-sniper --since '10 seconds ago' --no-pager | tail -30
    
    echo ""
    echo "✅ Deployment complete!"
    echo ""
    echo "Creator Reputation features:"
    echo "  ✓ SQLite table: creator_reputation"
    echo "  ✓ In-memory HashMap cache (0ms lookup)"
    echo "  ✓ Auto-blacklist: >= 3 trades + < 20% win rate"
    echo "  ✓ Priority scoring for known creators"
    echo "  ✓ Background sync every 5 minutes"
    
else
    echo "❌ Build failed! Restoring backups..."
    cp src/database.rs.backup src/database.rs 2>/dev/null || true
    cp src/trader.rs.backup src/trader.rs 2>/dev/null || true
    cp src/main.rs.backup src/main.rs 2>/dev/null || true
    exit 1
fi
