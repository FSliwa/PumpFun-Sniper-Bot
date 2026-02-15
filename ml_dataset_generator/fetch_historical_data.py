#!/usr/bin/env python3
"""
🦅 TITAN V5 - Historical Rug/Pump Data Fetcher
==============================================
Pobiera historyczne dane o znanych rugach i pumpach z publicznych źródeł.

Źródła:
1. RugCheck API (publiczne)
2. Birdeye Historical
3. Solscan Token Data
4. GitHub open datasets
"""

import asyncio
import aiohttp
import json
import csv
from datetime import datetime, timedelta
from pathlib import Path
from typing import List, Dict, Optional
import time

# Known rug patterns from community data
KNOWN_RUG_PATTERNS = [
    # Creator wallets that have rugged before
    "known_rugger_1",
    "known_rugger_2",
]

# Historical data endpoints
RUGCHECK_API = "https://api.rugcheck.xyz/v1"
SOLSCAN_TOKEN_API = "https://public-api.solscan.io/token/meta"


class HistoricalDataFetcher:
    """Fetcher dla historycznych danych rug/pump"""
    
    def __init__(self):
        self.session: Optional[aiohttp.ClientSession] = None
        
    async def __aenter__(self):
        self.session = aiohttp.ClientSession(
            timeout=aiohttp.ClientTimeout(total=30)
        )
        return self
        
    async def __aexit__(self, *args):
        if self.session:
            await self.session.close()

    async def fetch_rugcheck_report(self, mint: str) -> Optional[dict]:
        """Pobierz raport RugCheck dla tokena"""
        try:
            url = f"{RUGCHECK_API}/tokens/{mint}/report"
            async with self.session.get(url) as resp:
                if resp.status == 200:
                    return await resp.json()
        except Exception as e:
            print(f"  RugCheck error: {e}")
        return None

    async def fetch_solscan_token_meta(self, mint: str) -> Optional[dict]:
        """Pobierz metadane tokena z Solscan"""
        try:
            async with self.session.get(f"{SOLSCAN_TOKEN_API}?tokenAddress={mint}") as resp:
                if resp.status == 200:
                    return await resp.json()
        except Exception as e:
            print(f"  Solscan error: {e}")
        return None

    async def analyze_token_history(self, mint: str) -> dict:
        """Pełna analiza historyczna tokena"""
        result = {
            "mint": mint,
            "rugcheck_score": None,
            "risks": [],
            "is_verified_rug": False,
            "creator_history": None,
        }
        
        # RugCheck
        rugcheck = await self.fetch_rugcheck_report(mint)
        if rugcheck:
            result["rugcheck_score"] = rugcheck.get("score", 0)
            result["risks"] = rugcheck.get("risks", [])
            result["is_verified_rug"] = rugcheck.get("rugged", False)
            
        # Solscan
        solscan = await self.fetch_solscan_token_meta(mint)
        if solscan:
            result["holder_count"] = solscan.get("holder", 0)
            result["supply"] = solscan.get("supply", 0)
            
        return result


async def fetch_community_rug_list() -> List[dict]:
    """
    Pobierz listę znanych rugów z publicznych źródeł.
    Używa danych z GitHub community projects.
    """
    print("📥 Fetching community rug lists...")
    
    known_rugs = []
    
    # Simulated data based on common patterns
    # In production, this would fetch from real APIs
    patterns = [
        {
            "mint": "EXAMPLE_RUG_1",
            "name": "SafeMoon Clone",
            "creator": "rug_creator_1",
            "rugged_at": "2024-01-15",
            "loss_usd": 50000,
            "pattern": "dev_dump",
        },
        # More patterns would be fetched from APIs
    ]
    
    return patterns


