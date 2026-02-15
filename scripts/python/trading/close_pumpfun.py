#!/usr/bin/env python3
"""
Close All Positions via Pump.fun Bonding Curve
Sells tokens directly on Pump.fun - NOT via Jupiter
"""

import asyncio
import aiohttp
import base58
import struct
import sys
from typing import Optional, Tuple

# Configuration
RPC_URL = "https://mainnet.helius-rpc.com/?api-key=b2b706d5-be9b-41da-8864-9bc6cd951457"
PUMP_FUN_PROGRAM = "6EF8rrecthR5Dkzon8Nwu78hRvfCKubJ14M5uBEwF6P"
FEE_PROGRAM = "pfeeUxB6jkeY1Hxd7CsFCAjcbHA9rWtchMGdZ6VojVZ"
SPL_TOKEN_PROGRAM = "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA"
TOKEN_2022_PROGRAM = "TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb"
SYSTEM_PROGRAM = "11111111111111111111111111111111"
ASSOC_TOKEN_PROGRAM = "ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL"
GLOBAL_ACCOUNT = "4wTV1YmiEkRvAtNtsSGPtUrqRYQMe5SKy2uB4Jjaxnjf"
FEE_RECIPIENT = "CebN5WGQ4jvEPvsVU4EoHEpgzq1VV7AbicfhtW4xC9iM"
EVENT_AUTHORITY = "Ce6TQqeHC9p8KetsN6JsjHK7UTZk7nasjjnr7XxXp9F1"
SOL_MINT = "So11111111111111111111111111111111111111112"

PRIVATE_KEY = "2uzzoD5X41gdoRaUoE9RMSYZGpQzAa8qWkHDWKqoGY4he421L8WRd1aeRJ4gXCMxWQ8YxKg5YwMsq8W83Ypgb32M"
PRIORITY_FEE = 100000  # lamports


def load_keypair():
    """Load keypair from private key"""
    try:
        from solders.keypair import Keypair
        secret = base58.b58decode(PRIVATE_KEY)
        return Keypair.from_bytes(secret)
    except ImportError:
        print("❌ Install: pip3 install solders base58 aiohttp")
        sys.exit(1)


def find_pda(seeds: list, program_id: bytes) -> bytes:
    """Find program derived address"""
    from solders.pubkey import Pubkey
    program = Pubkey.from_bytes(program_id)
    
    # Try bump seeds from 255 down
    for bump in range(255, -1, -1):
        try:
            seed_list = seeds + [bytes([bump])]
            pda = Pubkey.create_program_address(seed_list, program)
            return bytes(pda)
        except:
            continue
    raise ValueError("Could not find PDA")


def derive_bonding_curve(mint: bytes) -> bytes:
    """Derive bonding curve PDA for a mint"""
    program = base58.b58decode(PUMP_FUN_PROGRAM)
    return find_pda([b"bonding-curve", mint], program)


def derive_ata(owner: bytes, mint: bytes, token_program: bytes) -> bytes:
    """Derive associated token account"""
    program = base58.b58decode(ASSOC_TOKEN_PROGRAM)
    return find_pda([owner, token_program, mint], program)


def derive_creator_vault(creator: bytes) -> bytes:
    """Derive creator vault PDA"""
    program = base58.b58decode(PUMP_FUN_PROGRAM)
    return find_pda([b"creator-vault", creator], program)


def derive_global_volume_acc() -> bytes:
    """Derive global volume accumulator PDA"""
    program = base58.b58decode(PUMP_FUN_PROGRAM)
    return find_pda([b"global_volume_accumulator"], program)


def derive_user_volume_acc(user: bytes) -> bytes:
    """Derive user volume accumulator PDA"""
    program = base58.b58decode(PUMP_FUN_PROGRAM)
    return find_pda([b"user_volume_accumulator", user], program)


def derive_fee_config() -> bytes:
    """Derive fee config PDA"""
    program = base58.b58decode(FEE_PROGRAM)
    config_bytes = bytes([1, 86, 224, 246, 147, 102, 90, 207, 68, 219, 21, 104, 191, 23, 91, 170, 81, 137, 203, 151, 245, 210, 255, 59, 101, 93, 43, 182, 253, 109, 24, 176])
    return find_pda([b"fee_config", config_bytes], program)


