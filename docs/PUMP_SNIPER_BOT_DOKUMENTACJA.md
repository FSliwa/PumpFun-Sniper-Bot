# 🎯 PUMP.FUN SNIPER BOT - Pełna Dokumentacja

**Wersja:** 2026 Enhanced Edition  
**Data:** 30 stycznia 2026  
**Serwer:** ASE-Titan-v3 (ARM64)  
**Język:** Rust 1.75+

---

## 📋 SPIS TREŚCI

1. [Architektura Systemu](#architektura-systemu)
2. [Moduły i Funkcje](#moduły-i-funkcje)
3. [Pipeline Przetwarzania](#pipeline-przetwarzania)
4. [Konfiguracja](#konfiguracja)
5. [Status Funkcji](#status-funkcji)
6. [Analiza Logów](#analiza-logów)
7. [Znane Problemy](#znane-problemy)

---

## 🏗️ ARCHITEKTURA SYSTEMU

```
┌─────────────────────────────────────────────────────────────────────────┐
│                         PUMP.FUN SNIPER BOT                              │
├─────────────────────────────────────────────────────────────────────────┤
│                                                                          │
│  ┌─────────────┐    ┌─────────────┐    ┌─────────────┐                  │
│  │  WebSocket  │    │   Webhook   │    │   gRPC      │                  │
│  │  Detector   │    │  Receiver   │    │  (Helius)   │                  │
│  └──────┬──────┘    └──────┬──────┘    └──────┬──────┘                  │
│         │                  │                  │                          │
│         └──────────────────┴──────────────────┘                          │
│                            │                                             │
│                    ┌───────▼───────┐                                    │
│                    │ Token Filter  │                                    │
│                    │ (Rug Check)   │                                    │
│                    └───────┬───────┘                                    │
│                            │                                             │
│                    ┌───────▼───────┐                                    │
│                    │   Strategy    │◄──── ML Predictor (AI/ML 2026)     │
│                    │    Engine     │                                    │
│                    └───────┬───────┘                                    │
│                            │                                             │
│                    ┌───────▼───────┐                                    │
│                    │    Trader     │◄──── Multi-Bundle (Jito+Nozomi)    │
│                    │ (Buy/Sell)    │                                    │
│                    └───────┬───────┘                                    │
│                            │                                             │
│                    ┌───────▼───────┐                                    │
│                    │ Price Monitor │                                    │
│                    │ (TP/SL/Trail) │                                    │
│                    └───────┬───────┘                                    │
│                            │                                             │
│                    ┌───────▼───────┐                                    │
│                    │   Database    │                                    │
│                    │  (SQLite)     │                                    │
│                    └───────────────┘                                    │
│                                                                          │
└─────────────────────────────────────────────────────────────────────────┘
```

---

## 📦 MODUŁY I FUNKCJE

### 1. **config.rs** (18.7 KB)
Centralna konfiguracja systemu.

| Struktura | Opis |
|-----------|------|
| `Config` | Główna struktura konfiguracji |
| `MLBotConfig` | Konfiguracja AI/ML Predictor |
| `MultiBundleBotConfig` | Konfiguracja Multi-Bundle |
| `TradingConfig` | Parametry handlowe (TP/SL/bet size) |
| `FilteringConfig` | Progi filtrowania tokenów |
| `SafetyConfig` | Limity bezpieczeństwa |

**Kluczowe funkcje:**
- `Config::load()` - Ładowanie z pliku .env
- `Config::display_summary()` - Wyświetlanie konfiguracji

---

### 2. **detector.rs** (26.1 KB)
Detekcja nowych tokenów na Pump.fun.

| Struktura | Opis |
|-----------|------|
| `TokenDetector` | Główny detektor tokenów |
| `NewToken` | Dane nowo wykrytego tokena |

**Kluczowe funkcje:**
- `detect_new_tokens()` - Nasłuchiwanie WebSocket
- `fetch_token_details()` - Pobieranie szczegółów tokena
- `calculate_bonding_curve_pda()` - Obliczanie adresu bonding curve

**Status:** ✅ AKTYWNY - Wykrywa tokeny w czasie rzeczywistym

---

### 3. **filter.rs** (21.9 KB)
Filtrowanie i ocena tokenów.

| Struktura | Opis |
|-----------|------|
| `TokenFilter` | Filtr tokenów |
| `TokenAnalysis` | Wynik analizy tokena |
| `CheckResult` | Wynik pojedynczego sprawdzenia |

**Kluczowe funkcje:**
- `analyze_token()` - Pełna analiza tokena
- `check_rug_pull_risk()` - Sprawdzanie ryzyka rug-pull
- `check_liquidity()` - Weryfikacja płynności

**Status:** ✅ AKTYWNY - Filtruje tokeny przed zakupem

---

### 4. **strategy.rs** (22.4 KB)
Silnik strategii handlowych.

| Struktura | Opis |
|-----------|------|
| `StrategyEngine` | Główny silnik strategii |
| `CompleteTokenAnalysis` | Pełna analiza tokena |
| `ConfidenceLevel` | Poziomy pewności (Low/Medium/High/VeryHigh) |
| `ScaledExitConfig` | Konfiguracja wyjść (partial TP, trailing stop) |

**Kluczowe funkcje:**
- `analyze_token()` - Analiza z ML i scoring
- `execute_buy()` - Wykonanie zakupu
- `calculate_final_score_with_ml()` - Obliczanie score z AI/ML
- `with_ml_predictor()` - Dodanie ML Predictor
- `with_multi_bundle()` - Dodanie Multi-Bundle

**Status:** ✅ AKTYWNY - ML Predictor zintegrowany

---

### 5. **ml_predictor.rs** (22.8 KB) 🆕 2026
AI/ML Predictive Scoring.

| Struktura | Opis |
|-----------|------|
| `MLPredictor` | Predyktor ML |
| `MLPrediction` | Wynik predykcji (pump/rug probability) |
| `FeatureScores` | Wyniki poszczególnych features |
| `VelocityData` | Dane o velocity (szybkości wzrostu) |

**Kluczowe funkcje:**
- `predict()` - Główna funkcja predykcji
- `builtin_ml_prediction()` - Wbudowane heurystyki ML
- `analyze_velocity_pattern()` - Analiza velocity (LSTM-style)
- `update_velocity_data()` - Aktualizacja cache velocity

**Algorytm predykcji:**
```
pump_probability = 0.50 (base)
  + velocity_score * 0.20
  + creator_score * 0.15
  + social_score * 0.10
  + timing_score * 0.05

rug_probability = 0.0 (base)
  + (bad_creator) * 0.30
  + (suspicious_velocity) * 0.20
```

**Status:** ✅ AKTYWNY - Widoczny w logach: `🧠 ML: XXX | Pump: 56.2% | Rug: -0.0%`

---

### 6. **multi_bundle.rs** (23.9 KB) 🆕 2026
Multi-Provider Anti-MEV Bundle Submission.

| Struktura | Opis |
|-----------|------|
| `MultiBundleManager` | Manager bundli |
| `MultiBundleConfig` | Konfiguracja providerów |
| `BundleProvider` | Enum: Jito/Nozomi/FastLanes |
| `BundleResult` | Wynik wysłania bundle |

**Kluczowe funkcje:**
- `new()` - Tworzenie managera z keypair
- `send_bundle_race()` - Wysyłanie do wielu providerów jednocześnie
- `get_adaptive_tip()` - Adaptacyjny tip na podstawie kongestii
- `health_check()` - Sprawdzanie dostępności providerów

**Supported Providers:**
- ✅ Jito (Frankfurt endpoint)
- ✅ Nozomi (Temporal)
- ⏸️ FastLanes (disabled)

**Status:** ⚠️ ZAINICJALIZOWANY, ale `send_bundle_race()` NIE JEST WYWOŁANE
- Multi-Bundle jest utworzony w main.rs
- Widoczny w logach: `🚀 Multi-Bundle enabled (Jito + Nozomi + -)`
- ALE: trader.rs nadal używa standardowego JitoBundleManager

---

### 7. **trader.rs** (110.5 KB)
Główny moduł handlowy.

| Struktura | Opis |
|-----------|------|
| `Trader` | Główny trader |
| `Position` | Otwarta pozycja |
| `DailyStats` | Dzienne statystyki |
| `CreatorReputation` | Reputacja creatora |

**Kluczowe funkcje:**
- `fast_buy()` - Szybki zakup tokena
- `sell()` - Sprzedaż pozycji
- `get_sol_balance()` - Pobieranie balansu
- `check_creator_reputation()` - Sprawdzanie reputacji creatora
- `get_creator_priority()` - Priorytet creatora (domyślnie 50.0)

**Status:** ✅ AKTYWNY - Wykonuje zakupy/sprzedaże

---

### 8. **monitor.rs** (37.1 KB)
Monitorowanie cen i pozycji.

| Struktura | Opis |
|-----------|------|
| `PriceMonitor` | Monitor cen |
| `MonitorEvent` | Event (TP/SL/Timeout/etc.) |

**Kluczowe funkcje:**
- `start_monitoring()` - Rozpoczęcie monitorowania
- `check_position()` - Sprawdzanie warunków TP/SL
- `check_trailing_stop()` - Trailing stop logic

**Status:** ✅ AKTYWNY

---

### 9. **jito.rs** (13.8 KB)
Integracja z Jito Block Engine.

| Struktura | Opis |
|-----------|------|
| `JitoBundleManager` | Manager bundli Jito |
| `TipPriority` | Priorytety tipu (Normal/High/Max) |

**Kluczowe funkcje:**
- `send_bundle()` - Wysyłanie bundle do Jito
- `with_tip_lamports()` - Ustawianie tipu

**Status:** ✅ AKTYWNY - Widoczny w logach

---

### 10. **safety.rs** (14.1 KB)
Sprawdzenia bezpieczeństwa.

| Funkcja | Opis |
|---------|------|
| `SafetyChecker::check()` | Pełne sprawdzenie bezpieczeństwa |
| Honeypot detection | Wykrywanie honeypot |
| Mint authority check | Sprawdzanie mint authority |

**Status:** ✅ AKTYWNY - ~200-250ms per check

---

### 11. **social.rs** (17.1 KB)
Analiza sygnałów społecznościowych.

| Struktura | Opis |
|-----------|------|
| `SocialChecker` | Checker social |
| `SocialSignal` | Sygnał społecznościowy |
| `TokenScore` | Score tokena |

**Status:** ⏸️ DISABLED - Brak klucza Twitter API

---

### 12. **database.rs** (31.9 KB)
Persystencja danych SQLite.

| Tabele | Opis |
|--------|------|
| `positions` | Pozycje handlowe |
| `trades` | Historia transakcji |
| `daily_stats` | Statystyki dzienne |
| `creator_reputations` | Reputacje creatorów |

**Status:** ✅ AKTYWNY

---

### 13. **webhook.rs** (13.9 KB)
Odbiornik webhooków Helius.

**Status:** ✅ AKTYWNY - Port 8080

---

### 14. **geyser.rs** (16.6 KB)
Integracja z Yellowstone gRPC.

**Status:** ⏸️ DISABLED - Brak klucza Helius

---

### 15. **notifier.rs** (20.5 KB)
Powiadomienia email (Resend API).

**Status:** ⚠️ ERROR - Domain not verified

---

### 16. **backtest.rs** (14.0 KB)
Backtesting strategii.

**Status:** ⏸️ Nieużywany w runtime

---

### 17. **jupiter.rs** (8.2 KB)
Integracja z Jupiter DEX.

**Status:** ⏸️ Fallback - Nieużywany

---

### 18. **zerocopy.rs** (10.2 KB)
Zero-copy parsing bonding curve.

**Status:** ✅ AKTYWNY

---

## 🔄 PIPELINE PRZETWARZANIA

```
1. DETEKCJA (detector.rs)
   │
   ├─ WebSocket: wss://mainnet.helius-rpc.com
   ├─ Webhook: HTTP :8080
   └─ Czas: ~100-150ms fetch
   │
   ▼
2. FILTROWANIE (filter.rs)
   │
   ├─ Rug check: rugcheck.xyz API
   ├─ Liquidity check: min 8 SOL
   └─ Age check: max 5s
   │
   ▼
3. DAILY LOSS CHECK (trader.rs)
   │
   ├─ Current loss: 40.90% -> 99.92%
   ├─ Limit: 60%
   └─ Czas: ~50ms
   │
   ▼
4. STRATEGY ANALYSIS (strategy.rs)
   │
   ├─ Filter score: 0.80-0.85
   ├─ Creator priority: 50% (neutral)
   ├─ ML prediction: Pump 56%, Rug 0%
   └─ Final score: 49-50
   │
   ▼
5. SAFETY CHECKS (safety.rs)
   │
   ├─ Honeypot check
   ├─ Mint authority check
   └─ Czas: ~200-250ms
   │
   ▼
6. ENTRY TIMING CHECK (trader.rs)
   │
   ├─ SOL pumped check
   ├─ Strict limit: 3.0 SOL
   └─ Good entry: <2.0 SOL → 80% bet
   │
   ▼
7. KELLY SIZING (trader.rs)
   │
   ├─ Kelly fraction: 1.00%
   ├─ Base size: 0.15 SOL
   ├─ First buyer mult: 80%
   └─ Final: 0.12 SOL
   │
   ▼
8. TRANSACTION (trader.rs)
   │
   ├─ Jito Bundle: 75,000 lamports tip
   ├─ Frankfurt endpoint
   └─ Czas: ~40-200ms
   │
   ▼
9. MONITORING (monitor.rs)
   │
   ├─ Take Profit: 300%
   ├─ Stop Loss: 12%
   └─ Trailing stop: 20%
```

---

## ⚙️ KONFIGURACJA

### Aktualne ustawienia (.env):
```
# Trading
BET_SIZE_SOL=0.03
TAKE_PROFIT_PERCENT=300
STOP_LOSS_PERCENT=12
POSITION_TIMEOUT_SECONDS=120

# Safety
DAILY_LOSS_LIMIT_PERCENT=60
MAX_CONCURRENT_POSITIONS=10
MIN_LIQUIDITY_SOL=8

# ML Predictor (2026)
ENABLE_ML_PREDICTOR=true
ML_WEIGHT=0.25
ML_MIN_CONFIDENCE=0.6

# Multi-Bundle (2026)
ENABLE_NOZOMI=true
ENABLE_FASTLANES=false
MAX_TIP_LAMPORTS=500000
BUNDLE_SIMULATE=true
SANDWICH_PROTECTION=true

# Jito
ENABLE_JITO_BUNDLES=true
JITO_TIP_LAMPORTS=20000
```

---

## ✅ STATUS FUNKCJI

| Moduł | Status | Uwagi |
|-------|--------|-------|
| Token Detection | ✅ ACTIVE | WebSocket + Webhook |
| Token Filtering | ✅ ACTIVE | Rug check, liquidity |
| ML Predictor | ✅ ACTIVE | Widoczny w logach |
| Multi-Bundle | ⚠️ INIT ONLY | Nie wywołuje send_bundle_race() |
| Jito Bundles | ✅ ACTIVE | 75k lamports tip |
| Creator Reputation | ✅ ACTIVE | 12 creators cached |
| Daily Loss Limit | ✅ ACTIVE | 60% limit |
| Kelly Sizing | ✅ ACTIVE | With detailed timing |
| Safety Checks | ✅ ACTIVE | ~200ms |
| Price Monitor | ✅ ACTIVE | TP/SL/Trailing |
| Social Signals | ⏸️ DISABLED | No Twitter API |
| Email Notifier | ⚠️ ERROR | Domain not verified |
| gRPC Detection | ⏸️ DISABLED | No Helius key |

---

## 📊 ANALIZA LOGÓW

### Typowy przepływ udanego zakupu:
```
1. 🆕 New token detected: XXX [Age: 1s, Fetch: 117ms]
2. 🎯 SNIPING: XXX
3. 🔍 Daily Loss Check: 49.01% < 60.00% ✅
4. ✅ PASSED XXX: age=1s, sol_pumped=0.000
5. 🔬 Analyzing token: XXX
6. ✅ Token XXX PASSED score=0.85
7. 🧠 ML: XXX | Pump: 56.2% | Rug: -0.0% | BUY
8. 🎯 BUY SIGNAL: XXX | Score: 49.7 | Confidence: Medium
9. 📈 Buying token: XXX
10. 🔷 Token-2022 detected - using NEW format
11. 🛡️ Running safety checks...
12. ✅ Safety checks PASSED [211ms]
13. ✅ Step 1-5 complete (creator, SOL pumped, etc.)
14. 📊 [KELLY SIZING] final=0.1200 SOL
15. 🔨 [TX CREATE] creation_time=47ms
16. 📦 Sending Jito bundle with 75000 lamports tip
17. ✅ Jito bundle sent successfully!
18. ✅ [TX SEND] network_latency=41ms
19. ✅ SNIPED: XXX at 0.0000312391
20. 📊 Entry SOL pumped: 1.7097 SOL
```

### Blokady:
```
1. ⛔ Daily loss limit reached: 99.92% >= 60.00%
2. ⛔ STRICT SKIP: 6.85 SOL pumped > 3.0 SOL limit
3. ❌ Transaction failed on-chain: Custom(3012)
```

---

## 🐛 ZNANE PROBLEMY

### 1. Multi-Bundle nie jest w pełni zintegrowany
- **Problem:** `MultiBundleManager` jest zainicjalizowany, ale `send_bundle_race()` nie jest wywoływane
- **Lokalizacja:** strategy.rs:522 używa tylko Jito, nie Multi-Bundle
- **Rozwiązanie:** Zintegrować Multi-Bundle z trader.rs lub strategy.rs

### 2. Email Notifier - Domain not verified
- **Problem:** Resend API zwraca 403
- **Rozwiązanie:** Zweryfikować domenę na resend.com/domains

### 3. Nieużywane funkcje (kompilator warnings)
- `create_buy_transaction`, `create_ata_instruction` - legacy
- `process_creation_from_json` - dead code
- Struktury Twitter API - unused

### 4. Daily Loss liczy się niepoprawnie
- Po kilku transakcjach skacze do 99.92%
- Możliwe że liczy straty bez uwzględnienia aktualnych pozycji

---

## 📈 PERFORMANCE METRICS

| Metryka | Wartość |
|---------|---------|
| Token detection | ~100-150ms |
| Safety checks | ~200-250ms |
| Transaction creation | ~40-50ms |
| Jito bundle send | ~40-200ms |
| Daily loss check | ~45-70ms |
| Kelly sizing | ~0.02ms |
| **Total buy time** | **~400-600ms** |

---

## 🔮 REKOMENDACJE

1. **Zintegrować Multi-Bundle z trader.rs** - obecnie nieużywany
2. **Naprawić Daily Loss calculation** - niepoprawne wartości
3. **Dodać Twitter API key** - social signals disabled
4. **Zweryfikować domenę Resend** - email notifications broken
5. **Usunąć dead code** - warnings podczas kompilacji
6. **Dodać metryki Prometheus/Grafana** - lepszy monitoring

---

*Dokumentacja wygenerowana: 30 stycznia 2026*
