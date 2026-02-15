#!/bin/bash
# Force-sell all wallet tokens (emergency cleanup)

set -e

echo "🚨 FORCE SELL: This will sell ALL tokens in the wallet!"
echo "Press Ctrl+C within 5 seconds to cancel..."
sleep 5

cd ~/pump-fun-sniper-bot

# Build force-sell utility
echo "📦 Building force-sell utility..."
cargo build --release --bin force-sell-all

# Run it
echo "💣 Running force-sell..."
./target/release/force-sell-all

echo "✅ Force-sell complete!"