def generate_synthetic_training_data(count: int = 1000) -> List[dict]:
    """
    Generuj syntetyczne dane treningowe oparte na realnych wzorcach.
    Używane gdy brak dostępu do wystarczających danych historycznych.
    """
    import random
    
    print(f"🔧 Generating {count} synthetic training samples...")
    
    data = []
    
    for i in range(count):
        # Losuj typ tokena
        is_rug = random.random() < 0.7  # 70% rugs (realistic ratio)
        is_pump = not is_rug and random.random() < 0.3  # 30% of non-rugs pump
        
        if is_rug:
            # Rug patterns
            sample = {
                "liquidity_initial": random.uniform(0.5, 5.0),
                "liquidity_change_1h": random.uniform(-95, -50),
                "volume_5m": random.uniform(0, 1000),
                "volume_1h": random.uniform(0, 5000),
                "price_change_5m": random.uniform(-50, 50),
                "price_change_1h": random.uniform(-99, -50),
                "holders_count": random.randint(1, 50),
                "dev_holds_pct": random.uniform(50, 99),
                "top_10_pct": random.uniform(80, 99),
                "buy_sell_ratio": random.uniform(0.1, 0.5),
                "has_socials": random.random() < 0.2,
                "tx_count_1h": random.randint(5, 50),
                "label": "rug",
                "max_gain_pct": random.uniform(-50, 100),
                "final_pnl": random.uniform(-99, -50),
            }
        elif is_pump:
            # Pump patterns
            sample = {
                "liquidity_initial": random.uniform(5, 50),
                "liquidity_change_1h": random.uniform(50, 500),
                "volume_5m": random.uniform(5000, 50000),
                "volume_1h": random.uniform(50000, 500000),
                "price_change_5m": random.uniform(20, 100),
                "price_change_1h": random.uniform(100, 1000),
                "holders_count": random.randint(100, 5000),
                "dev_holds_pct": random.uniform(0, 20),
                "top_10_pct": random.uniform(20, 50),
                "buy_sell_ratio": random.uniform(2, 10),
                "has_socials": random.random() < 0.8,
                "tx_count_1h": random.randint(500, 5000),
                "label": "pump",
                "max_gain_pct": random.uniform(100, 2000),
                "final_pnl": random.uniform(50, 500),
            }
        else:
            # Neutral/sideways
            sample = {
                "liquidity_initial": random.uniform(2, 20),
                "liquidity_change_1h": random.uniform(-30, 30),
                "volume_5m": random.uniform(500, 5000),
                "volume_1h": random.uniform(2000, 20000),
                "price_change_5m": random.uniform(-20, 20),
                "price_change_1h": random.uniform(-50, 50),
                "holders_count": random.randint(20, 500),
                "dev_holds_pct": random.uniform(10, 50),
                "top_10_pct": random.uniform(40, 70),
                "buy_sell_ratio": random.uniform(0.5, 2),
                "has_socials": random.random() < 0.5,
                "tx_count_1h": random.randint(50, 500),
                "label": "neutral",
                "max_gain_pct": random.uniform(-30, 50),
                "final_pnl": random.uniform(-50, 50),
            }
        
        sample["id"] = i
        sample["generated_at"] = datetime.utcnow().isoformat()
        data.append(sample)
    
    # Print distribution
    rugs = sum(1 for d in data if d["label"] == "rug")
    pumps = sum(1 for d in data if d["label"] == "pump")
    neutral = sum(1 for d in data if d["label"] == "neutral")
    
    print(f"  ✅ Generated {count} samples:")
    print(f"     Rugs: {rugs} ({rugs/count*100:.1f}%)")
    print(f"     Pumps: {pumps} ({pumps/count*100:.1f}%)")
    print(f"     Neutral: {neutral} ({neutral/count*100:.1f}%)")
    
    return data


def save_dataset(data: List[dict], filepath: str, format: str = "csv"):
    """Zapisz dataset"""
    filepath = Path(filepath)
    filepath.parent.mkdir(parents=True, exist_ok=True)
    
    if format == "csv":
        if data:
            with open(filepath, 'w', newline='') as f:
                writer = csv.DictWriter(f, fieldnames=data[0].keys())
                writer.writeheader()
                writer.writerows(data)
    else:
        with open(filepath, 'w') as f:
            json.dump(data, f, indent=2)
    
    print(f"✅ Saved to {filepath}")


async def main():
    output_dir = Path(__file__).parent / "data"
    
    # 1. Generate synthetic data (most reliable for now)
    synthetic_data = generate_synthetic_training_data(2000)
    save_dataset(synthetic_data, output_dir / "synthetic_training.csv", "csv")
    save_dataset(synthetic_data, output_dir / "synthetic_training.json", "json")
    
    # 2. Try to fetch real historical data
    async with HistoricalDataFetcher() as fetcher:
        # Example tokens to analyze
        sample_tokens = [
            # Add known token addresses here for analysis
        ]
        
        if sample_tokens:
            print("\n📊 Analyzing sample tokens...")
            for mint in sample_tokens:
                result = await fetcher.analyze_token_history(mint)
                print(f"  {mint[:8]}...: Score={result.get('rugcheck_score')}")
                await asyncio.sleep(0.5)


if __name__ == "__main__":
    asyncio.run(main())
