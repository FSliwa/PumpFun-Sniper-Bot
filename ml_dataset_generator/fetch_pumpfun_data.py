#!/usr/bin/env python3
"""
🦅 TITAN V5 - ML Dataset Generator
===================================
Pobiera realne dane z open source API do treningu modelu ML.

Źródła danych:
1. DexScreener API (publiczne, bez klucza)
2. Birdeye API (publiczne endpointy)
3. Solscan API (publiczne)
4. Pump.fun API (publiczne)

Użycie:
    python fetch_pumpfun_data.py --tokens 1000 --output dataset.csv
"""

import asyncio
import aiohttp
import json
import csv
import time
import random
from datetime import datetime, timedelta
from dataclasses import dataclass, asdict
from typing import List, Optional, Dict, Any
from pathlib import Path
import argparse

# === CONFIGURATION ===
DEXSCREENER_API = "https://api.dexscreener.com/latest/dex"
BIRDEYE_API = "https://public-api.birdeye.so"
PUMPFUN_API = "https://client-api-2-74b1891ee9f9.herokuapp.com"  # Alternative endpoint
SOLSCAN_API = "https://public-api.solscan.io"

# Rate limiting
REQUEST_DELAY = 0.5  # seconds between requests
MAX_RETRIES = 3

@dataclass
class TokenDataPoint:
    """Pojedynczy punkt danych dla ML"""
    # Identyfikatory
    mint_address: str
    symbol: str
    name: str
    created_at: str
    
    # Features dla ML
    initial_liquidity_sol: float
    liquidity_after_1h: float
    liquidity_after_24h: float
    
    volume_5m: float
    volume_1h: float
    volume_24h: float
    
    price_change_5m: float
    price_change_1h: float
    price_change_24h: float
    
    holders_count: int
    holders_after_1h: int
    top_10_holders_pct: float
    
    dev_holds_pct: float
    dev_sold_pct: float  # Ile dev sprzedał w ciągu 24h
    
    tx_count_5m: int
    tx_count_1h: int
    buy_sell_ratio: float
    
    social_score: float  # 0-100
    has_website: bool
    has_twitter: bool
    has_telegram: bool
    
    # Market metrics
    market_cap_initial: float
    market_cap_peak: float
    market_cap_24h: float
    
    # Target labels
    max_gain_pct: float  # Maksymalny wzrost
    final_gain_pct: float  # Końcowy wynik po 24h
    is_rug: bool  # Czy token zrugował (spadek >90%)
    is_pump: bool  # Czy token dał >100% gain
    time_to_peak_minutes: int
    
    # Metadata
    data_source: str
    fetched_at: str


