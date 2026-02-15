#!/usr/bin/env python3
"""
Close All Positions Script (Non-Interactive)
For running on server without user input
Sells all tokens in wallet to SOL via Jupiter DEX
"""

import asyncio
import aiohttp
import base64
import base58
import json
import sys
import os
from typing import Optional

# Configuration
RPC_URL = "https://mainnet.helius-rpc.com/?api-key=b2b706d5-be9b-41da-8864-9bc6cd951457"
JUPITER_QUOTE_API = "https://quote-api.jup.ag/v6/quote"
JUPITER_SWAP_API = "https://quote-api.jup.ag/v6/swap"
SOL_MINT = "So11111111111111111111111111111111111111112"

# Load from env or use default
PRIVATE_KEY = os.getenv("PRIVATE_KEY", "2uzzoD5X41gdoRaUoE9RMSYZGpQzAa8qWkHDWKqoGY4he421L8WRd1aeRJ4gXCMxWQ8YxKg5YwMsq8W83Ypgb32M")


def get_keypair():
    """Load keypair from private key"""
    try:
        from solders.keypair import Keypair
        secret_key = base58.b58decode(PRIVATE_KEY)
        return Keypair.from_bytes(secret_key)
    except ImportError:
        print("❌ Please install: pip3 install solders base58 aiohttp")
        sys.exit(1)


async def get_token_accounts(session: aiohttp.ClientSession, wallet: str) -> list:
    """Get all token accounts with balances"""
    all_accounts = []
    
    for program_id in ["TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA", "TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb"]:
        payload = {
            "jsonrpc": "2.0",
            "id": 1,
            "method": "getTokenAccountsByOwner",
            "params": [
                wallet,
                {"programId": program_id},
                {"encoding": "jsonParsed"}
            ]
        }
        
        async with session.post(RPC_URL, json=payload) as resp:
            data = await resp.json()
            accounts = data.get("result", {}).get("value", [])
            all_accounts.extend(accounts)
    
    return all_accounts


async def get_jupiter_quote(session: aiohttp.ClientSession, input_mint: str, amount: int) -> Optional[dict]:
    """Get Jupiter swap quote"""
    params = {
        "inputMint": input_mint,
        "outputMint": SOL_MINT,
        "amount": str(amount),
        "slippageBps": "1500",  # 15% slippage for memecoins
    }
    
    try:
        async with session.get(JUPITER_QUOTE_API, params=params, timeout=aiohttp.ClientTimeout(total=10)) as resp:
            if resp.status == 200:
                return await resp.json()
            return None
    except:
        return None


async def get_jupiter_swap_tx(session: aiohttp.ClientSession, quote: dict, wallet: str) -> Optional[str]:
    """Get Jupiter swap transaction"""
    payload = {
        "quoteResponse": quote,
        "userPublicKey": wallet,
        "wrapAndUnwrapSol": True,
        "dynamicComputeUnitLimit": True,
        "prioritizationFeeLamports": 100000
    }
    
    try:
        async with session.post(JUPITER_SWAP_API, json=payload, timeout=aiohttp.ClientTimeout(total=15)) as resp:
            if resp.status == 200:
                data = await resp.json()
                return data.get("swapTransaction")
            return None
    except:
        return None


async def send_transaction(session: aiohttp.ClientSession, tx_base64: str, keypair) -> Optional[str]:
    """Sign and send transaction"""
    try:
        from solders.transaction import VersionedTransaction
        
        tx_bytes = base64.b64decode(tx_base64)
        tx = VersionedTransaction.from_bytes(tx_bytes)
        signature = keypair.sign_message(bytes(tx.message))
        signed_tx = VersionedTransaction.populate(tx.message, [signature])
        tx_base64_signed = base64.b64encode(bytes(signed_tx)).decode()
        
        payload = {
            "jsonrpc": "2.0",
            "id": 1,
            "method": "sendTransaction",
            "params": [tx_base64_signed, {"encoding": "base64", "skipPreflight": True}]
        }
        
        async with session.post(RPC_URL, json=payload) as resp:
            data = await resp.json()
            return data.get("result")
    except Exception as e:
        print(f"  ❌ TX Error: {e}")
        return None


