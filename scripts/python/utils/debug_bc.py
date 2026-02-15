#!/usr/bin/env python3
"""Debug bonding curve for SPL tokens"""
import asyncio
import aiohttp
import base58
import struct

RPC = "https://mainnet.helius-rpc.com/?api-key=b2b706d5-be9b-41da-8864-9bc6cd951457"
PUMP_FUN_PROGRAM = "6EF8rrecthR5Dkzon8Nwu78hRvfCKubJ14M5uBEwF6P"

MINTS = [
    "Fk1Z5ynnLZe1Sn7xx2rNawjjxpqZQ6QPPB7XuW6upump",  # SPL
    "AJJsHGKGmHtuPFxwiNtT6VRxQH5o1FQTLGCNrEzxpump",  # Token-2022
]

def find_pda(seeds, program_id_bytes):
    from solders.pubkey import Pubkey
    program = Pubkey.from_bytes(program_id_bytes)
    for bump in range(255, -1, -1):
        try:
            pda = Pubkey.create_program_address(seeds + [bytes([bump])], program)
            return bytes(pda)
        except:
            continue
    return None

async def main():
    async with aiohttp.ClientSession() as s:
        print("Analyzing bonding curves:\n")
        
        for mint in MINTS:
            print(f"Mint: {mint}")
            
            # Check mint account
            r = await s.post(RPC, json={
                "jsonrpc": "2.0", "id": 1,
                "method": "getAccountInfo",
                "params": [mint, {"encoding": "jsonParsed"}]
            })
            d = await r.json()
            mint_acc = d.get("result", {}).get("value", {})
            mint_owner = mint_acc.get("owner", "NOT FOUND")
            print(f"  Mint Owner: {mint_owner}")
            
            # Derive bonding curve
            mint_bytes = base58.b58decode(mint)
            bc_bytes = find_pda([b"bonding-curve", mint_bytes], base58.b58decode(PUMP_FUN_PROGRAM))
            bc_address = base58.b58encode(bc_bytes).decode()
            print(f"  Bonding Curve: {bc_address}")
            
            # Check bonding curve
            r = await s.post(RPC, json={
                "jsonrpc": "2.0", "id": 1,
                "method": "getAccountInfo",
                "params": [bc_address, {"encoding": "base64"}]
            })
            d = await r.json()
            bc_acc = d.get("result", {}).get("value")
            
            if bc_acc:
                import base64
                data = base64.b64decode(bc_acc["data"][0])
                print(f"  BC Data length: {len(data)} bytes")
                
                if len(data) >= 81:
                    virtual_token = struct.unpack("<Q", data[8:16])[0]
                    virtual_sol = struct.unpack("<Q", data[16:24])[0]
                    complete = data[48] != 0
                    creator = base58.b58encode(data[49:81]).decode()
                    print(f"  Virtual Token: {virtual_token}")
                    print(f"  Virtual SOL: {virtual_sol}")
                    print(f"  Complete: {complete}")
                    print(f"  Creator: {creator}")
            else:
                print(f"  BC: NOT FOUND")
            
            print()

asyncio.run(main())
