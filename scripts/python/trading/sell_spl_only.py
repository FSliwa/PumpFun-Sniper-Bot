#!/usr/bin/env python3
"""
Sell SPL Tokens via Pump.fun
Only SPL tokens - Token-2022 are skipped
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
SPL_TOKEN_PROGRAM = "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA"
SYSTEM_PROGRAM = "11111111111111111111111111111111"
ASSOC_TOKEN_PROGRAM = "ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL"
GLOBAL_ACCOUNT = "4wTV1YmiEkRvAtNtsSGPtUrqRYQMe5SKy2uB4Jjaxnjf"
FEE_RECIPIENT = "CebN5WGQ4jvEPvsVU4EoHEpgzq1VV7AbicfhtW4xC9iM"
EVENT_AUTHORITY = "Ce6TQqeHC9p8KetsN6JsjHK7UTZk7nasjjnr7XxXp9F1"
FEE_PROGRAM = "pfeeUxB6jkeY1Hxd7CsFCAjcbHA9rWtchMGdZ6VojVZ"

PRIVATE_KEY = "2uzzoD5X41gdoRaUoE9RMSYZGpQzAa8qWkHDWKqoGY4he421L8WRd1aeRJ4gXCMxWQ8YxKg5YwMsq8W83Ypgb32M"
PRIORITY_FEE = 100000


def load_keypair():
    from solders.keypair import Keypair
    secret = base58.b58decode(PRIVATE_KEY)
    return Keypair.from_bytes(secret)


def find_pda(seeds: list, program_id: bytes) -> bytes:
    from solders.pubkey import Pubkey
    program = Pubkey.from_bytes(program_id)
    for bump in range(255, -1, -1):
        try:
            seed_list = seeds + [bytes([bump])]
            pda = Pubkey.create_program_address(seed_list, program)
            return bytes(pda)
        except:
            continue
    raise ValueError("Could not find PDA")


def derive_bonding_curve(mint: bytes) -> bytes:
    program = base58.b58decode(PUMP_FUN_PROGRAM)
    return find_pda([b"bonding-curve", mint], program)


def derive_ata(owner: bytes, mint: bytes) -> bytes:
    """Derive ATA for SPL Token (not Token-2022)"""
    program = base58.b58decode(ASSOC_TOKEN_PROGRAM)
    token_prog = base58.b58decode(SPL_TOKEN_PROGRAM)
    return find_pda([owner, token_prog, mint], program)


def derive_creator_vault(creator: bytes) -> bytes:
    program = base58.b58decode(PUMP_FUN_PROGRAM)
    return find_pda([b"creator-vault", creator], program)


def derive_global_volume_acc() -> bytes:
    program = base58.b58decode(PUMP_FUN_PROGRAM)
    return find_pda([b"global_volume_accumulator"], program)


def derive_user_volume_acc(user: bytes) -> bytes:
    program = base58.b58decode(PUMP_FUN_PROGRAM)
    return find_pda([b"user_volume_accumulator", user], program)


def derive_fee_config() -> bytes:
    program = base58.b58decode(FEE_PROGRAM)
    config_bytes = bytes([1, 86, 224, 246, 147, 102, 90, 207, 68, 219, 21, 104, 191, 23, 91, 170, 81, 137, 203, 151, 245, 210, 255, 59, 101, 93, 43, 182, 253, 109, 24, 176])
    return find_pda([b"fee_config", config_bytes], program)


async def rpc_call(session, method, params):
    payload = {"jsonrpc": "2.0", "id": 1, "method": method, "params": params}
    async with session.post(RPC_URL, json=payload) as resp:
        return await resp.json()


async def get_spl_positions(session, wallet):
    """Get only SPL Token positions (not Token-2022)"""
    result = await rpc_call(session, "getTokenAccountsByOwner", [
        wallet,
        {"programId": SPL_TOKEN_PROGRAM},
        {"encoding": "jsonParsed"}
    ])
    
    positions = []
    for acc in result.get("result", {}).get("value", []):
        info = acc.get("account", {}).get("data", {}).get("parsed", {}).get("info", {})
        mint = info.get("mint", "")
        amount = int(info.get("tokenAmount", {}).get("amount", "0"))
        decimals = info.get("tokenAmount", {}).get("decimals", 0)
        
        if amount > 0:
            positions.append({
                "mint": mint,
                "amount": amount,
                "decimals": decimals
            })
    
    return positions


async def get_bonding_curve_data(session, bc_address):
    import base64
    result = await rpc_call(session, "getAccountInfo", [bc_address, {"encoding": "base64"}])
    account = result.get("result", {}).get("value")
    if not account:
        return None
    
    data = base64.b64decode(account["data"][0])
    if len(data) < 81:
        return None
    
    virtual_token = struct.unpack("<Q", data[8:16])[0]
    virtual_sol = struct.unpack("<Q", data[16:24])[0]
    complete = data[48] != 0
    creator = base58.b58encode(data[49:81]).decode()
    
    return {
        "virtual_token": virtual_token,
        "virtual_sol": virtual_sol,
        "complete": complete,
        "creator": creator
    }


def calc_sol_output(token_amount, virtual_sol, virtual_token):
    k = virtual_sol * virtual_token
    new_token = virtual_token + token_amount
    new_sol = k // new_token
    sol_out = virtual_sol - new_sol
    return sol_out * 99 // 100  # 1% fee


async def build_sell_tx(session, keypair, mint, amount, bc_data):
    from solders.pubkey import Pubkey
    from solders.instruction import Instruction, AccountMeta
    from solders.message import Message
    from solders.transaction import Transaction
    from solders.hash import Hash
    from solders.compute_budget import set_compute_unit_price, set_compute_unit_limit
    import base64
    
    payer = keypair.pubkey()
    mint_bytes = base58.b58decode(mint)
    mint_pubkey = Pubkey.from_bytes(mint_bytes)
    
    bc_bytes = derive_bonding_curve(mint_bytes)
    bc_pubkey = Pubkey.from_bytes(bc_bytes)
    
    # Use SPL Token program for all derivations
    spl_prog = Pubkey.from_bytes(base58.b58decode(SPL_TOKEN_PROGRAM))
    
    user_ata = Pubkey.from_bytes(derive_ata(bytes(payer), mint_bytes))
    bc_ata = Pubkey.from_bytes(derive_ata(bc_bytes, mint_bytes))
    
    creator_bytes = base58.b58decode(bc_data["creator"])
    creator_vault = Pubkey.from_bytes(derive_creator_vault(creator_bytes))
    
    global_vol = Pubkey.from_bytes(derive_global_volume_acc())
    user_vol = Pubkey.from_bytes(derive_user_volume_acc(bytes(payer)))
    fee_config = Pubkey.from_bytes(derive_fee_config())
    
    program_id = Pubkey.from_bytes(base58.b58decode(PUMP_FUN_PROGRAM))
    global_acc = Pubkey.from_bytes(base58.b58decode(GLOBAL_ACCOUNT))
    fee_recipient = Pubkey.from_bytes(base58.b58decode(FEE_RECIPIENT))
    event_auth = Pubkey.from_bytes(base58.b58decode(EVENT_AUTHORITY))
    system_prog = Pubkey.from_bytes(base58.b58decode(SYSTEM_PROGRAM))
    fee_prog = Pubkey.from_bytes(base58.b58decode(FEE_PROGRAM))
    
    # Sell instruction data
    data = bytes([0x33, 0xe6, 0x85, 0xa4, 0x01, 0x7f, 0x83, 0xad])
    data += struct.pack("<Q", amount)
    data += struct.pack("<Q", 0)  # min_sol_out = 0
    
    accounts = [
        AccountMeta(global_acc, is_signer=False, is_writable=False),
        AccountMeta(fee_recipient, is_signer=False, is_writable=True),
        AccountMeta(mint_pubkey, is_signer=False, is_writable=False),
        AccountMeta(bc_pubkey, is_signer=False, is_writable=True),
        AccountMeta(bc_ata, is_signer=False, is_writable=True),
        AccountMeta(user_ata, is_signer=False, is_writable=True),
        AccountMeta(payer, is_signer=True, is_writable=True),
        AccountMeta(system_prog, is_signer=False, is_writable=False),
        AccountMeta(spl_prog, is_signer=False, is_writable=False),  # SPL Token!
        AccountMeta(creator_vault, is_signer=False, is_writable=True),
        AccountMeta(event_auth, is_signer=False, is_writable=False),
        AccountMeta(program_id, is_signer=False, is_writable=False),
        AccountMeta(global_vol, is_signer=False, is_writable=True),
        AccountMeta(user_vol, is_signer=False, is_writable=True),
        AccountMeta(fee_config, is_signer=False, is_writable=False),
        AccountMeta(fee_prog, is_signer=False, is_writable=False),
    ]
    
    sell_ix = Instruction(program_id, data, accounts)
    priority_ix = set_compute_unit_price(PRIORITY_FEE)
    compute_ix = set_compute_unit_limit(200_000)
    
    result = await rpc_call(session, "getLatestBlockhash", [{"commitment": "finalized"}])
    blockhash_str = result.get("result", {}).get("value", {}).get("blockhash")
    blockhash = Hash.from_string(blockhash_str)
    
    msg = Message.new_with_blockhash([priority_ix, compute_ix, sell_ix], payer, blockhash)
    tx = Transaction.new_unsigned(msg)
    tx.sign([keypair], blockhash)
    
    tx_b64 = base64.b64encode(bytes(tx)).decode()
    
    result = await rpc_call(session, "sendTransaction", [
        tx_b64, {"encoding": "base64", "skipPreflight": True}
    ])
    
    return result.get("result")


async def sell_position(session, keypair, pos):
    mint = pos["mint"]
    amount = pos["amount"]
    decimals = pos["decimals"]
    
    print(f"\n📤 Selling {mint}")
    print(f"   Amount: {amount / (10**decimals):,.0f} tokens")
    
    # Get bonding curve
    bc_bytes = derive_bonding_curve(base58.b58decode(mint))
    bc_address = base58.b58encode(bc_bytes).decode()
    
    bc_data = await get_bonding_curve_data(session, bc_address)
    if not bc_data:
        print(f"   ⚠️ No bonding curve")
        return (False, 0)
    
    if bc_data["complete"]:
        print(f"   ⚠️ Graduated to Raydium")
        return (False, 0)
    
    expected_sol = calc_sol_output(amount, bc_data["virtual_sol"], bc_data["virtual_token"])
    print(f"   Expected: ~{expected_sol / 1e9:.6f} SOL")
    
    signature = await build_sell_tx(session, keypair, mint, amount, bc_data)
    if signature:
        print(f"   ✅ TX: {signature}")
        return (True, expected_sol)
    
    return (False, 0)


async def main():
    print("=" * 60)
    print("🔥 SELL SPL TOKENS via PUMP.FUN")
    print("   (Token-2022 skipped - not supported)")
    print("=" * 60)
    
    keypair = load_keypair()
    wallet = str(keypair.pubkey())
    print(f"\n👛 Wallet: {wallet}")
    
    async with aiohttp.ClientSession() as session:
        # Balance
        result = await rpc_call(session, "getBalance", [wallet])
        sol = result.get("result", {}).get("value", 0) / 1e9
        print(f"💰 SOL Balance: {sol:.6f} SOL")
        
        if sol < 0.001:
            print("❌ Insufficient SOL!")
            return
        
        # Get SPL positions only
        print("\n🔍 Scanning SPL tokens...")
        positions = await get_spl_positions(session, wallet)
        
        if not positions:
            print("✅ No SPL token positions!")
            return
        
        print(f"\n📊 Found {len(positions)} SPL positions:\n")
        for p in positions:
            print(f"  • {p['mint'][:24]}...")
            print(f"    Amount: {p['amount'] / (10**p['decimals']):,.0f} tokens")
        
        print("\n" + "=" * 60)
        print("🚀 Selling via Pump.fun...")
        print("=" * 60)
        
        success = 0
        failed = 0
        total_sol = 0
        
        for pos in positions:
            try:
                ok, sol = await sell_position(session, keypair, pos)
                if ok:
                    success += 1
                    total_sol += sol
                else:
                    failed += 1
                await asyncio.sleep(0.5)
            except Exception as e:
                print(f"   ❌ Error: {e}")
                failed += 1
        
        print("\n" + "=" * 60)
        print(f"📊 DONE: {success} sold, {failed} failed")
        print(f"💰 Expected recovered: ~{total_sol / 1e9:.6f} SOL")
        print("=" * 60)
        
        # Check final balance after delay
        await asyncio.sleep(3)
        result = await rpc_call(session, "getBalance", [wallet])
        final_sol = result.get("result", {}).get("value", 0) / 1e9
        print(f"\n💰 Final SOL Balance: {final_sol:.6f} SOL")


if __name__ == "__main__":
    asyncio.run(main())
