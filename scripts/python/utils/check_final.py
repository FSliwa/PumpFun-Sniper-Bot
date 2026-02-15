#!/usr/bin/env python3
import asyncio
import aiohttp

RPC = "https://mainnet.helius-rpc.com/?api-key=b2b706d5-be9b-41da-8864-9bc6cd951457"
WALLET = "EPYLABZ6tzzEab8USYaQatvfYqW3LWAe5zkZhUgNHQdb"

TXS = [
    "HX8E9WaLTogFMAh8vSBECxE5AV5Dy2TqWUmN4TLJYuArinUHDhAiER63WR5eJMrmxMepfxwa6oyVEWeFyzaNr1r",
    "5vVvGABiFh3qZBrEohRHhs3DVSjag5j62mS77qrmB9bBMoqSHQtTMK74HzcFcRuoqjMMa8bmVSjsQyo8rGWAXGdg",
    "2Xc6uoLcgsuiov4GW9XZWvtZQuyKdThGEP7b9HN9YsiWecY1Xf9stod3CRzy1D3ExW96cw3xav7okGDJZNpN7hj2",
    "4HaroVqNPqh1adrYHCjpMuHZ3hVrVvBb9qoAR8LFBBtEjkLgnqzp6kt4itMxcYLErKskMnmMuqNg53HDrmbUKcyd",
    "kfBeX7J6M3DarugNq9ipfvM7WYwjjjV7TyCW7uNpKNs8i7Sp8F8wHBc9s791JNTtwkkPxxbM1geeRcCr4Z1Gijp",
]

async def main():
    await asyncio.sleep(5)  # Wait for confirmations
    
    async with aiohttp.ClientSession() as s:
        print("Transaction Status:\n")
        for tx in TXS:
            r = await s.post(RPC, json={
                "jsonrpc": "2.0", "id": 1,
                "method": "getTransaction",
                "params": [tx, {"encoding": "jsonParsed", "maxSupportedTransactionVersion": 0}]
            })
            d = await r.json()
            result = d.get("result")
            if result:
                err = result.get("meta", {}).get("err")
                if err:
                    print(f"❌ {tx[:24]}... FAILED: {err}")
                else:
                    print(f"✅ {tx[:24]}... SUCCESS")
            else:
                print(f"⏳ {tx[:24]}... PENDING")
        
        r = await s.post(RPC, json={
            "jsonrpc": "2.0", "id": 1,
            "method": "getBalance", "params": [WALLET]
        })
        d = await r.json()
        print(f"\n💰 SOL Balance: {d['result']['value']/1e9:.6f} SOL")

asyncio.run(main())
