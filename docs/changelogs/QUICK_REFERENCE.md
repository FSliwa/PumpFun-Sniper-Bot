# 🚀 Pump.fun Sniper Bot - Quick Reference

## ✅ Zaimplementowane Optymalizacje

### 📊 Scoring Weights
```
Social:   40% (było 25%) ⭐⭐⭐⭐⭐
Filter:   25% (było 30%)
Creator:  20% (było 25%)
Velocity: 15% (było 20%)
```

### 🎯 Entry Rules
```
> 10 SOL:  HARD SKIP
> 5 SOL:   LATE SKIP  ✅ (było 70% bet)
3-5 SOL:   MODERATE 30%
1-3 SOL:   GOOD 60%
< 1 SOL:   EARLY 100% ⭐
```

### 👤 Creator Priority
```
< 30% win rate → SKIP ✅
30-70% → ACCEPTABLE
> 70% → HIGH PRIORITY
```

### 💰 Risk Limits
```
MIN_TRANSACTIONS:     25 (było 5)
MIN_LIQUIDITY_SOL:    5 (było 1)
DAILY_LOSS_LIMIT:     25% (było 100%)
POSITION_TIMEOUT:     5 min (było 10)
```

### 🎯 Exit Strategy
```
TAKE_PROFIT:          50% (było 100%)
TRAILING_ACTIVATION:  30% (było 8%)
TRAILING_OFFSET:      18% (było 10%)
STAGNATION_TIMEOUT:   45s (było 60s)
```

### 💸 Fees
```
JITO_TIP:        20k (było 50k) -60%
PRIORITY_FEE:    20k (było 50k) -60%
```

## 📈 Expected Results

| Metric | Before | After |
|--------|--------|-------|
| Win Rate | 44% | **65-70%** |
| Timeout Rate | 95% | **30-40%** |
| Fee Cost | 0.0025 SOL | **0.001 SOL** |

## 🔍 Verification Commands

```bash
# Check creator skip
journalctl -u pump-sniper | grep "SKIP BAD CREATOR"

# Check late skip
journalctl -u pump-sniper | grep "LATE SKIP"

# Check entry multipliers
journalctl -u pump-sniper | grep -E "EARLY|GOOD|MODERATE"

# Check balance
journalctl -u pump-sniper | grep "Balance fetched"

# Real-time monitoring
journalctl -u pump-sniper -f
```

## ⚠️ Known Issues

1. **Low Balance**: 0.1376 SOL → Need 0.5+ SOL to trade
2. **Email**: Requires verified Resend domain

## 🔄 Status

- ✅ Compiled successfully
- ✅ Running (active)
- ✅ Detecting tokens
- ✅ Applying new filters
- ⚠️ Low balance (add funds to trade)
