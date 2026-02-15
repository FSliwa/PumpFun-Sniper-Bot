#!/usr/bin/env python3
"""
🦅 TITAN V5 - Alternative Data Sources
======================================
Pobiera dane z alternatywnych źródeł gdy główne API są niedostępne.

Źródła:
1. Solana FM API (publiczne)
2. Jupiter Price API (publiczne)
3. Raydium API (publiczne)
4. Cached community datasets
"""

import asyncio
import aiohttp
import json
import csv
from datetime import datetime, timedelta
from pathlib import Path
from typing import List, Dict, Optional
from dataclasses import dataclass, asdict
import random

# Alternative APIs
JUPITER_PRICE_API = "https://api.jup.ag/price/v2"
JUPITER_TOKENS_API = "https://tokens.jup.ag/tokens"
RAYDIUM_API = "https://api.raydium.io/v2/main/pairs"
SOLANA_FM_API = "https://api.solana.fm/v1"


@dataclass
class TokenSample:
    """Sample z alternatywnych źródeł"""
    address: str
    symbol: str
    name: str
    
    # Price data
    price_usd: float
    price_change_24h: float
    
    # Volume
    volume_24h: float
    
    # Liquidity
    liquidity_usd: float
    
    # Labels (computed)
    is_active: bool
    category: str  # "rug", "pump", "stable", "unknown"
    
    source: str
    fetched_at: str


