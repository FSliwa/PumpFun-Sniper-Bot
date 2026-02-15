#!/usr/bin/env python3
"""
Close All Positions Script
Sells all tokens in wallet to SOL via Jupiter DEX
Works with both SPL Token and Token-2022
"""

import asyncio
import aiohttp
import base64
import base58
import json
import sys
from typing import Optional

# Configuration
RPC_URL = "https://mainnet.helius-rpc.com/?api-key=b2b706d5-be9b-41da-8864-9bc6cd951457"
JUPITER_QUOTE_API = "https://quote-api.jup.ag/v6/quote"
JUPITER_SWAP_API = "https://quote-api.jup.ag/v6/swap"
SOL_MINT = "So11111111111111111111111111111111111111112"

# Your wallet private key (Base58 format)
PRIVATE_KEY = "2uzzoD5X41gdoRaUoE9RMSYZGpQzAa8qWkHDWKqoGY4he421L8WRd1aeRJ4gXCMxWQ8YxKg5YwMsq8W83Ypgb32M"


def get_keypair():
    """Load keypair from private key"""
    try:
        from solders.keypair import Keypair
        secret_key = base58.b58decode(PRIVATE_KEY)
        return Keypair.from_bytes(secret_key)
    except ImportError:
        print("❌ Please install solders: pip install solders")
        sys.exit(1)


async def get_token_accounts(session: aiohttp.ClientSession, wallet: str) -> list:
    """Get all token accounts with balances"""
    payload = {
        "jsonrpc": "2.0",
        "id": 1,
        "method": "getTokenAccountsByOwner",
        "params": [
            wallet,
            {"programId": "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA"},
            {"encoding": "jsonParsed"}
        ]
    }
    
    async with session.post(RPC_URL, json=payload) as resp:
        data = await resp.json()
        spl_accounts = data.get("result", {}).get("value", [])
    
    # Also get Token-2022 accounts
    payload["params"][1] = {"programId": "TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb"}
    async with session.post(RPC_URL, json=payload) as resp:
        data = await resp.json()
        token2022_accounts = data.get("result", {}).get("value", [])
    
    return spl_accounts + token2022_accounts


async def get_jupiter_quote(session: aiohttp.ClientSession, input_mint: str, amount: int) -> Optional[dict]:
    """Get Jupiter swap quote"""
    params = {
        "inputMint": input_mint,
        "outputMint": SOL_MINT,
        "amount": str(amount),
        "slippageBps": "1000",  # 10% slippage for memecoins
        "onlyDirectRoutes": "false"
    }
    
    try:
        async with session.get(JUPITER_QUOTE_API, params=params) as resp:
            if resp.status == 200:
                return await resp.json()
            else:
                error = await resp.text()
                print(f"  ⚠️ No route found: {error[:100]}")
                return None
    except Exception as e:
        print(f"  ❌ Quote error: {e}")
        return None


async def get_jupiter_swap_tx(session: aiohttp.ClientSession, quote: dict, wallet: str) -> Optional[str]:
    """Get Jupiter swap transaction"""
    payload = {
        "quoteResponse": quote,
        "userPublicKey": wallet,
        "wrapAndUnwrapSol": True,
        "dynamicComputeUnitLimit": True,
        "prioritizationFeeLamports": 100000  # 0.0001 SOL priority fee
    }
    
    try:
        async with session.post(JUPITER_SWAP_API, json=payload) as resp:
            if resp.status == 200:
                data = await resp.json()
                return data.get("swapTransaction")
            else:
                error = await resp.text()
                print(f"  ⚠️ Swap TX error: {error[:100]}")
                return None
    except Exception as e:
        print(f"  ❌ Swap error: {e}")
        return None


async def send_transaction(session: aiohttp.ClientSession, tx_base64: str, keypair) -> Optional[str]:
    """Sign and send transaction"""
    try:
        from solders.transaction import VersionedTransaction
        from solders.signature import Signature
        
        # Decode transaction
        tx_bytes = base64.b64decode(tx_base64)
        tx = VersionedTransaction.from_bytes(tx_bytes)
        
        # Sign transaction
        signature = keypair.sign_message(bytes(tx.message))
        signed_tx = VersionedTransaction.populate(tx.message, [signature])
        
        # Serialize and send
        tx_base64_signed = base64.b64encode(bytes(signed_tx)).decode()
        
        payload = {
            "jsonrpc": "2.0",
            "id": 1,
            "method": "sendTransaction",
            "params": [
                tx_base64_signed,
                {
                    "encoding": "base64",
                    "skipPreflight": True,
                    "maxRetries": 3
                }
            ]
        }
        
        async with session.post(RPC_URL, json=payload) as resp:
            data = await resp.json()
            if "result" in data:
                return data["result"]
            else:
                print(f"  ❌ Send error: {data.get('error', {}).get('message', 'Unknown')}")
                return None
                
    except Exception as e:
        print(f"  ❌ Transaction error: {e}")
        return None


