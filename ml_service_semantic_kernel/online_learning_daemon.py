#!/usr/bin/env python3
"""
TITAN V5 Online Learning Daemon
===============================

Monitors bot trades and continuously updates ML model.
Runs alongside the main bot to provide real-time learning.

Features:
- Watches for new trades in database
- Sends outcomes to ML service
- Triggers periodic retraining
- Logs learning metrics
"""

import asyncio
import json
import os
import sys
import time
import sqlite3
import logging
from datetime import datetime, timezone, timedelta
from pathlib import Path
from typing import Dict, Set, Optional

import requests

# ============================================================================
# CONFIGURATION
# ============================================================================

ML_SERVICE_URL = os.getenv("ML_SERVICE_URL", "http://localhost:8765")
DATABASE_PATH = os.getenv("DATABASE_PATH", "../data/trades.db")  # Relative to ml_service folder
CHECK_INTERVAL_SECONDS = 30
RETRAIN_INTERVAL_MINUTES = 60
LOG_FILE = "online_learning.log"

# Setup logging
logging.basicConfig(
    level=logging.INFO,
    format='%(asctime)s - %(levelname)s - %(message)s',
    handlers=[
        logging.FileHandler(LOG_FILE),
        logging.StreamHandler()
    ]
)
logger = logging.getLogger("OnlineLearning")

# ============================================================================
# DATABASE WATCHER
# ============================================================================

class TradeWatcher:
    """Watches database for new trades and sends to ML service"""
    
    def __init__(self, db_path: str, ml_url: str):
        self.db_path = db_path
        self.ml_url = ml_url
        self.processed_trades: Set[str] = set()
        self.last_check = datetime.now(timezone.utc) - timedelta(hours=24)
        self.stats = {
            "trades_processed": 0,
            "ml_updates_success": 0,
            "ml_updates_failed": 0,
            "last_update": None
        }
    
    def load_processed_trades(self, cache_file: str = ".processed_trades.json"):
        """Load previously processed trades from cache"""
        if os.path.exists(cache_file):
            try:
                with open(cache_file, 'r') as f:
                    data = json.load(f)
                    self.processed_trades = set(data.get("trades", []))
                    self.stats = data.get("stats", self.stats)
                    logger.info(f"Loaded {len(self.processed_trades)} processed trades from cache")
            except:
                pass
    
    def save_processed_trades(self, cache_file: str = ".processed_trades.json"):
        """Save processed trades to cache"""
        with open(cache_file, 'w') as f:
            json.dump({
                "trades": list(self.processed_trades)[-10000:],  # Keep last 10k
                "stats": self.stats
            }, f)
    
    def get_new_trades(self) -> list:
        """Get trades that haven't been processed yet"""
        if not os.path.exists(self.db_path):
            logger.warning(f"Database not found: {self.db_path}")
            return []
        
        try:
            conn = sqlite3.connect(self.db_path)
            conn.row_factory = sqlite3.Row
            cursor = conn.cursor()
            
            # Query for closed trades (matches actual schema)
            cursor.execute("""
                SELECT 
                    id,
                    mint_address,
                    creator,
                    amount_sol_lamports,
                    entry_price,
                    exit_price,
                    opened_at,
                    closed_at,
                    status,
                    realized_pnl_sol
                FROM trades
                WHERE closed_at IS NOT NULL
                ORDER BY closed_at DESC
                LIMIT 100
            """)
            
            trades = []
            for row in cursor.fetchall():
                trade_id = str(row['id'])
                if trade_id not in self.processed_trades:
                    trades.append(dict(row))
            
            conn.close()
            return trades
            
        except Exception as e:
            logger.error(f"Error getting trades: {e}")
            return []
    
    def extract_features(self, trade: Dict) -> Dict:
        """Extract ML features from trade (estimating from available data)"""
        # Calculate PnL percent from prices
        entry_price = trade.get("entry_price", 0)
        exit_price = trade.get("exit_price", entry_price)
        if entry_price and entry_price > 0:
            pnl_percent = ((exit_price - entry_price) / entry_price) * 100
        else:
            pnl_percent = 0
            
        sol_spent = trade.get("amount_sol_lamports", 0) / 1e9  # Convert lamports to SOL
        
        # Estimate features from available data
        return {
            "velocity_pattern": min(100, sol_spent * 30),
            "volume_acceleration": min(100, sol_spent * 25),
            "buyer_diversity": 50.0,  # Not available in DB
            "social_momentum": 0.0,  # Not available in DB
            "creator_history": 50.0,  # Could be enhanced with creator_reputation table
            "price_stability": 50.0 if pnl_percent > -20 else 30.0,
            "time_pattern": 50.0,
            "dev_hold_change": 100.0 if "rug" not in str(trade.get("status", "")).lower() else 20.0,
            "holder_concentration": 50.0
        }
    
    def determine_outcome(self, trade: Dict) -> str:
        """Determine outcome from trade status and PnL"""
        status = str(trade.get("status", "")).lower()
        
        # Calculate PnL percent from prices
        entry_price = trade.get("entry_price", 0)
        exit_price = trade.get("exit_price", entry_price)
        if entry_price and entry_price > 0:
            pnl_percent = ((exit_price - entry_price) / entry_price) * 100
        else:
            pnl_percent = 0
        
        if "closedprofit" in status:
            return "profit"
        elif "closedloss" in status:
            return "loss"
        elif "closedtimeout" in status:
            return "timeout"
        elif "rug" in status:
            return "rug"
        elif pnl_percent > 10:
            return "profit"
        elif pnl_percent < -30:
            return "loss"
        else:
            return "timeout"
    
    def send_to_ml(self, trade: Dict) -> bool:
        """Send trade outcome to ML service"""
        features = self.extract_features(trade)
        outcome = self.determine_outcome(trade)
        
        # Calculate PnL percent from prices
        entry_price = trade.get("entry_price", 0)
        exit_price = trade.get("exit_price", entry_price)
        if entry_price and entry_price > 0:
            pnl_percent = ((exit_price - entry_price) / entry_price) * 100
        else:
            pnl_percent = 0
        
        try:
            # Calculate hold time from opened_at and closed_at
            try:
                entry = datetime.fromisoformat(trade["opened_at"].replace('Z', '+00:00'))
                exit_time = datetime.fromisoformat(trade["closed_at"].replace('Z', '+00:00'))
                hold_time = int((exit_time - entry).total_seconds())
            except:
                hold_time = 60
            
            response = requests.post(
                f"{self.ml_url}/trade_outcome",
                json={
                    "mint_address": trade["mint_address"],
                    "feature_scores": features,
                    "outcome": outcome,
                    "pnl_percent": pnl_percent,
                    "hold_time_seconds": hold_time,
                    "timestamp": datetime.now(timezone.utc).isoformat()
                },
                timeout=10
            )
            return response.status_code == 200
        except Exception as e:
            logger.error(f"Error sending to ML: {e}")
            return False
    
    def process_new_trades(self) -> int:
        """Process all new trades and send to ML"""
        trades = self.get_new_trades()
        
        if not trades:
            return 0
        
        success_count = 0
        for trade in trades:
            trade_id = str(trade['id'])
            
            if self.send_to_ml(trade):
                success_count += 1
                self.stats["ml_updates_success"] += 1
            else:
                self.stats["ml_updates_failed"] += 1
            
            self.processed_trades.add(trade_id)
            self.stats["trades_processed"] += 1
        
        if success_count > 0:
            self.stats["last_update"] = datetime.now(timezone.utc).isoformat()
            logger.info(f"Processed {success_count}/{len(trades)} new trades")
        
        self.save_processed_trades()
        return success_count

