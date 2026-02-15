#!/usr/bin/env python3
"""
TITAN V5 Backtest Runner with ML Integration
=============================================

Runs backtests on historical data and feeds results to ML for online learning.
Uses production data from bot's database to improve model accuracy.
"""

import asyncio
import json
import os
import sys
import argparse
from datetime import datetime, timezone
from pathlib import Path
from typing import Dict, List, Optional
import sqlite3

import requests
import pandas as pd
import numpy as np

# ============================================================================
# CONFIGURATION
# ============================================================================

ML_SERVICE_URL = os.getenv("ML_SERVICE_URL", "http://localhost:8765")
DATABASE_PATH = os.getenv("DATABASE_PATH", "/root/pump-sniper/trades.db")

# ============================================================================
# DATABASE ACCESS
# ============================================================================

def load_trades_from_db(db_path: str, limit: int = 10000) -> pd.DataFrame:
    """Load historical trades from SQLite database"""
    if not os.path.exists(db_path):
        print(f"Database not found: {db_path}")
        return pd.DataFrame()
    
    conn = sqlite3.connect(db_path)
    
    # Try to read trades table
    try:
        query = """
        SELECT 
            mint_address,
            creator_address,
            entry_price,
            exit_price,
            entry_sol,
            exit_sol,
            pnl_sol,
            pnl_percent,
            entry_time,
            exit_time,
            exit_reason,
            sol_pumped_at_entry,
            buyer_count_at_entry,
            creator_win_rate
        FROM trades
        ORDER BY entry_time DESC
        LIMIT ?
        """
        df = pd.read_sql_query(query, conn, params=(limit,))
        print(f"Loaded {len(df)} trades from database")
        return df
    except Exception as e:
        print(f"Error loading trades: {e}")
        return pd.DataFrame()
    finally:
        conn.close()

def load_token_analyses_from_db(db_path: str, limit: int = 50000) -> pd.DataFrame:
    """Load token analyses (including skipped) from database"""
    if not os.path.exists(db_path):
        return pd.DataFrame()
    
    conn = sqlite3.connect(db_path)
    
    try:
        query = """
        SELECT 
            mint_address,
            analysis_time,
            velocity_pattern,
            volume_acceleration,
            buyer_diversity,
            social_momentum,
            creator_history,
            price_stability,
            time_pattern,
            dev_hold_change,
            holder_concentration,
            pump_probability,
            rug_probability,
            recommendation,
            was_bought,
            final_outcome
        FROM token_analyses
        ORDER BY analysis_time DESC
        LIMIT ?
        """
        df = pd.read_sql_query(query, conn, params=(limit,))
        print(f"Loaded {len(df)} token analyses from database")
        return df
    except Exception as e:
        print(f"Error loading analyses: {e}")
        return pd.DataFrame()
    finally:
        conn.close()

# ============================================================================
# FEATURE ENGINEERING
# ============================================================================

def extract_features_from_trade(trade: pd.Series) -> Dict:
    """Extract ML features from a trade record"""
    return {
        "velocity_pattern": float(trade.get("velocity_pattern", 50)),
        "volume_acceleration": float(trade.get("volume_acceleration", 50)),
        "buyer_diversity": float(trade.get("buyer_diversity", 50)),
        "social_momentum": float(trade.get("social_momentum", 0)),
        "creator_history": float(trade.get("creator_win_rate", 0.5)) * 100,
        "price_stability": float(trade.get("price_stability", 50)),
        "time_pattern": float(trade.get("time_pattern", 50)),
        "dev_hold_change": float(trade.get("dev_hold_change", 100)),
        "holder_concentration": float(trade.get("holder_concentration", 50))
    }

def determine_outcome(pnl_percent: float, exit_reason: str) -> str:
    """Determine trade outcome from PnL and exit reason"""
    if "rug" in exit_reason.lower():
        return "rug"
    elif pnl_percent > 10:
        return "profit"
    elif pnl_percent < -30:
        return "loss"
    else:
        return "timeout"