class DatasetGenerator:
    """Generator datasetów ML z realnych danych"""
    
    def __init__(self):
        self.session: Optional[aiohttp.ClientSession] = None
        self.tokens_data: List[TokenDataPoint] = []
        
    async def __aenter__(self):
        self.session = aiohttp.ClientSession(
            timeout=aiohttp.ClientTimeout(total=30),
            headers={"User-Agent": "TITAN-ML-Dataset/1.0"}
        )
        return self
        
    async def __aexit__(self, *args):
        if self.session:
            await self.session.close()
            
    async def fetch_with_retry(self, url: str, params: dict = None) -> Optional[dict]:
        """Fetch z retry logic"""
        for attempt in range(MAX_RETRIES):
            try:
                async with self.session.get(url, params=params) as resp:
                    if resp.status == 200:
                        return await resp.json()
                    elif resp.status == 429:
                        # Rate limited - wait longer
                        await asyncio.sleep(5 * (attempt + 1))
                    else:
                        print(f"  ⚠️ HTTP {resp.status} for {url}")
                        return None
            except Exception as e:
                print(f"  ❌ Error: {e}")
                await asyncio.sleep(1)
        return None

    # === DEXSCREENER DATA SOURCE ===
    
    async def fetch_dexscreener_new_pairs(self, limit: int = 100) -> List[dict]:
        """Pobierz najnowsze pary z DexScreener (Solana + Pump.fun)"""
        print("📊 Fetching from DexScreener...")
        
        # DexScreener new pairs endpoint
        url = f"{DEXSCREENER_API}/search/pairs"
        params = {"q": "pump"}  # Search for pump.fun tokens
        
        data = await self.fetch_with_retry(url, params)
        if not data or "pairs" not in data:
            return []
            
        # Filter Solana pairs
        solana_pairs = [
            p for p in data.get("pairs", [])
            if p.get("chainId") == "solana"
        ]
        
        print(f"  ✅ Found {len(solana_pairs)} Solana pairs")
        return solana_pairs[:limit]
    
    async def fetch_dexscreener_token_detail(self, address: str) -> Optional[dict]:
        """Szczegóły tokena z DexScreener"""
        url = f"{DEXSCREENER_API}/tokens/{address}"
        data = await self.fetch_with_retry(url)
        
        if data and "pairs" in data and len(data["pairs"]) > 0:
            return data["pairs"][0]
        return None

    # === BIRDEYE DATA SOURCE ===
    
    async def fetch_birdeye_token_overview(self, address: str) -> Optional[dict]:
        """Token overview z Birdeye (publiczny endpoint)"""
        url = f"{BIRDEYE_API}/defi/token_overview"
        params = {"address": address}
        return await self.fetch_with_retry(url, params)
    
    async def fetch_birdeye_price_history(self, address: str, hours: int = 24) -> List[dict]:
        """Historia cen z Birdeye"""
        url = f"{BIRDEYE_API}/defi/history_price"
        now = int(time.time())
        params = {
            "address": address,
            "address_type": "token",
            "type": "1H",
            "time_from": now - (hours * 3600),
            "time_to": now
        }
        data = await self.fetch_with_retry(url, params)
        return data.get("data", {}).get("items", []) if data else []

    # === PUMP.FUN DATA SOURCE ===
    
    async def fetch_pumpfun_coins(self, limit: int = 50, offset: int = 0) -> List[dict]:
        """Pobierz tokeny z Pump.fun API"""
        print(f"🎰 Fetching Pump.fun coins (offset={offset})...")
        
        url = f"{PUMPFUN_API}/coins"
        params = {
            "limit": limit,
            "offset": offset,
            "sort": "created_timestamp",
            "order": "DESC",
            "includeNsfw": "false"
        }
        
        data = await self.fetch_with_retry(url, params)
        if isinstance(data, list):
            return data
        return []
    
    async def fetch_pumpfun_coin_detail(self, mint: str) -> Optional[dict]:
        """Szczegóły tokena z Pump.fun"""
        url = f"{PUMPFUN_API}/coins/{mint}"
        return await self.fetch_with_retry(url)

    # === DATA PROCESSING ===
    
    def process_dexscreener_pair(self, pair: dict) -> Optional[TokenDataPoint]:
        """Przekształć dane DexScreener na TokenDataPoint"""
        try:
            # Extract basic info
            base_token = pair.get("baseToken", {})
            
            # Price changes
            price_change = pair.get("priceChange", {})
            
            # Volume
            volume = pair.get("volume", {})
            
            # Liquidity
            liquidity = pair.get("liquidity", {})
            
            # Calculate if it's a rug or pump
            price_24h = float(price_change.get("h24", 0) or 0)
            is_rug = price_24h < -90
            is_pump = price_24h > 100
            
            return TokenDataPoint(
                mint_address=base_token.get("address", ""),
                symbol=base_token.get("symbol", "UNKNOWN"),
                name=base_token.get("name", "Unknown Token"),
                created_at=pair.get("pairCreatedAt", ""),
                
                initial_liquidity_sol=float(liquidity.get("base", 0) or 0),
                liquidity_after_1h=float(liquidity.get("base", 0) or 0),
                liquidity_after_24h=float(liquidity.get("usd", 0) or 0) / 200,  # Approx SOL
                
                volume_5m=float(volume.get("m5", 0) or 0),
                volume_1h=float(volume.get("h1", 0) or 0),
                volume_24h=float(volume.get("h24", 0) or 0),
                
                price_change_5m=float(price_change.get("m5", 0) or 0),
                price_change_1h=float(price_change.get("h1", 0) or 0),
                price_change_24h=price_24h,
                
                holders_count=0,  # Not available from DexScreener
                holders_after_1h=0,
                top_10_holders_pct=0.0,
                
                dev_holds_pct=0.0,
                dev_sold_pct=0.0,
                
                tx_count_5m=int(pair.get("txns", {}).get("m5", {}).get("buys", 0) or 0) + 
                           int(pair.get("txns", {}).get("m5", {}).get("sells", 0) or 0),
                tx_count_1h=int(pair.get("txns", {}).get("h1", {}).get("buys", 0) or 0) + 
                           int(pair.get("txns", {}).get("h1", {}).get("sells", 0) or 0),
                buy_sell_ratio=self._calc_buy_sell_ratio(pair.get("txns", {})),
                
                social_score=0.0,
                has_website=bool(pair.get("info", {}).get("websites")),
                has_twitter=bool(pair.get("info", {}).get("socials")),
                has_telegram=False,
                
                market_cap_initial=float(pair.get("fdv", 0) or 0),
                market_cap_peak=float(pair.get("fdv", 0) or 0),
                market_cap_24h=float(pair.get("fdv", 0) or 0),
                
                max_gain_pct=max(price_24h, 0),
                final_gain_pct=price_24h,
                is_rug=is_rug,
                is_pump=is_pump,
                time_to_peak_minutes=60,  # Estimated
                
                data_source="dexscreener",
                fetched_at=datetime.utcnow().isoformat()
            )
        except Exception as e:
            print(f"  ❌ Error processing pair: {e}")
            return None
    
    def process_pumpfun_coin(self, coin: dict) -> Optional[TokenDataPoint]:
        """Przekształć dane Pump.fun na TokenDataPoint"""
        try:
            # Calculate metrics
            market_cap = float(coin.get("usd_market_cap", 0) or 0)
            reply_count = int(coin.get("reply_count", 0) or 0)
            
            # Estimate if pump or rug based on market cap
            is_pump = market_cap > 100000  # >$100k market cap
            is_rug = coin.get("king_of_the_hill_timestamp") is None and market_cap < 1000
            
            return TokenDataPoint(
                mint_address=coin.get("mint", ""),
                symbol=coin.get("symbol", "UNKNOWN"),
                name=coin.get("name", "Unknown Token"),
                created_at=coin.get("created_timestamp", ""),
                
                initial_liquidity_sol=0.8,  # Pump.fun starts with ~0.8 SOL
                liquidity_after_1h=0.0,
                liquidity_after_24h=0.0,
                
                volume_5m=0.0,
                volume_1h=0.0,
                volume_24h=0.0,
                
                price_change_5m=0.0,
                price_change_1h=0.0,
                price_change_24h=0.0,
                
                holders_count=0,
                holders_after_1h=0,
                top_10_holders_pct=0.0,
                
                dev_holds_pct=0.0,
                dev_sold_pct=0.0,
                
                tx_count_5m=0,
                tx_count_1h=0,
                buy_sell_ratio=1.0,
                
                social_score=min(reply_count * 5, 100),  # Replies as social proxy
                has_website=bool(coin.get("website")),
                has_twitter=bool(coin.get("twitter")),
                has_telegram=bool(coin.get("telegram")),
                
                market_cap_initial=market_cap,
                market_cap_peak=market_cap,
                market_cap_24h=market_cap,
                
                max_gain_pct=0.0,
                final_gain_pct=0.0,
                is_rug=is_rug,
                is_pump=is_pump,
                time_to_peak_minutes=0,
                
                data_source="pumpfun",
                fetched_at=datetime.utcnow().isoformat()
            )
        except Exception as e:
            print(f"  ❌ Error processing coin: {e}")
            return None
    
    def _calc_buy_sell_ratio(self, txns: dict) -> float:
        """Oblicz stosunek buy/sell"""
        buys_1h = int(txns.get("h1", {}).get("buys", 0) or 0)
        sells_1h = int(txns.get("h1", {}).get("sells", 0) or 0)
        
        if sells_1h == 0:
            return 10.0 if buys_1h > 0 else 1.0
        return min(buys_1h / sells_1h, 10.0)

    # === ENRICHMENT ===
    
    async def enrich_with_dexscreener(self, token: TokenDataPoint) -> TokenDataPoint:
        """Wzbogać dane tokena o informacje z DexScreener"""
        await asyncio.sleep(REQUEST_DELAY)
        
        detail = await self.fetch_dexscreener_token_detail(token.mint_address)
        if detail:
            # Update with fresh data
            token.volume_5m = float(detail.get("volume", {}).get("m5", 0) or 0)
            token.volume_1h = float(detail.get("volume", {}).get("h1", 0) or 0)
            token.volume_24h = float(detail.get("volume", {}).get("h24", 0) or 0)
            
            price_change = detail.get("priceChange", {})
            token.price_change_5m = float(price_change.get("m5", 0) or 0)
            token.price_change_1h = float(price_change.get("h1", 0) or 0)
            token.price_change_24h = float(price_change.get("h24", 0) or 0)
            
            # Update labels
            token.is_rug = token.price_change_24h < -90
            token.is_pump = token.price_change_24h > 100
            token.final_gain_pct = token.price_change_24h
            token.max_gain_pct = max(token.price_change_24h, 0)
            
        return token

    # === MAIN GENERATION ===
    
    async def generate_dataset(self, target_count: int = 1000) -> List[TokenDataPoint]:
        """Generuj pełny dataset"""
        print(f"\n{'='*60}")
        print(f"🦅 TITAN V5 ML Dataset Generator")
        print(f"{'='*60}")
        print(f"Target: {target_count} tokens\n")
        
        all_tokens = []
        
        # 1. Fetch from DexScreener
        print("\n📊 SOURCE 1: DexScreener API")
        print("-" * 40)
        dex_pairs = await self.fetch_dexscreener_new_pairs(limit=min(100, target_count // 2))
        
        for i, pair in enumerate(dex_pairs):
            token = self.process_dexscreener_pair(pair)
            if token:
                all_tokens.append(token)
            if i % 10 == 0:
                print(f"  Processed {i+1}/{len(dex_pairs)} pairs...")
            await asyncio.sleep(REQUEST_DELAY)
        
        print(f"  ✅ Got {len(all_tokens)} tokens from DexScreener")
        
        # 2. Fetch from Pump.fun
        print("\n🎰 SOURCE 2: Pump.fun API")
        print("-" * 40)
        
        pumpfun_target = target_count - len(all_tokens)
        offset = 0
        
        while len(all_tokens) < target_count and offset < 2000:
            coins = await self.fetch_pumpfun_coins(limit=50, offset=offset)
            if not coins:
                break
                
            for coin in coins:
                token = self.process_pumpfun_coin(coin)
                if token:
                    all_tokens.append(token)
                    
            print(f"  Fetched batch at offset {offset}, total: {len(all_tokens)}")
            offset += 50
            await asyncio.sleep(REQUEST_DELAY * 2)
        
        print(f"  ✅ Total tokens: {len(all_tokens)}")
        
        # 3. Enrich data
        print("\n🔍 ENRICHMENT: Adding DexScreener details")
        print("-" * 40)
        
        enriched = []
        for i, token in enumerate(all_tokens[:target_count]):
            if token.data_source == "pumpfun":
                token = await self.enrich_with_dexscreener(token)
            enriched.append(token)
            
            if i % 20 == 0:
                print(f"  Enriched {i+1}/{min(len(all_tokens), target_count)}...")
        
        self.tokens_data = enriched
        return enriched
    
    def save_to_csv(self, filepath: str):
        """Zapisz dataset do CSV"""
        if not self.tokens_data:
            print("❌ No data to save!")
            return
            
        filepath = Path(filepath)
        filepath.parent.mkdir(parents=True, exist_ok=True)
        
        with open(filepath, 'w', newline='', encoding='utf-8') as f:
            writer = csv.DictWriter(f, fieldnames=asdict(self.tokens_data[0]).keys())
            writer.writeheader()
            for token in self.tokens_data:
                writer.writerow(asdict(token))
        
        print(f"\n✅ Saved {len(self.tokens_data)} rows to {filepath}")
    
    def save_to_json(self, filepath: str):
        """Zapisz dataset do JSON"""
        if not self.tokens_data:
            print("❌ No data to save!")
            return
            
        filepath = Path(filepath)
        filepath.parent.mkdir(parents=True, exist_ok=True)
        
        with open(filepath, 'w', encoding='utf-8') as f:
            json.dump([asdict(t) for t in self.tokens_data], f, indent=2)
        
        print(f"✅ Saved {len(self.tokens_data)} rows to {filepath}")
    
    def print_statistics(self):
        """Wyświetl statystyki datasetu"""
        if not self.tokens_data:
            return
            
        total = len(self.tokens_data)
        rugs = sum(1 for t in self.tokens_data if t.is_rug)
        pumps = sum(1 for t in self.tokens_data if t.is_pump)
        from_dex = sum(1 for t in self.tokens_data if t.data_source == "dexscreener")
        from_pump = sum(1 for t in self.tokens_data if t.data_source == "pumpfun")
        
        print(f"\n{'='*60}")
        print("📊 DATASET STATISTICS")
        print(f"{'='*60}")
        print(f"Total tokens:      {total}")
        print(f"From DexScreener:  {from_dex} ({from_dex/total*100:.1f}%)")
        print(f"From Pump.fun:     {from_pump} ({from_pump/total*100:.1f}%)")
        print(f"")
        print(f"🎯 LABELS:")
        print(f"  Rugs (>90% drop):  {rugs} ({rugs/total*100:.1f}%)")
        print(f"  Pumps (>100% gain): {pumps} ({pumps/total*100:.1f}%)")
        print(f"  Neutral:           {total - rugs - pumps} ({(total-rugs-pumps)/total*100:.1f}%)")
        print(f"{'='*60}\n")


async def main():
    parser = argparse.ArgumentParser(description="Generate ML dataset for TITAN V5")
    parser.add_argument("--tokens", type=int, default=500, help="Number of tokens to fetch")
    parser.add_argument("--output", type=str, default="dataset", help="Output filename (without extension)")
    parser.add_argument("--format", type=str, choices=["csv", "json", "both"], default="both")
    
    args = parser.parse_args()
    
    async with DatasetGenerator() as generator:
        await generator.generate_dataset(target_count=args.tokens)
        generator.print_statistics()
        
        output_dir = Path(__file__).parent / "data"
        
        if args.format in ["csv", "both"]:
            generator.save_to_csv(output_dir / f"{args.output}.csv")
        if args.format in ["json", "both"]:
            generator.save_to_json(output_dir / f"{args.output}.json")


if __name__ == "__main__":
    asyncio.run(main())