async def rpc_call(session: aiohttp.ClientSession, method: str, params: list) -> dict:
    """Make RPC call"""
    payload = {"jsonrpc": "2.0", "id": 1, "method": method, "params": params}
    async with session.post(RPC_URL, json=payload) as resp:
        return await resp.json()


async def get_token_accounts(session: aiohttp.ClientSession, wallet: str) -> list:
    """Get all token accounts with balances"""
    accounts = []
    
    for program in [SPL_TOKEN_PROGRAM, TOKEN_2022_PROGRAM]:
        result = await rpc_call(session, "getTokenAccountsByOwner", [
            wallet,
            {"programId": program},
            {"encoding": "jsonParsed"}
        ])
        accs = result.get("result", {}).get("value", [])
        for acc in accs:
            info = acc.get("account", {}).get("data", {}).get("parsed", {}).get("info", {})
            mint = info.get("mint", "")
            amount = int(info.get("tokenAmount", {}).get("amount", "0"))
            decimals = info.get("tokenAmount", {}).get("decimals", 0)
            if amount > 0 and mint != SOL_MINT:
                accounts.append({
                    "mint": mint,
                    "amount": amount,
                    "decimals": decimals,
                    "token_program": program,
                    "ata": acc.get("pubkey", "")
                })
    
    return accounts


async def get_bonding_curve_data(session: aiohttp.ClientSession, bc_address: str) -> Optional[dict]:
    """Fetch bonding curve data"""
    result = await rpc_call(session, "getAccountInfo", [
        bc_address,
        {"encoding": "base64"}
    ])
    
    account = result.get("result", {}).get("value")
    if not account:
        return None
    
    import base64
    data = base64.b64decode(account["data"][0])
    
    if len(data) < 81:
        return None
    
    # Layout: discriminator(8) + virtual_token(8) + virtual_sol(8) + real_token(8) + real_sol(8) + total_supply(8) + complete(1) + creator(32)
    virtual_token = struct.unpack("<Q", data[8:16])[0]
    virtual_sol = struct.unpack("<Q", data[16:24])[0]
    real_token = struct.unpack("<Q", data[24:32])[0]
    real_sol = struct.unpack("<Q", data[32:40])[0]
    complete = data[48] != 0
    creator = base58.b58encode(data[49:81]).decode()
    
    return {
        "virtual_token": virtual_token,
        "virtual_sol": virtual_sol,
        "real_token": real_token,
        "real_sol": real_sol,
        "complete": complete,
        "creator": creator
    }


def calculate_sell_sol_output(token_amount: int, virtual_sol: int, virtual_token: int) -> int:
    """Calculate SOL output from selling tokens (bonding curve math)"""
    # AMM formula: k = virtual_sol * virtual_token
    # After sell: new_token = virtual_token + token_amount
    # new_sol = k / new_token
    # sol_out = virtual_sol - new_sol
    k = virtual_sol * virtual_token
    new_token = virtual_token + token_amount
    new_sol = k // new_token
    sol_out = virtual_sol - new_sol
    # Apply 1% fee
    sol_out_after_fee = sol_out * 99 // 100
    return sol_out_after_fee