async def close_position(session: aiohttp.ClientSession, mint: str, amount: int, decimals: int, keypair, wallet: str) -> bool:
    """Close a single position by selling to SOL"""
    print(f"\n📤 Selling {mint[:8]}...{mint[-4:]}")
    print(f"   Amount: {amount / (10**decimals):,.2f} tokens")
    
    # Get quote
    quote = await get_jupiter_quote(session, mint, amount)
    if not quote:
        return False
    
    out_amount = int(quote.get("outAmount", 0))
    print(f"   Expected: ~{out_amount / 1e9:.6f} SOL")
    
    # Get swap transaction
    swap_tx = await get_jupiter_swap_tx(session, quote, wallet)
    if not swap_tx:
        return False
    
    # Send transaction
    signature = await send_transaction(session, swap_tx, keypair)
    if signature:
        print(f"   ✅ Sold! TX: {signature}")
        return True
    
    return False


async def main():
    print("=" * 60)
    print("🔄 CLOSE ALL POSITIONS - Sell all tokens to SOL")
    print("=" * 60)
    
    # Load keypair
    keypair = get_keypair()
    wallet = str(keypair.pubkey())
    print(f"\n👛 Wallet: {wallet}")
    
    async with aiohttp.ClientSession() as session:
        # Get all token accounts
        print("\n🔍 Scanning token accounts...")
        accounts = await get_token_accounts(session, wallet)
        
        # Filter accounts with balance > 0
        positions = []
        for acc in accounts:
            info = acc.get("account", {}).get("data", {}).get("parsed", {}).get("info", {})
            mint = info.get("mint", "")
            amount = int(info.get("tokenAmount", {}).get("amount", "0"))
            decimals = info.get("tokenAmount", {}).get("decimals", 0)
            
            if amount > 0 and mint != SOL_MINT:
                positions.append({
                    "mint": mint,
                    "amount": amount,
                    "decimals": decimals,
                    "ui_amount": amount / (10**decimals) if decimals else amount
                })
        
        if not positions:
            print("\n✅ No token positions found! Wallet is clean.")
            return
        
        print(f"\n📊 Found {len(positions)} positions with balance:")
        for i, pos in enumerate(positions, 1):
            print(f"   {i}. {pos['mint'][:8]}...{pos['mint'][-4:]}: {pos['ui_amount']:,.2f} tokens")
        
        # Confirm
        print("\n⚠️  This will sell ALL tokens to SOL!")
        confirm = input("Type 'SELL' to confirm: ")
        if confirm != "SELL":
            print("❌ Cancelled.")
            return
        
        # Close each position
        print("\n" + "=" * 60)
        print("🚀 Starting to close positions...")
        print("=" * 60)
        
        success = 0
        failed = 0
        
        for pos in positions:
            try:
                result = await close_position(
                    session, 
                    pos["mint"], 
                    pos["amount"],
                    pos["decimals"],
                    keypair, 
                    wallet
                )
                if result:
                    success += 1
                else:
                    failed += 1
                
                # Small delay between transactions
                await asyncio.sleep(1)
                
            except Exception as e:
                print(f"  ❌ Error: {e}")
                failed += 1
        
        print("\n" + "=" * 60)
        print(f"📊 SUMMARY: {success} sold, {failed} failed")
        print("=" * 60)
        
        # Check final SOL balance
        payload = {
            "jsonrpc": "2.0",
            "id": 1,
            "method": "getBalance",
            "params": [wallet]
        }
        async with session.post(RPC_URL, json=payload) as resp:
            data = await resp.json()
            balance = data.get("result", {}).get("value", 0)
            print(f"\n💰 Final SOL balance: {balance / 1e9:.6f} SOL")


if __name__ == "__main__":
    asyncio.run(main())
