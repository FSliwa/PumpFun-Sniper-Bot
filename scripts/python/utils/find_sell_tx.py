#!/usr/bin/env python3
"""Find a successful Pump.fun sell transaction for this token"""
import asyncio
import aiohttp

RPC = "https://mainnet.helius-rpc.com/?api-key=b2b706d5-be9b-41da-8864-9bc6cd951457"
MINT = "Fk1Z5ynnLZe1Sn7xx2rNawjjxpqZQ6QPPB7XuW6upump"
PUMP_FUN = "6EF8rrecthR5Dkzon8Nwu78hRvfCKubJ14M5uBEwF6P"

async def main():
    async with aiohttp.ClientSession() as s:
        # Get recent transactions for the mint
        r = await s.post(RPC, json={
            "jsonrpc": "2.0", "id": 1,
            "method": "getSignaturesForAddress",
            "params": [MINT, {"limit": 50}]
        })
        d = await r.json()
        sigs = d.get("result", [])
        
        print(f"Checking {len(sigs)} recent transactions...\n")
        
        for sig_info in sigs[:20]:
            sig = sig_info.get("signature")
            
            # Get transaction details
            r = await s.post(RPC, json={
                "jsonrpc": "2.0", "id": 1,
                "method": "getTransaction",
                "params": [sig, {"encoding": "jsonParsed", "maxSupportedTransactionVersion": 0}]
            })
            d = await r.json()
            tx = d.get("result")
            
            if not tx:
                continue
            
            # Check if it's a Pump.fun transaction
            msg = tx.get("transaction", {}).get("message", {})
            accounts = msg.get("accountKeys", [])
            
            pump_involved = False
            for acc in accounts:
                pubkey = acc.get("pubkey") if isinstance(acc, dict) else acc
                if pubkey == PUMP_FUN:
                    pump_involved = True
                    break
            
            if pump_involved:
                err = tx.get("meta", {}).get("err")
                status = "❌ FAILED" if err else "✅ SUCCESS"
                
                # Check instructions
                instructions = msg.get("instructions", [])
                for ix in instructions:
                    prog = ix.get("programId")
                    if prog == PUMP_FUN:
                        print(f"{status} TX: {sig[:40]}...")
                        if not err:
                            # Print account details
                            ix_accounts = ix.get("accounts", [])
                            print(f"   Instruction accounts: {len(ix_accounts)}")
                            for i, acc in enumerate(ix_accounts[:10]):
                                print(f"   {i}: {acc}")
                            print()
                            return  # Found one!

asyncio.run(main())
