#!/usr/bin/env python3
"""Check transaction status"""
import asyncio
import aiohttp

RPC_URL = "https://mainnet.helius-rpc.com/?api-key=b2b706d5-be9b-41da-8864-9bc6cd951457"

TXS = [
    ("Fk1Z5y [SPL]", "4ptrJax3NkqSbQif9c8L6fkxfs1ko4NihBawkrW8jhm27PkFDmyijX61xEEWoyzyisey82ARJTWoEhhmUUHH86JT"),
    ("FsB1vb [SPL]", "3fyEeUWeVKvYbB4uFRZUGj3fqYxK1yX4zxLEbcUjfWESobHr5H9B7b9WkqjtZ5jbdAG1tWCZUzDfChS7nx34nLtW"),
    ("GyAwiv [SPL]", "4Qq4azUXJgwA4ZwSzRAhn4V2jMFY2YEktRLPigSZJsRwaaK6xXCyGKhy54wgFbhRg4FSXnVwJbDpQfoBTSP4mYWC"),
    ("DWoe35 [SPL]", "3k7M9THL8dupXi8x6XaJe26uMSrfwBS6tqTyXWcYEjgJwMahs94Y6GDCmQzHjCDD2YYk4A3vLa2z5pQEXfWYpiZV"),
    ("C5niyB [SPL]", "4yYrow2mrNPrvP92p1VjhjiCxhjF5HPsc2cuLdyGtPZfxPGzGDSCq7x72KLqkw25hQJQ12ywgAHJQUTz8gDPesTq"),
]

async def main():
    async with aiohttp.ClientSession() as s:
        # Check balance
        r = await s.post(RPC_URL, json={
            "jsonrpc": "2.0", "id": 1, 
            "method": "getBalance", 
            "params": ["EPYLABZ6tzzEab8USYaQatvfYqW3LWAe5zkZhUgNHQdb"]
        })
        d = await r.json()
        print(f"💰 Current SOL Balance: {d['result']['value']/1e9:.6f} SOL\n")
        
        print("Transaction Status:")
        print("-" * 50)
        
        for name, tx in TXS:
            r = await s.post(RPC_URL, json={
                "jsonrpc": "2.0", "id": 1,
                "method": "getTransaction",
                "params": [tx, {"encoding": "jsonParsed"}]
            })
            d = await r.json()
            result = d.get("result")
            if result:
                err = result.get("meta", {}).get("err")
                if err:
                    print(f"❌ {name}: FAILED - {err}")
                else:
                    print(f"✅ {name}: SUCCESS")
            else:
                print(f"⏳ {name}: PENDING")

asyncio.run(main())
