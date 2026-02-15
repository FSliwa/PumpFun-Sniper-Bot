# 🧪 BOT W TRYBIE TESTOWYM

## Status: AKTYWNY od 29.01.2026 17:26

### Parametry testowe:
```
BET_SIZE_SOL=0.003        (~$1 per trade @ $300/SOL)
MAX_DAILY_SPEND=1.0 SOL   (max ~$300/dzień)
TP=80%, SL=12%, Timeout=3min
```

### Cel testu:
- Czas trwania: **2 godziny** (do ~19:26)
- Cel: Zmierzyć zwrot z małych transakcji
- Trailing/SL fix: ✅ Aktywny

---

## Po zakończeniu testu (po 2h):

### Uruchom:
```bash
cd ~/pump-fun-sniper-bot
./restore_normal_config.sh
```

### Analiza wyników:
```bash
# Sprawdź trades z ostatnich 2h
sqlite3 data/trades.db "
SELECT 
  COUNT(*) as total_trades,
  SUM(CASE WHEN status=ClosedProfit THEN 1 ELSE 0 END) as wins,
  SUM(CASE WHEN status=ClosedLoss THEN 1 ELSE 0 END) as losses,
  SUM(CASE WHEN status=ClosedTimeout THEN 1 ELSE 0 END) as timeouts,
  ROUND(SUM(realized_pnl_sol), 4) as total_pnl_sol,
  ROUND(AVG(realized_pnl_sol), 6) as avg_pnl_per_trade
FROM trades 
WHERE entry_time > datetime(now, -2 hours)
"
```

---

## Normalne ustawienia (backup):
```
BET_SIZE_SOL=0.03
MAX_DAILY_SPEND_SOL=5
```

**Backup file:** .env.original

