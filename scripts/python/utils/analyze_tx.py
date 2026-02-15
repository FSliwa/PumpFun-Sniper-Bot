#!/usr/bin/env python3
"""Analyze pump.fun buy transaction accounts"""
import json
import urllib.request

url = "https://api.mainnet-beta.solana.com"

# Get recent signatures
payload = {
    "jsonrpc": "2.0",
    "id": 1,
    "method": "getSignaturesForAddress",
    "params": ["6EF8rrecthR5Dkzon8Nwu78hRvfCKubJ14M5uBEwF6P", {"limit": 30}]
}

req = urllib.request.Request(url, data=json.dumps(payload).encode(), headers={"Content-Type": "application/json"})
with urllib.request.urlopen(req, timeout=30) as resp:
    data = json.load(resp)

print(f"Got {len(data.get('result', []))} signatures")

# Look at first few transactions
for tx_info in data.get("result", [])[:5]:
    sig = tx_info["signature"]
    print(f"\n--- Checking {sig[:30]}... ---")
    
    payload2 = {
        "jsonrpc": "2.0",
        "id": 1,
        "method": "getTransaction",
        "params": [sig, {"encoding": "jsonParsed", "maxSupportedTransactionVersion": 0}]
    }
    
    req2 = urllib.request.Request(url, data=json.dumps(payload2).encode(), headers={"Content-Type": "application/json"})
    with urllib.request.urlopen(req2, timeout=30) as resp2:
        tx_data = json.load(resp2)
    
    if not tx_data.get("result"):
        print("  No result")
        continue
    
    msg = tx_data["result"]["transaction"]["message"]
    
    # Print all account keys first
    account_keys = msg.get("accountKeys", [])
    print(f"  Total accounts: {len(account_keys)}")
    
    # Find pump.fun instruction
    for ix in msg.get("instructions", []):
        program_id = ix.get("programId", "")
        if "6EF8rrecthR5Dkzon8Nwu78hRvfCKubJ14M5uBEwF6P" in str(program_id):
            accounts = ix.get("accounts", [])
            print(f"\n  PUMP.FUN INSTRUCTION - {len(accounts)} accounts:")
            for i, acc in enumerate(accounts):
                print(f"    {i}: {acc}")
            break
    else:
        # Check inner instructions
        meta = tx_data["result"].get("meta", {})
        for inner_ixs in meta.get("innerInstructions", []):
            for inner_ix in inner_ixs.get("instructions", []):
                if "6EF8rrecthR5Dkzon8Nwu78hRvfCKubJ14M5uBEwF6P" in str(inner_ix.get("programId", "")):
                    accounts = inner_ix.get("accounts", [])
                    print(f"\n  PUMP.FUN INNER INSTRUCTION - {len(accounts)} accounts:")
                    for i, acc in enumerate(accounts):
                        print(f"    {i}: {acc}")
                    break