async def build_and_send_sell_tx(
    session: aiohttp.ClientSession,
    keypair,
    mint: str,
    token_amount: int,
    bc_data: dict,
    token_program: str
) -> Optional[str]:
    """Build and send sell transaction"""
    from solders.keypair import Keypair
    from solders.pubkey import Pubkey
    from solders.instruction import Instruction, AccountMeta
    from solders.message import MessageV0
    from solders.transaction import VersionedTransaction
    from solders.hash import Hash
    from solders.compute_budget import set_compute_unit_price, set_compute_unit_limit
    import base64
    
    payer = keypair.pubkey()
    mint_bytes = base58.b58decode(mint)
    mint_pubkey = Pubkey.from_bytes(mint_bytes)
    
    # Derive addresses
    bc_bytes = derive_bonding_curve(mint_bytes)
    bc_pubkey = Pubkey.from_bytes(bc_bytes)
    
    token_prog_bytes = base58.b58decode(token_program)
    token_prog_pubkey = Pubkey.from_bytes(token_prog_bytes)
    
    user_ata_bytes = derive_ata(bytes(payer), mint_bytes, token_prog_bytes)
    user_ata = Pubkey.from_bytes(user_ata_bytes)
    
    bc_ata_bytes = derive_ata(bc_bytes, mint_bytes, token_prog_bytes)
    bc_ata = Pubkey.from_bytes(bc_ata_bytes)
    
    creator_bytes = base58.b58decode(bc_data["creator"])
    creator_vault_bytes = derive_creator_vault(creator_bytes)
    creator_vault = Pubkey.from_bytes(creator_vault_bytes)
    
    global_vol_bytes = derive_global_volume_acc()
    global_vol = Pubkey.from_bytes(global_vol_bytes)
    
    user_vol_bytes = derive_user_volume_acc(bytes(payer))
    user_vol = Pubkey.from_bytes(user_vol_bytes)
    
    fee_config_bytes = derive_fee_config()
    fee_config = Pubkey.from_bytes(fee_config_bytes)
    
    # Fixed addresses
    program_id = Pubkey.from_bytes(base58.b58decode(PUMP_FUN_PROGRAM))
    global_acc = Pubkey.from_bytes(base58.b58decode(GLOBAL_ACCOUNT))
    fee_recipient = Pubkey.from_bytes(base58.b58decode(FEE_RECIPIENT))
    event_auth = Pubkey.from_bytes(base58.b58decode(EVENT_AUTHORITY))
    system_prog = Pubkey.from_bytes(base58.b58decode(SYSTEM_PROGRAM))
    fee_prog = Pubkey.from_bytes(base58.b58decode(FEE_PROGRAM))
    
    # Sell instruction data: discriminator + token_amount + min_sol_out
    # Discriminator: 0x33e685a4017f83ad
    data = bytes([0x33, 0xe6, 0x85, 0xa4, 0x01, 0x7f, 0x83, 0xad])
    data += struct.pack("<Q", token_amount)  # token amount
    data += struct.pack("<Q", 0)  # min sol out (0 = any)
    
    # Build sell instruction
    accounts = [
        AccountMeta(global_acc, is_signer=False, is_writable=False),    # 0. Global
        AccountMeta(fee_recipient, is_signer=False, is_writable=True),  # 1. Fee recipient
        AccountMeta(mint_pubkey, is_signer=False, is_writable=False),   # 2. Mint
        AccountMeta(bc_pubkey, is_signer=False, is_writable=True),      # 3. Bonding curve
        AccountMeta(bc_ata, is_signer=False, is_writable=True),         # 4. BC ATA
        AccountMeta(user_ata, is_signer=False, is_writable=True),       # 5. User ATA
        AccountMeta(payer, is_signer=True, is_writable=True),           # 6. User (signer)
        AccountMeta(system_prog, is_signer=False, is_writable=False),   # 7. System program
        AccountMeta(token_prog_pubkey, is_signer=False, is_writable=False),  # 8. Token program
        AccountMeta(creator_vault, is_signer=False, is_writable=True),  # 9. Creator vault
        AccountMeta(event_auth, is_signer=False, is_writable=False),    # 10. Event authority
        AccountMeta(program_id, is_signer=False, is_writable=False),    # 11. Program
        AccountMeta(global_vol, is_signer=False, is_writable=True),     # 12. Global volume acc
        AccountMeta(user_vol, is_signer=False, is_writable=True),       # 13. User volume acc
        AccountMeta(fee_config, is_signer=False, is_writable=False),    # 14. Fee config
        AccountMeta(fee_prog, is_signer=False, is_writable=False),      # 15. Fee program
    ]
    
    sell_ix = Instruction(program_id, data, accounts)
    
    # Priority fee instructions
    priority_ix = set_compute_unit_price(PRIORITY_FEE)
    compute_ix = set_compute_unit_limit(200_000)
    
    # Get recent blockhash
    result = await rpc_call(session, "getLatestBlockhash", [{"commitment": "finalized"}])
    blockhash_str = result.get("result", {}).get("value", {}).get("blockhash")
    if not blockhash_str:
        print("  ❌ Could not get blockhash")
        return None
    blockhash = Hash.from_string(blockhash_str)
    
    # Build legacy transaction (pump.fun doesn't use versioned)
    from solders.message import Message
    from solders.transaction import Transaction
    
    msg = Message.new_with_blockhash(
        [priority_ix, compute_ix, sell_ix],
        payer,
        blockhash
    )
    
    tx = Transaction.new_unsigned(msg)
    tx.sign([keypair], blockhash)
    
    # Serialize and send
    tx_bytes = bytes(tx)
    tx_b64 = base64.b64encode(tx_bytes).decode()
    
    result = await rpc_call(session, "sendTransaction", [
        tx_b64,
        {"encoding": "base64", "skipPreflight": True, "maxRetries": 3}
    ])
    
    if "result" in result:
        return result["result"]
    else:
        error = result.get("error", {})
        print(f"  ❌ TX Error: {error.get('message', error)}")
        return None


