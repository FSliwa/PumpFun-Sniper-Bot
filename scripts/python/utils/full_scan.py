#!/usr/bin/env python3
"""Full scan of wallet positions"""
import asyncio
import aiohttp

RPC = "https://mainnet.helius-rpc.com/?api-key=b2b706d5-be9b-41da-8864-9bc6cd951457"
WALLET = "EPYLABZ6tzzEab8USYaQatvfYqW3LWAe5zkZhUgNHQdb"
SPL_PROGRAM = "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA"
T22_PROGRAM = "TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb"

async def main():
    async with aiohttp.ClientSession() as s:
        print("=" * 70)
        print("FULL WALLET SCAN")
        print("=" * 70)
        
        # Get balance
        r = await s.post(RPC, json={
            "jsonrpc": "2.0", "id": 1,
            "method": "getBalance",
            "params": [WALLET]
        })
        d = await r.json()
        print(f"\n💰 SOL Balance: {d['result']['value']/1e9:.6f} SOL\n")
        
        all_positions = []
        
        for program, label in [(SPL_PROGRAM, "SPL"), (T22_PROGRAM, "2022")]:
            r = await s.post(RPC, json={
                "jsonrpc": "2.0", "id": 1,
                "method": "getTokenAccountsByOwner",
                "params": [
                    WALLET,
                    {"programId": program},
                    {"encoding": "jsonParsed"}
                ]
            })
            d = await r.json()
            accounts = d.get("result", {}).get("value", [])
            
            for acc in accounts:
                info = acc.get("account", {}).get("data", {}).get("parsed", {}).get("info", {})
                mint = info.get("mint", "")
                amount = int(info.get("tokenAmount", {}).get("amount", "0"))
                decimals = info.get("tokenAmount", {}).get("decimals", 0)
                ui_amount = amount / (10**decimals) if decimals else amount
                
                if amount > 0:
                    all_positions.append({
                        "mint": mint,
                        "amount": amount,
                        "ui_amount": ui_amount,
                        "program": label
                    })
        
        print(f"📊 Positions with balance > 0:\n")
        
        spl_count = 0
        t22_count = 0
        
        for p in sorted(all_positions, key=lambda x: x["program"]):
            program_icon = "✅" if p["program"] == "SPL" else "❌"
            print(f"{program_icon} [{p['program']}] {p['mint']}")
            print(f"         Amount: {p['ui_amount']:,.0f} tokens\n")
            if p["program"] == "SPL":
                spl_count += 1
            else:
                t22_count += 1
        
        print(f"\n📈 Summary: {spl_count} SPL tokens, {t22_count} Token-2022 tokens")
        print("\n⚠️ Token-2022 tokens CANNOT be sold on Pump.fun!")
        print("   Only SPL tokens can be sold via bonding curve.")

asyncio.run(main())
