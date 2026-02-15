#!/usr/bin/env python3
"""Check ATA programs"""
import asyncio
import aiohttp
import base58

RPC = "https://mainnet.helius-rpc.com/?api-key=b2b706d5-be9b-41da-8864-9bc6cd951457"
WALLET = "EPYLABZ6tzzEab8USYaQatvfYqW3LWAe5zkZhUgNHQdb"
SPL_PROGRAM = "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA"

async def main():
    async with aiohttp.ClientSession() as s:
        # Get SPL ATAs
        r = await s.post(RPC, json={
            "jsonrpc": "2.0", "id": 1,
            "method": "getTokenAccountsByOwner",
            "params": [WALLET, {"programId": SPL_PROGRAM}, {"encoding": "jsonParsed"}]
        })
        d = await r.json()
        accounts = d.get("result", {}).get("value", [])
        
        print("SPL Token Accounts:\n")
        for acc in accounts:
            pubkey = acc.get("pubkey")
            info = acc.get("account", {}).get("data", {}).get("parsed", {}).get("info", {})
            mint = info.get("mint", "")
            amount = int(info.get("tokenAmount", {}).get("amount", "0"))
            
            if amount > 0:
                # Check mint's program
                r2 = await s.post(RPC, json={
                    "jsonrpc": "2.0", "id": 1,
                    "method": "getAccountInfo",
                    "params": [mint, {"encoding": "jsonParsed"}]
                })
                d2 = await r2.json()
                mint_owner = d2.get("result", {}).get("value", {}).get("owner", "?")
                
                # Determine if SPL or Token-2022
                if "Tokenkeg" in mint_owner:
                    label = "SPL ✅"
                elif "TokenzQd" in mint_owner:
                    label = "Token-2022"
                else:
                    label = mint_owner
                
                print(f"ATA: {pubkey}")
                print(f"  Mint: {mint}")
                print(f"  Mint Program: {label}")
                print(f"  Amount: {amount}")
                print()

asyncio.run(main())
