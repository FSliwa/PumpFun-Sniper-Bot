# 🚀 Quick Deploy Guide - 2026 Optimizations

## STATUS: ✅ Code Ready, ⏳ Compilation Pending

---

## 📝 MANUAL DEPLOYMENT STEPS

### 1. Pliki już zsynchronizowane ✅
Wszystkie zmodyfikowane pliki są już na serwerze:
- `config/.env` ✅
- `src/monitor.rs` ✅
- `src/trader.rs` ✅
- `src/strategy.rs` ✅
- `src/jito.rs` ✅

### 2. Kompilacja na serwerze (MANUAL)

SSH do serwera i wykonaj:

```bash
ssh titan-public

cd ~/pump-fun-sniper-bot
source ~/.cargo/env

# Clean build (usuń stare artifacts)
cargo clean

# Kompilacja release (może zająć 2-3 minuty)
time cargo build --release
```

**Expected output:**
```
   Compiling solana-sdk v1.18.26
   Compiling pump-sniper v0.1.0
   ...
   Finished `release` profile [optimized] target(s) in 2m 30s
```

### 3. Weryfikacja binary

```bash
ls -lh ~/pump-fun-sniper-bot/target/release/pump-sniper
# Expected: ~50-80 MB executable

file ~/pump-fun-sniper-bot/target/release/pump-sniper
# Expected: ELF 64-bit LSB executable
```

### 4. Restart bota

```bash
sudo systemctl restart pump-sniper
```

### 5. Weryfikacja nowych reguł

```bash
# Check logs for new optimizations
journalctl -u pump-sniper --since "1 minute ago" -f
```

**Look for these indicators:**

✅ **Multi-Level TP:**
```
🎯 TP LEVEL 1: Selling 40% of XXX at +52.3%
🎯 TP LEVEL 2: Selling 30% of XXX at +105.7%
🚀 TP LEVEL 3: Selling 20% of XXX at +215.4%
```

✅ **Strict Entry Rules:**
```
⛔ STRICT SKIP: 4.2 SOL pumped > 3.0 SOL limit
⚠️ BORDERLINE ENTRY: 2.4 SOL pumped → using 50% bet size
⚡ GOOD ENTRY: 1.6 SOL pumped → using 80% bet size
🎯 EARLY ENTRY: 0.8 SOL pumped → using 100% bet size
```

✅ **Aggressive Stagnation:**
```
⏳ STAGNATION EXIT for XXX: no growth for 30s at +12.5%
```

### 6. Monitor Performance (24h)

```bash
# Check win rate every few hours
journalctl -u pump-sniper --since "1 hour ago" | grep -E "ClosedProfit|ClosedLoss|Timeout" | wc -l

# Check multi-level TP executions
journalctl -u pump-sniper --since "1 hour ago" | grep "TP LEVEL"

# Check strict skip count
journalctl -u pump-sniper --since "1 hour ago" | grep "STRICT SKIP" | wc -l
```

---

## 🔧 TROUBLESHOOTING

### Issue 1: Compilation fails with "rlib" error

**Symptom:**
```
error: failed to build archive from rlib... No such file or directory
```

**Fix:**
```bash
cd ~/pump-fun-sniper-bot
cargo clean
rm -rf target/
cargo build --release
```

### Issue 2: Bot crashes on startup

**Check:**
```bash
journalctl -u pump-sniper --since "5 minutes ago" | tail -50
```

**Common causes:**
- Invalid .env syntax
- Missing RPC_URL
- Database permission issue

**Fix:**
```bash
# Verify .env
cat ~/pump-fun-sniper-bot/config/.env | grep -v "^#" | grep "="

# Check database
ls -lh ~/pump-fun-sniper-bot/data/trades.db
```

### Issue 3: No trades happening

**Check filters:**
```bash
# See what's being skipped
journalctl -u pump-sniper --since "10 minutes ago" | grep "SKIP"
```

**If too many STRICT SKIPs:**
```bash
# Relax entry rule to 4 SOL temporarily
vim ~/pump-fun-sniper-bot/src/trader.rs
# Change line 910: if sol_pumped > 4.0 (was 3.0)
cargo build --release
sudo systemctl restart pump-sniper
```

**If too many filter fails:**
```bash
# Lower MIN_TRANSACTIONS temporarily
vim ~/pump-fun-sniper-bot/config/.env
# Change: MIN_TRANSACTIONS=35 (was 50)
sudo systemctl restart pump-sniper
```

---

## 📊 EXPECTED METRICS (After 24h)

### Baseline (Before):
```
Trades:        ~50-100/day
Win Rate:      44%
Timeout Rate:  95%
Daily P&L:     -0.003 SOL
```

### Target (After 2026 Optimizations):
```
Trades:        ~20-40/day (fewer but better)
Win Rate:      70-80%
Timeout Rate:  20-30%
Daily P&L:     +0.10-0.20 SOL
```

### Red Flags 🚨

If after 24h you see:

❌ **Win rate <50%:** Entry rules too loose (decrease max SOL to 2.5)
❌ **Timeout rate >50%:** Timeout too long (decrease to 1.5 min)
❌ **No TP LEVEL executions:** Thresholds too high (check if hitting +50%)
❌ **Too few trades (<10/day):** Filters too strict (lower MIN_TRANSACTIONS to 35)

---

## ✅ SUCCESS INDICATORS

After 48h, you should see:

1. **Multiple TP LEVEL executions per day** (10-20x)
2. **STRICT SKIP logs** (filtering late entries)
3. **Win rate trending 65%+**
4. **Timeout rate <40%**
5. **Daily P&L positive** (+0.05+ SOL)

---

## 🎯 NEXT STEPS (Week 2)

Once stable for 7 days:

1. **Backtest:** Run backtest.rs on last 30 days data
2. **Optimize Velocity:** Fine-tune weight (20-30% range)
3. **Add Level 4 TP:** Consider +500% @ 5% position
4. **Social API:** Integrate X API for mentions count
5. **Volume Growth:** Add velocity >10x check

---

**Deployment Status:** ⏳ Awaiting manual compilation  
**Files Status:** ✅ All synced to server  
**Expected Impact:** +300-600% improvement  
**Risk Level:** Medium (monitor first 24h closely)  