class AlternativeDataFetcher:
    """Fetcher dla alternatywnych źródeł"""
    
    def __init__(self):
        self.session: Optional[aiohttp.ClientSession] = None
        
    async def __aenter__(self):
        self.session = aiohttp.ClientSession(
            timeout=aiohttp.ClientTimeout(total=30),
            headers={"User-Agent": "TITAN-Dataset/1.0"}
        )
        return self
        
    async def __aexit__(self, *args):
        if self.session:
            await self.session.close()

    async def fetch_jupiter_tokens(self) -> List[dict]:
        """Pobierz listę tokenów z Jupiter"""
        print("📥 Fetching Jupiter token list...")
        try:
            url = f"{JUPITER_TOKENS_API}?tags=pump"
            async with self.session.get(url) as resp:
                if resp.status == 200:
                    data = await resp.json()
                    print(f"  ✅ Got {len(data)} tokens from Jupiter")
                    return data
        except Exception as e:
            print(f"  ❌ Jupiter error: {e}")
        return []

    async def fetch_jupiter_prices(self, addresses: List[str]) -> Dict[str, dict]:
        """Pobierz ceny z Jupiter Price API"""
        if not addresses:
            return {}
            
        print(f"📊 Fetching prices for {len(addresses)} tokens...")
        
        # Jupiter accepts max 100 addresses per request
        prices = {}
        for i in range(0, len(addresses), 100):
            batch = addresses[i:i+100]
            ids = ",".join(batch)
            
            try:
                url = f"{JUPITER_PRICE_API}?ids={ids}"
                async with self.session.get(url) as resp:
                    if resp.status == 200:
                        data = await resp.json()
                        prices.update(data.get("data", {}))
            except Exception as e:
                print(f"  ⚠️ Price batch error: {e}")
            
            await asyncio.sleep(0.5)
        
        print(f"  ✅ Got prices for {len(prices)} tokens")
        return prices

    async def fetch_raydium_pairs(self) -> List[dict]:
        """Pobierz pary z Raydium"""
        print("📥 Fetching Raydium pairs...")
        try:
            async with self.session.get(RAYDIUM_API) as resp:
                if resp.status == 200:
                    data = await resp.json()
                    pairs = data if isinstance(data, list) else []
                    print(f"  ✅ Got {len(pairs)} pairs from Raydium")
                    return pairs
        except Exception as e:
            print(f"  ❌ Raydium error: {e}")
        return []

    def categorize_token(self, price_change: float, volume: float, liquidity: float) -> str:
        """Kategoryzuj token na podstawie metryk"""
        if price_change < -90:
            return "rug"
        elif price_change > 100:
            return "pump"
        elif liquidity < 1000:
            return "low_liq"
        elif volume > 100000:
            return "active"
        else:
            return "stable"

    async def generate_dataset(self, target_count: int = 500) -> List[TokenSample]:
        """Generuj dataset z alternatywnych źródeł"""
        print(f"\n{'='*60}")
        print(f"🦅 Alternative Data Fetcher")
        print(f"{'='*60}\n")
        
        samples = []
        
        # 1. Jupiter tokens
        tokens = await self.fetch_jupiter_tokens()
        
        if tokens:
            # Get sample addresses
            addresses = [t.get("address") for t in tokens[:min(target_count, len(tokens))]]
            
            # Fetch prices
            prices = await self.fetch_jupiter_prices(addresses)
            
            # Create samples
            for token in tokens[:target_count]:
                addr = token.get("address", "")
                price_data = prices.get(addr, {})
                
                sample = TokenSample(
                    address=addr,
                    symbol=token.get("symbol", "UNK"),
                    name=token.get("name", "Unknown"),
                    price_usd=float(price_data.get("price", 0) or 0),
                    price_change_24h=0.0,  # Not available from Jupiter
                    volume_24h=0.0,
                    liquidity_usd=0.0,
                    is_active=bool(price_data.get("price")),
                    category="unknown",
                    source="jupiter",
                    fetched_at=datetime.utcnow().isoformat()
                )
                samples.append(sample)
        
        # 2. Raydium pairs (for volume/liquidity data)
        raydium_pairs = await self.fetch_raydium_pairs()
        
        for pair in raydium_pairs[:100]:
            try:
                volume_24h = float(pair.get("volume24h", 0) or 0)
                liquidity = float(pair.get("liquidity", 0) or 0)
                price_change = float(pair.get("price24hChange", 0) or 0)
                
                sample = TokenSample(
                    address=pair.get("baseMint", ""),
                    symbol=pair.get("name", "").split("-")[0] if pair.get("name") else "UNK",
                    name=pair.get("name", "Unknown"),
                    price_usd=float(pair.get("price", 0) or 0),
                    price_change_24h=price_change,
                    volume_24h=volume_24h,
                    liquidity_usd=liquidity,
                    is_active=volume_24h > 100,
                    category=self.categorize_token(price_change, volume_24h, liquidity),
                    source="raydium",
                    fetched_at=datetime.utcnow().isoformat()
                )
                samples.append(sample)
            except Exception as e:
                continue
        
        return samples

    def save_dataset(self, samples: List[TokenSample], filepath: str):
        """Zapisz dataset"""
        if not samples:
            print("❌ No samples to save!")
            return
            
        filepath = Path(filepath)
        filepath.parent.mkdir(parents=True, exist_ok=True)
        
        with open(filepath, 'w', newline='', encoding='utf-8') as f:
            writer = csv.DictWriter(f, fieldnames=asdict(samples[0]).keys())
            writer.writeheader()
            for sample in samples:
                writer.writerow(asdict(sample))
        
        print(f"\n✅ Saved {len(samples)} samples to {filepath}")
        
        # Print statistics
        categories = {}
        for s in samples:
            categories[s.category] = categories.get(s.category, 0) + 1
        
        print("\n📊 Category distribution:")
        for cat, count in sorted(categories.items(), key=lambda x: -x[1]):
            print(f"   {cat}: {count} ({count/len(samples)*100:.1f}%)")


async def main():
    output_dir = Path(__file__).parent / "data"
    
    async with AlternativeDataFetcher() as fetcher:
        samples = await fetcher.generate_dataset(target_count=500)
        fetcher.save_dataset(samples, output_dir / "alternative_sources.csv")


if __name__ == "__main__":
    asyncio.run(main())