async def sell_position(session: aiohttp.ClientSession, keypair, pos: dict) -> Tuple[bool, int]:
    """Sell a single position via Pump.fun. Returns (success, sol_lamports)"""
    mint = pos["mint"]
    amount = pos["amount"]
    decimals = pos["decimals"]
    token_program = pos["token_program"]
    
    print(f"\n📤 Selling {mint[:16]}...")
    print(f"   Amount: {amount / (10**decimals):,.0f} tokens")
    
    # Derive bonding curve
    mint_bytes = base58.b58decode(mint)
    bc_bytes = derive_bonding_curve(mint_bytes)
    bc_address = base58.b58encode(bc_bytes).decode()
    
    # Get bonding curve data
    bc_data = await get_bonding_curve_data(session, bc_address)
    if not bc_data:
        print(f"   ⚠️ No bonding curve (not Pump.fun token)")
        return (False, 0)
    
    if bc_data["complete"]:
        print(f"   ⚠️ Token graduated to Raydium - can't sell on Pump.fun")
        return (False, 0)
    
    # Calculate expected output
    expected_sol = calculate_sell_sol_output(
        amount, bc_data["virtual_sol"], bc_data["virtual_token"]
    )
    print(f"   Expected: ~{expected_sol / 1e9:.6f} SOL")
    
    if expected_sol < 1000:  # Less than 0.000001 SOL
        print(f"   ⚠️ Value too low, skipping")
        return (False, 0)
    
    # Build and send transaction
    signature = await build_and_send_sell_tx(
        session, keypair, mint, amount, bc_data, token_program
    )
    
    if signature:
        print(f"   ✅ TX: {signature}")
        return (True, expected_sol)
    
    return (False, 0)


async def main():
    print("=" * 60)
    print("🔥 CLOSE ALL POSITIONS via PUMP.FUN")
    print("=" * 60)
    
    dry_run = "--dry-run" in sys.argv
    if dry_run:
        print("🔍 DRY RUN MODE")
    
    keypair = load_keypair()
    wallet = str(keypair.pubkey())
    print(f"\n👛 Wallet: {wallet}")
    
    async with aiohttp.ClientSession() as session:
        # Get SOL balance
        result = await rpc_call(session, "getBalance", [wallet])
        sol_balance = result.get("result", {}).get("value", 0) / 1e9
        print(f"💰 SOL Balance: {sol_balance:.6f} SOL")
        
        if sol_balance < 0.001:
            print("❌ Insufficient SOL for fees!")
            return
        
        # Get token accounts
        print("\n🔍 Scanning tokens...")
        positions = await get_token_accounts(session, wallet)
        
        if not positions:
            print("✅ No token positions!")
            return
        
        print(f"\n📊 Found {len(positions)} positions:")
        for p in positions:
            program_label = "SPL" if "TokenkegQ" in p["token_program"] else "2022"
            print(f"  • {p['mint'][:16]}... = {p['amount'] / (10**p['decimals']):,.0f} [{program_label}]")
        
        if dry_run:
            print("\n🔍 Dry run complete.")
            return
        
        print("\n" + "=" * 60)
        print("🚀 Selling via Pump.fun bonding curve...")
        print("=" * 60)
        
        success = 0
        failed = 0
        total_sol = 0
        
        for pos in positions:
            try:
                result, sol = await sell_position(session, keypair, pos)
                if result:
                    success += 1
                    total_sol += sol
                else:
                    failed += 1
                await asyncio.sleep(0.3)
            except Exception as e:
                print(f"  ❌ Error: {e}")
                failed += 1
        
        print("\n" + "=" * 60)
        print(f"📊 DONE: {success} sold, {failed} failed")
        print(f"💰 Recovered: ~{total_sol / 1e9:.6f} SOL")
        print("=" * 60)


if __name__ == "__main__":
    asyncio.run(main())