# ============================================================================
# ML SERVICE INTEGRATION
# ============================================================================

def send_trade_outcome_to_ml(
    mint_address: str,
    features: Dict,
    outcome: str,
    pnl_percent: float,
    hold_time_seconds: int
) -> bool:
    """Send trade outcome to ML service for online learning"""
    try:
        response = requests.post(
            f"{ML_SERVICE_URL}/trade_outcome",
            json={
                "mint_address": mint_address,
                "feature_scores": features,
                "outcome": outcome,
                "pnl_percent": pnl_percent,
                "hold_time_seconds": hold_time_seconds,
                "timestamp": datetime.now(timezone.utc).isoformat()
            },
            timeout=5
        )
        return response.status_code == 200
    except Exception as e:
        print(f"Error sending to ML: {e}")
        return False

def get_ml_status() -> Optional[Dict]:
    """Get ML service status"""
    try:
        response = requests.get(f"{ML_SERVICE_URL}/status", timeout=5)
        if response.status_code == 200:
            return response.json()
    except:
        pass
    return None

# ============================================================================
# BACKTEST EXECUTION
# ============================================================================

def run_backtest_on_historical_data(
    trades_df: pd.DataFrame,
    update_ml: bool = True
) -> Dict:
    """Run backtest and optionally update ML with outcomes"""
    
    results = {
        "total_trades": len(trades_df),
        "winning_trades": 0,
        "losing_trades": 0,
        "total_pnl_sol": 0.0,
        "avg_pnl_percent": 0.0,
        "win_rate": 0.0,
        "max_drawdown": 0.0,
        "sharpe_ratio": 0.0,
        "ml_updates_sent": 0,
        "ml_updates_failed": 0
    }
    
    if trades_df.empty:
        return results
    
    pnls = []
    equity_curve = [0.0]
    
    for idx, trade in trades_df.iterrows():
        pnl_pct = trade.get("pnl_percent", 0)
        pnl_sol = trade.get("pnl_sol", 0)
        
        pnls.append(pnl_pct)
        equity_curve.append(equity_curve[-1] + pnl_sol)
        
        if pnl_pct > 0:
            results["winning_trades"] += 1
        else:
            results["losing_trades"] += 1
        
        results["total_pnl_sol"] += pnl_sol
        
        # Update ML if enabled
        if update_ml:
            features = extract_features_from_trade(trade)
            outcome = determine_outcome(pnl_pct, trade.get("exit_reason", "timeout"))
            
            # Calculate hold time
            try:
                entry_time = pd.to_datetime(trade["entry_time"])
                exit_time = pd.to_datetime(trade["exit_time"])
                hold_time = int((exit_time - entry_time).total_seconds())
            except:
                hold_time = 60
            
            success = send_trade_outcome_to_ml(
                trade["mint_address"],
                features,
                outcome,
                pnl_pct,
                hold_time
            )
            
            if success:
                results["ml_updates_sent"] += 1
            else:
                results["ml_updates_failed"] += 1
    
    # Calculate statistics
    if results["total_trades"] > 0:
        results["avg_pnl_percent"] = np.mean(pnls)
        results["win_rate"] = (results["winning_trades"] / results["total_trades"]) * 100
        
        # Max drawdown
        peak = equity_curve[0]
        max_dd = 0
        for equity in equity_curve:
            if equity > peak:
                peak = equity
            dd = (peak - equity) / max(peak, 0.001)
            max_dd = max(max_dd, dd)
        results["max_drawdown"] = max_dd * 100
        
        # Sharpe ratio (simplified)
        if len(pnls) > 1:
            mean_return = np.mean(pnls)
            std_return = np.std(pnls)
            if std_return > 0:
                results["sharpe_ratio"] = mean_return / std_return
    
    return results

# ============================================================================
# MAIN
# ============================================================================

