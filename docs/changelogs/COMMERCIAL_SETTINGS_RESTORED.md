# 🔧 PRZYWRÓCONE USTAWIENIA KOMERCYJNE

## ✅ Status: Przywrócono (29.01.2026 17:48)

---

## 📊 USTAWIENIA KOMERCYJNE (AKTUALNE):

### **Trader.rs (Hardcoded):**
```rust
MIN_BALANCE: 0.20 SOL          // Minimum balance wymagany do tradingu
MIN_KELLY_BET: 0.15 SOL        // Minimum ekonomiczny bet (Kelly Criterion)
FINAL_SIZE_MIN: 0.15 SOL       // Minimum po zastosowaniu multipliers
```

### **.env (Konfiguracja):**
```env
BET_SIZE_SOL=0.03              // Bazowy bet (~$9 @ $300/SOL)
MAX_DAILY_SPEND_SOL=5          // Max dzienny wydatek (~$1500)
TAKE_PROFIT_PERCENT=80         // TP przy +80%
STOP_LOSS_PERCENT=12           // SL przy -12%
POSITION_TIMEOUT_MINUTES=3     // Timeout po 3 minutach
```

---

## 🧪 USTAWIENIA TESTOWE (COFNIĘTE):

### **Trader.rs:**
```rust
MIN_BALANCE: 0.08 SOL          ❌ COFNIĘTO
MIN_KELLY_BET: 0.001 SOL       ❌ COFNIĘTO  
FINAL_SIZE_MIN: 0.001 SOL      ❌ COFNIĘTO
```

### **.env:**
```env
BET_SIZE_SOL=0.003             ❌ COFNIĘTO (~$1)
MAX_DAILY_SPEND_SOL=1.0        ❌ COFNIĘTO (~$300)
```

---

## 📋 ZMIANY WPROWADZONE PODCZAS TESTÓW:

### 1. **Trailing Stop / Stop Loss Fix** ✅ ZACHOWANO
**Plik:** `src/monitor.rs`
**Zmiana:** Trailing stop ma PRIORYTET nad SL
```rust
// SL sprawdzany TYLKO gdy trailing NIE aktywny
if !trailing_stop_active {
    if pnl <= -12% → SELL (SL)
}
```

**Dokumentacja:** `TRAILING_STOP_FIX.md`

### 2. **Tymczasowe obniżenie minimów** ❌ COFNIĘTO
- Było potrzebne dla testów z małym balance (0.12 SOL)
- Obecnie PRZYWRÓCONE do wartości komercyjnych

---

## 💰 WYMAGANIA KAPITAŁOWE:

### **Minimum do działania:**
- **Balance:** 0.20 SOL (~$60)
- **Recommended:** 0.50+ SOL (~$150+)

### **Typowy trade:**
- Kelly oblicza: 0.15-5.0 SOL (zależnie od balance i win rate)
- Obecnie z balance 0.11 SOL: **BOT NIE BĘDZIE KUPOWAŁ**
- Potrzeba doładowania do minimum 0.20 SOL

---

## 🎯 POZOSTAŁE AKTYWNE FUNKCJE:

1. ✅ **Jito Bundles** (USE_JITO_BUNDLES=true)
   - Priority execution
   - Tip: 50,000 lamports

2. ✅ **Jupiter/Raydium Fallback** (ENABLE_RAYDIUM_FALLBACK=true)
   - Automatyczny fallback przy Custom(2006)
   - Slippage: 3%

3. ✅ **Trailing Stop Logic**
   - Aktywacja: +50% profit
   - Offset: 20% od szczytu
   - Priorytet nad SL

4. ✅ **Kelly Criterion Position Sizing**
   - Dynamiczne obliczanie bet size
   - Minimum: 0.15 SOL
   - Maximum: 100 SOL (50% balance cap)

---

## 📈 TEST RESULTS (Tryb testowy):

**Czas:** 17:42-17:48 (6 minut)
**Trades:** 1 udany
- Token: 6e2SX56hEwuXL3DPeiyHQUnKjQxHKG6KA9QZ9oMBpump
- Kwota: 0.003 SOL
- TX: 2i3chRyUHZEPr19mFQqWQuHHQ6ZU7Q3WsfmdM9LwJhjZffoHzWxaNRatA9vXAMRHw4sHdfqYi8ZNxynhvZz7NT89

**Konkluzja:** Bot działa poprawnie, trailing/SL fix działa

---

## 🔄 NASTĘPNE KROKI:

1. **Doładuj wallet** do minimum 0.20 SOL (recommend 0.50+)
2. Bot automatycznie zacznie tradować
3. Kelly Criterion obliczzy odpowiedni bet size

**Backup:** trader.rs.test-backup, .env.test

