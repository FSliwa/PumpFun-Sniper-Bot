#!/usr/bin/env python3
"""Check mint token programs"""
import asyncio
import aiohttp

RPC = "https://mainnet.helius-rpc.com/?api-key=b2b706d5-be9b-41da-8864-9bc6cd951457"

MINTS = [
    "Fk1Z5ynnLZe1Sn7xpMn9c5kW3tBvbcLYZREQJC2B8CAo",
    "FsB1vbZT65eHYK54dTd9eo1aAWCvAbUP4vJ3fLnKrZTr",
    "GyAwivxsHccuaZDJfE5i6u9J23F6TwEJvQRWaJPFZvUp",
    "DWoe35ZNnScd89A8EjGkkpU1K6HXJJBb6h2kLNJWpump",
    "C5niyBYpAJCGA4MUbDd7NmUbL7P1L7VtdZUBMDVcpump",
]

async def main():
    async with aiohttp.ClientSession() as s:
        print("Checking mint token programs:\n")
        for mint in MINTS:
            r = await s.post(RPC, json={
                "jsonrpc": "2.0", "id": 1,
                "method": "getAccountInfo",
                "params": [mint, {"encoding": "jsonParsed"}]
            })
            d = await r.json()
            result = d.get("result", {})
            value = result.get("value")
            if value:
                owner = value.get("owner", "unknown")
                if "Tokenkeg" in owner:
                    label = "SPL Token ✅"
                elif "TokenzQd" in owner:
                    label = "Token-2022 ❌"
                else:
                    label = owner
                print(f"{mint[:16]}... = {label}")
            else:
                print(f"{mint[:16]}... = NOT FOUND")

asyncio.run(main())