def main():
    parser = argparse.ArgumentParser(description="TITAN V5 Backtest Runner")
    parser.add_argument("--db", type=str, default=DATABASE_PATH,
                        help="Path to trades database")
    parser.add_argument("--limit", type=int, default=10000,
                        help="Maximum number of trades to analyze")
    parser.add_argument("--update-ml", action="store_true",
                        help="Send outcomes to ML service for learning")
    parser.add_argument("--ml-url", type=str, default=ML_SERVICE_URL,
                        help="ML service URL")
    
    args = parser.parse_args()
    
    global ML_SERVICE_URL
    ML_SERVICE_URL = args.ml_url
    
    print("=" * 60)
    print("TITAN V5 Backtest Runner")
    print("=" * 60)
    
    # Check ML service
    ml_status = get_ml_status()
    if ml_status:
        print(f"ML Service: ONLINE")
        print(f"  Model version: {ml_status.get('model_version')}")
        print(f"  Samples trained: {ml_status.get('samples_trained')}")
        print(f"  Accuracy: {ml_status.get('accuracy', 0) * 100:.1f}%")
    else:
        print("ML Service: OFFLINE (will skip ML updates)")
        args.update_ml = False
    
    print()
    
    # Load data
    print("Loading historical trades...")
    trades_df = load_trades_from_db(args.db, args.limit)
    
    if trades_df.empty:
        print("No trades found. Using synthetic data for demo...")
        
        # Generate synthetic data for demo
        np.random.seed(42)
        n_trades = 100
        trades_df = pd.DataFrame({
            "mint_address": [f"token_{i}" for i in range(n_trades)],
            "creator_address": [f"creator_{i % 20}" for i in range(n_trades)],
            "pnl_percent": np.random.normal(-5, 50, n_trades),
            "pnl_sol": np.random.normal(-0.01, 0.05, n_trades),
            "exit_reason": np.random.choice(["tp", "sl", "timeout", "rug"], n_trades,
                                            p=[0.1, 0.4, 0.3, 0.2]),
            "entry_time": pd.date_range(end=datetime.now(), periods=n_trades, freq='1h'),
            "exit_time": pd.date_range(end=datetime.now(), periods=n_trades, freq='1h') + pd.Timedelta(minutes=5),
            "velocity_pattern": np.random.uniform(20, 80, n_trades),
            "buyer_diversity": np.random.uniform(20, 80, n_trades),
            "creator_win_rate": np.random.uniform(0, 1, n_trades),
            "dev_hold_change": np.random.uniform(50, 100, n_trades),
            "holder_concentration": np.random.uniform(30, 70, n_trades),
        })
    
    print(f"Trades to analyze: {len(trades_df)}")
    print()
    
    # Run backtest
    print("Running backtest...")
    results = run_backtest_on_historical_data(trades_df, update_ml=args.update_ml)
    
    # Print results
    print()
    print("=" * 60)
    print("BACKTEST RESULTS")
    print("=" * 60)
    print(f"Total trades:     {results['total_trades']}")
    print(f"Winning trades:   {results['winning_trades']}")
    print(f"Losing trades:    {results['losing_trades']}")
    print(f"Win rate:         {results['win_rate']:.1f}%")
    print(f"Total PnL (SOL):  {results['total_pnl_sol']:.4f}")
    print(f"Avg PnL (%):      {results['avg_pnl_percent']:.2f}%")
    print(f"Max drawdown:     {results['max_drawdown']:.1f}%")
    print(f"Sharpe ratio:     {results['sharpe_ratio']:.2f}")
    
    if args.update_ml:
        print()
        print("ML Learning Updates:")
        print(f"  Sent:   {results['ml_updates_sent']}")
        print(f"  Failed: {results['ml_updates_failed']}")
    
    print()
    
    # Save results
    results_file = f"backtest_results_{datetime.now().strftime('%Y%m%d_%H%M%S')}.json"
    with open(results_file, 'w') as f:
        json.dump(results, f, indent=2)
    print(f"Results saved to: {results_file}")

if __name__ == "__main__":
    main()
