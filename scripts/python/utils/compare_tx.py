#!/usr/bin/env python3
"""Analyze successful sell transaction"""
import asyncio
import aiohttp

RPC = "https://mainnet.helius-rpc.com/?api-key=b2b706d5-be9b-41da-8864-9bc6cd951457"
SUCCESS_TX = "5jDgB1crmGEEd8UgREVb2kpVR65GV5StaKmJjYpRPbvv7UFYV8fdVx9tZTeT6E6viea8fgXbBxPNd7AEDHNVjxbh"
FAILED_TX = "kPVZbhVyhqrErUXTo4nUpnrHEwK8coLk7irgZHkPW7EADNrqjeoWbYfYFKHmajGEszcyyXWt9Df4i8Rb7Emq1mu"
PUMP_FUN = "6EF8rrecthR5Dkzon8Nwu78hRvfCKubJ14M5uBEwF6P"

async def analyze_tx(session, sig, label):
    r = await session.post(RPC, json={
        "jsonrpc": "2.0", "id": 1,
        "method": "getTransaction",
        "params": [sig, {"encoding": "jsonParsed", "maxSupportedTransactionVersion": 0}]
    })
    d = await r.json()
    tx = d.get("result", {})
    
    print(f"\n{'='*60}")
    print(f"{label}: {sig[:40]}...")
    print(f"{'='*60}")
    
    msg = tx.get("transaction", {}).get("message", {})
    instructions = msg.get("instructions", [])
    
    for ix in instructions:
        prog = ix.get("programId")
        if prog == PUMP_FUN:
            accounts = ix.get("accounts", [])
            data = ix.get("data", "")
            
            print(f"\nPump.fun instruction:")
            print(f"Accounts ({len(accounts)}):")
            for i, acc in enumerate(accounts):
                print(f"  {i:2}: {acc}")
            print(f"\nData (first 50 chars): {data[:50]}...")

async def main():
    async with aiohttp.ClientSession() as s:
        await analyze_tx(s, SUCCESS_TX, "✅ SUCCESS")
        await analyze_tx(s, FAILED_TX, "❌ FAILED")

asyncio.run(main())