async def close_position(session: aiohttp.ClientSession, mint: str, amount: int, decimals: int, keypair, wallet: str) -> tuple:
    """Close a single position. Returns (success, sol_received)"""
    print(f"📤 Selling {mint[:12]}... ({amount / (10**decimals):,.0f} tokens)")
    
    quote = await get_jupiter_quote(session, mint, amount)
    if not quote:
        print(f"   ⚠️ No liquidity/route")
        return (False, 0)
    
    out_amount = int(quote.get("outAmount", 0))
    print(f"   Expected: ~{out_amount / 1e9:.6f} SOL")
    
    swap_tx = await get_jupiter_swap_tx(session, quote, wallet)
    if not swap_tx:
        print(f"   ⚠️ Swap TX failed")
        return (False, 0)
    
    signature = await send_transaction(session, swap_tx, keypair)
    if signature:
        print(f"   ✅ TX: {signature[:20]}...")
        return (True, out_amount)
    
    return (False, 0)


async def main():
    print("=" * 50)
    print("🔄 CLOSE ALL POSITIONS (Auto Mode)")
    print("=" * 50)
    
    # Check for --dry-run flag
    dry_run = "--dry-run" in sys.argv
    if dry_run:
        print("🔍 DRY RUN MODE - No transactions will be sent")
    
    keypair = get_keypair()
    wallet = str(keypair.pubkey())
    print(f"👛 Wallet: {wallet}")
    
    async with aiohttp.ClientSession() as session:
        # Get SOL balance first
        payload = {"jsonrpc": "2.0", "id": 1, "method": "getBalance", "params": [wallet]}
        async with session.post(RPC_URL, json=payload) as resp:
            data = await resp.json()
            sol_balance = data.get("result", {}).get("value", 0) / 1e9
        print(f"💰 SOL Balance: {sol_balance:.6f} SOL")
        
        if sol_balance < 0.001:
            print("❌ Insufficient SOL for transaction fees!")
            return
        
        # Get token accounts
        print("\n🔍 Scanning tokens...")
        accounts = await get_token_accounts(session, wallet)
        
        positions = []
        for acc in accounts:
            info = acc.get("account", {}).get("data", {}).get("parsed", {}).get("info", {})
            mint = info.get("mint", "")
            amount = int(info.get("tokenAmount", {}).get("amount", "0"))
            decimals = info.get("tokenAmount", {}).get("decimals", 0)
            
            if amount > 0 and mint != SOL_MINT:
                positions.append({"mint": mint, "amount": amount, "decimals": decimals})
        
        if not positions:
            print("✅ No token positions found!")
            return
        
        print(f"\n📊 Found {len(positions)} positions:\n")
        for pos in positions:
            print(f"  • {pos['mint'][:16]}... = {pos['amount'] / (10**pos['decimals']):,.0f} tokens")
        
        if dry_run:
            print("\n🔍 Dry run complete. Remove --dry-run to execute.")
            return
        
        # Close all
        print("\n" + "=" * 50)
        print("🚀 Closing positions...")
        print("=" * 50 + "\n")
        
        success = 0
        failed = 0
        total_sol = 0
        
        for pos in positions:
            try:
                result, sol = await close_position(
                    session, pos["mint"], pos["amount"], pos["decimals"], keypair, wallet
                )
                if result:
                    success += 1
                    total_sol += sol
                else:
                    failed += 1
                await asyncio.sleep(0.5)
            except Exception as e:
                print(f"  ❌ Error: {e}")
                failed += 1
        
        print("\n" + "=" * 50)
        print(f"📊 DONE: {success} sold, {failed} failed")
        print(f"💰 Recovered: ~{total_sol / 1e9:.6f} SOL")
        print("=" * 50)


if __name__ == "__main__":
    asyncio.run(main())
