import json
import urllib.request
import time
import base64

PUMP_PROGRAM = "6EF8rrecthR5Dkzon8Nwu78hRvfCKubJ14M5uBEwF6P"
TOKEN_2022_PROGRAM = "TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb"
TOKEN_PROGRAM = "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA"
RPC_URL = "https://rpc.ankr.com/solana"

def rpc_call(method, params):
    time.sleep(0.5) # Gentle
    payload = {
        "jsonrpc": "2.0",
        "id": 1,
        "method": method,
        "params": params
    }
    req = urllib.request.Request(RPC_URL, data=json.dumps(payload).encode(), headers={"Content-Type": "application/json"})
    try:
        with urllib.request.urlopen(req, timeout=10) as resp:
            return json.load(resp).get("result")
    except Exception as e:
        print(f"RPC Error: {e}")
        return None

def get_account_owner(pubkey):
    info = rpc_call("getAccountInfo", [pubkey, {"encoding": "base64"}])
    if info and info.get("value"):
        return info["value"]["owner"]
    return None

def analyze():
    print("Fetching recent Pump.fun transactions...")
    time.sleep(1)
    try:
        signatures = rpc_call("getSignaturesForAddress", [PUMP_PROGRAM, {"limit": 15}])
    except:
        time.sleep(2)
        signatures = rpc_call("getSignaturesForAddress", [PUMP_PROGRAM, {"limit": 5}])
    
    if not signatures:
        print("No signatures found.")
        return

    print(f"Analyzing {len(signatures)} transactions...")
    
    found_2022_sell = False

    for tx_info in signatures:
        sig = tx_info["signature"]
        # print(f"Checking {sig}...")
        
        tx = rpc_call("getTransaction", [sig, {"encoding": "json", "maxSupportedTransactionVersion": 0}])
        if not tx: continue

        msg = tx["transaction"]["message"]
        accounts = msg["accountKeys"] # This might be a list of strings or objects depending on json vs jsonParsed.
        # With "encoding": "json", accounts is a list of strings usually, or separate keys/addresses.
        # Actually with "json" encoding, "accountKeys" is a list of strings.
        
        # Helper to get account key
        def get_acc(idx):
            if idx < len(accounts):
                return accounts[idx]
            return "?"

        instructions = msg["instructions"]
        
        for ix in instructions:
            prog_idx = ix["programIdIndex"]
            prog_id = get_acc(prog_idx)
            
            if prog_id == PUMP_PROGRAM:
                # Decode data
                data_b58 = ix["data"]
                import base58
                data = base58.b58decode(data_b58)
                
                # Check for "Sell" discriminator
                # Sell: 33 e6 85 a4 01 7f 83 ad
                if len(data) >= 8 and data[:8].hex() == "33e685a4017f83ad":
                    # This is a SELL
                    # print(f"Found Legacy SELL in {sig}")
                    
                    # Identify Mint Account (Index 2 in accounts list for Sell?)
                    # Accounts: [Global, Fee, Mint, BC, ...]
                    # Index 2 in the instruction accounts array
                    ix_accs = ix["accounts"]
                    if len(ix_accs) > 2:
                        mint_idx = ix_accs[2]
                        mint = get_acc(mint_idx)
                        
                        # Check mint owner
                        owner = get_account_owner(mint)
                        # print(f"  Mint: {mint}, Owner: {owner}")
                        
                        if owner == TOKEN_2022_PROGRAM:
                            print(f"\n🔥🔥FOUND TOKEN-2022 SELL!🔥🔥")
                            print(f"Signature: {sig}")
                            print(f"Mint: {mint}")
                            print(f"Instruction Data (hex): {data.hex()}")
                            print("Accounts:")
                            for i, acc_idx in enumerate(ix_accs):
                                print(f"  {i}: {get_acc(acc_idx)}")
                            
                            found_2022_sell = True
                            return # Stop after finding one
                        # else:
                            # print(f"  Legacy Token Sell.")

    if not found_2022_sell:
        print("No Token-2022 Sell transactions found in recent history. Trying deeper...")
        # Recursion or loop could happen here, but for now just exit.

if __name__ == "__main__":
    analyze()
