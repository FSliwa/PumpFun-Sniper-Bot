import requests
import json
import sys

# Try to use a faster RPC if possible, otherwise stick to Helius
RPC_URL = "https://mainnet.helius-rpc.com/?api-key=b2b706d5-be9b-41da-8864-9bc6cd951457"
WALLET = "EPYLABZ6tzzEab8USYaQatvfYqW3LWAe5zkZhUgNHQdb"

TOKEN_PROGRAM_ID = "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA"
TOKEN_2022_PROGRAM_ID = "TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb"

def get_token_accounts(program_id):
    headers = {"Content-Type": "application/json"}
    payload = {
        "jsonrpc": "2.0",
        "id": 1,
        "method": "getTokenAccountsByOwner",
        "params": [
            WALLET,
            {"programId": program_id},
            {"encoding": "jsonParsed"}
        ]
    }
    
    try:
        response = requests.post(RPC_URL, headers=headers, json=payload, timeout=10)
        if response.status_code != 200:
            print(f"Error fetching data: {response.status_code} - {response.text}", file=sys.stderr)
            return []
            
        data = response.json()
        if 'error' in data:
            print(f"RPC Error: {data['error']}", file=sys.stderr)
            return []
            
        if 'result' not in data or 'value' not in data['result']:
            return []
            
        accounts = []
        for item in data['result']['value']:
            info = item['account']['data']['parsed']['info']
            mint = info['mint']
            amount = info['tokenAmount']['uiAmount']
            decimals = info['tokenAmount']['decimals']
            
            if amount is not None and amount > 0:
                accounts.append({
                    "mint": mint,
                    "amount": amount,
                    "decimals": decimals
                })
                
        return accounts
    except Exception as e:
        print(f"Exception fetching tokens: {e}", file=sys.stderr)
        return []

def main():
    print(f"Checking wallet: {WALLET}")
    print("-" * 80)
    print(f"{'MINT ADDRESS':<45} | {'AMOUNT':<15} | {'TYPE'}")
    print("-" * 80)
    
    # SPL Tokens
    spl_tokens = get_token_accounts(TOKEN_PROGRAM_ID)
    for token in spl_tokens:
        print(f"{token['mint']:<45} | {token['amount']:<15} | SPL")
        
    # Token-2022
    token_2022 = get_token_accounts(TOKEN_2022_PROGRAM_ID)
    for token in token_2022:
        print(f"{token['mint']:<45} | {token['amount']:<15} | Token-2022")
        
    total = len(spl_tokens) + len(token_2022)
    print("-" * 80)
    print(f"Total non-zero positions: {total}")

if __name__ == "__main__":
    main()