# ============================================================================
# MAIN DAEMON
# ============================================================================

async def run_daemon(db_path: str, ml_url: str, check_interval: int):
    """Run the online learning daemon"""
    
    logger.info("=" * 60)
    logger.info("TITAN V5 Online Learning Daemon")
    logger.info("=" * 60)
    logger.info(f"Database: {db_path}")
    logger.info(f"ML Service: {ml_url}")
    logger.info(f"Check interval: {check_interval}s")
    
    watcher = TradeWatcher(db_path, ml_url)
    watcher.load_processed_trades()
    
    last_retrain = datetime.now(timezone.utc)
    
    while True:
        try:
            # Check ML service health
            try:
                response = requests.get(f"{ml_url}/health", timeout=5)
                ml_healthy = response.status_code == 200
            except:
                ml_healthy = False
            
            if not ml_healthy:
                logger.warning("ML service not available, waiting...")
                await asyncio.sleep(check_interval)
                continue
            
            # Process new trades
            new_trades = watcher.process_new_trades()
            
            # Log periodic status
            if new_trades > 0 or watcher.stats["trades_processed"] % 10 == 0:
                try:
                    status_response = requests.get(f"{ml_url}/status", timeout=5)
                    if status_response.status_code == 200:
                        ml_status = status_response.json()
                        logger.info(f"ML Status: accuracy={ml_status.get('accuracy', 0)*100:.1f}%, "
                                    f"samples={ml_status.get('samples_trained', 0)}, "
                                    f"pending={ml_status.get('online_samples_pending', 0)}")
                except:
                    pass
            
            # Trigger periodic retraining
            now = datetime.now(timezone.utc)
            if (now - last_retrain).total_seconds() > RETRAIN_INTERVAL_MINUTES * 60:
                logger.info("Triggering periodic retraining...")
                try:
                    requests.post(f"{ml_url}/retrain", timeout=5)
                    last_retrain = now
                except:
                    pass
            
        except Exception as e:
            logger.error(f"Daemon error: {e}")
        
        await asyncio.sleep(check_interval)

def main():
    import argparse
    
    parser = argparse.ArgumentParser(description="TITAN V5 Online Learning Daemon")
    parser.add_argument("--db", type=str, default=DATABASE_PATH,
                        help="Path to trades database")
    parser.add_argument("--ml-url", type=str, default=ML_SERVICE_URL,
                        help="ML service URL")
    parser.add_argument("--interval", type=int, default=CHECK_INTERVAL_SECONDS,
                        help="Check interval in seconds")
    
    args = parser.parse_args()
    
    try:
        asyncio.run(run_daemon(args.db, args.ml_url, args.interval))
    except KeyboardInterrupt:
        logger.info("Daemon stopped by user")

if __name__ == "__main__":
    main()
