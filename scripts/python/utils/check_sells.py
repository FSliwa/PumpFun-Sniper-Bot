#!/usr/bin/env python3
import asyncio
import aiohttp

RPC = "https://mainnet.helius-rpc.com/?api-key=b2b706d5-be9b-41da-8864-9bc6cd951457"
WALLET = "EPYLABZ6tzzEab8USYaQatvfYqW3LWAe5zkZhUgNHQdb"

TXS = [
    "kPVZbhVyhqrErUXTo4nUpnrHEwK8coLk7irgZHkPW7EADNrqjeoWbYfYFKHmajGEszcyyXWt9Df4i8Rb7Emq1mu",
    "2Qpi6i74oGEP6yPQjtr2LNDJjv1ku2qKou8FtQqx9bodfBmmF54ggwdeuATm5qnynpXxwUMYmCuPvdMCL7ytdjdZ",
    "296dSBMmGckNvjx8L41m8j9GWn6rVjYtUr8rSp8qTm1NjbLGGaWb53yckS9HCHhfpqpgBjdrSTnzmdMiQipXvEgK",
    "UHc1iXxPPbphckFYZjTLV9WPiXaUEJZivw8aWETE3hp6JCWxuGeVPMgJLgGrDWEwrL2wGn6HYyNfYFzcr6LuZdq",
    "5JT35GZGABcXfsTjnNgQtpMzDCEASALRHS3iHpUGVJE2iVwTdXECy932BA6u9WvV3d52FWHwAdVGLHYpqRgh6qRr",
]

async def main():
    async with aiohttp.ClientSession() as s:
        print("Transaction Status:\n")
        for tx in TXS:
            r = await s.post(RPC, json={
                "jsonrpc": "2.0", "id": 1,
                "method": "getTransaction",
                "params": [tx, {"encoding": "jsonParsed"}]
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
