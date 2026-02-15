# 🔧 TRAILING STOP vs STOP LOSS - FIX

## Problem (przed fixem):

Trailing stop i Stop Loss mogły się kłócić:

```
Token: +60% (trailing aktywny)
↓
Cena spada do +40% (trailing: OK, czeka na -20% od szczytu)
↓
Cena spada dalej do -12% (SL triggered!)
❌ Bot sprzedaje przez SL zamiast czekać na trailing
```

**Rezultat**: Przedwczesny exit przez SL, mimo że trailing powinien kontrolować.

---

## Rozwiązanie (po fixie):

### Nowa logika (monitor.rs:640-668):

```rust
async fn check_exit_conditions(
    &self, 
    position: &Position, 
    trailing_stop_active: bool  // ⬅️ NOWY PARAMETR
) -> Result<Option<PositionStatus>> {
    
    // 1. TP - zawsze aktywny
    if pnl >= +80% → SELL (TP)
    
    // 2. SL - WYŁĄCZONY gdy trailing aktywny
    if !trailing_stop_active {
        if pnl <= -12% → SELL (SL)
    } else {
        // Trailing kontroluje - SL ignorowany
        debug!("SL reached but IGNORED - trailing active");
    }
    
    // 3. Timeout - zawsze aktywny
    if time > 3min → SELL (Timeout)
}
```

---

## Jak to działa teraz:

### Scenariusz 1: Token nie osiąga +50%
```
Token: +20% → +10% → -5% → -12%
Trailing: OFF (nigdy nie aktywowany)
Akcja: SL triggered at -12% ✅
```

### Scenariusz 2: Token osiąga +50%, potem spada
```
Token: +60% (trailing ON)
↓
+50% (trailing aktywny)
↓
+40% (SL -12% osiągnięty ale IGNOROWANY)
↓
+35% (spadł >20% od szczytu +60%)
Akcja: TRAILING STOP triggered at +35% ✅
```

### Scenariusz 3: Token wzrasta do TP
```
Token: +60% (trailing ON) → +80%
Akcja: TP triggered (trailing ignorowany) ✅
```

### Scenariusz 4: Timeout przed trailing trigger
```
Token: +60% (trailing ON) → +55% po 3 min
Akcja: TIMEOUT triggered (czas się skończył) ✅
```

---

## Priorytety (od najwyższego):

1. **Take Profit (80%)** - zawsze wygrywa
2. **Timeout (3 min)** - zawsze aktywny
3. **Trailing Stop (gdy aktywny)** - przejmuje kontrolę nad SL
4. **Stop Loss (-12%)** - tylko gdy trailing NIE aktywny

---

## Korzyści:

✅ **Ochrona zysków**: Trailing może działać bez strachu o przedwczesny SL  
✅ **Elastyczność**: SL chroni przed dużymi stratami gdy token nie urośnie  
✅ **Inteligentne zarządzanie**: System wie kiedy oddać kontrolę trailing  
✅ **Logi**: Debug message gdy SL jest ignorowany  

---

## Konfiguracja:

```env
TAKE_PROFIT_PERCENT=80       # TP priorytet #1
STOP_LOSS_PERCENT=12          # SL tylko gdy trailing OFF
POSITION_TIMEOUT_MINUTES=3    # Timeout priorytet #2

# Trailing (hardcoded w monitor.rs):
# - Aktywacja: +50%
# - Offset: 20% od highest_price
```

---

## Przykład działania:

```
00:00 - Entry at $1.00
00:30 - Price $1.60 (+60%) → 🔒 Trailing ON, highest=$1.60
00:45 - Price $1.80 (+80%) → 🎯 TP triggered, SELL
      
ALT:
00:45 - Price $1.50 (+50%) → highest=$1.80
01:00 - Price $1.40 (+40%) → spadł 22% od szczytu
                            → 📉 Trailing triggered, SELL
                            
ALT2:
00:45 - Price $0.88 (-12%) → trailing aktywny więc SL IGNORED
01:00 - Price $1.00 (0%)   → trailing dalej aktywny
02:00 - Price $1.20 (+20%) → trailing trigger przy spadku >20%
```

---

**Status**: ✅ Aktywne od 29.01.2026 17:17
**Kod**: src/monitor.rs:640-668
**Kompilacja**: sukces
