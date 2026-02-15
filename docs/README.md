# 🎯 Pump.fun Sniper Bot

Automatyczny bot tradingowy dla tokenów memecoinów na platformie [Pump.fun](https://pump.fun) (Solana blockchain).

**Używaj tylko środków, które możesz całkowicie stracić!**

## Funkcjonalności

### Detekcja Tokenów
- Real-time wykrywanie nowych tokenów przez WebSocket
- Fallback polling dla większej niezawodności
- Subskrypcja logów programu Pump.fun

### Filtrowanie & Bezpieczeństwo
- Rug-pull detection (RugCheck API)
- Sprawdzanie płynności (min. liquidity)
- Analiza profilu twórcy tokena
- Weryfikacja kontraktu
- Blacklista scamerów
- Social signals (integracja z X/Twitter)

### Trading
- Automatyczne kupno na bonding curve
- Take Profit (domyślnie +300%)
- Stop Loss (domyślnie -50%)
- Trailing Stop Loss (dynamiczny)
- Priority fees dla szybszych transakcji
- Retry logic przy błędach

### Monitoring
- Real-time monitoring cen
- Logowanie do bazy SQLite
- Eksport CSV (dla celów podatkowych)

## Instalacja

### Wymagania
- Rust 1.75+ (`curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`)
- Solana CLI (`sh -c "$(curl -sSfL https://release.solana.com/stable/install)"`)
- Wallet Solana z SOL

### Kroki

1. **Sklonuj repozytorium:**
```bash
cd pump-fun-sniper-bot
```

2. **Skopiuj i skonfiguruj .env:**
```bash
cp .env.example .env
nano .env  # Edytuj konfigurację
```

3. **Wygeneruj klucz prywatny (jeśli nie masz):**
```bash
solana-keygen new --outfile ~/.config/solana/sniper.json
# Skopiuj klucz base58 do .env
```

4. **Zbuduj projekt:**
```bash
cargo build --release
```

5. **Uruchom bota:**
```bash
./target/release/pump-sniper
```

## ⚙️ Konfiguracja

### Plik `.env`

| Zmienna | Opis | Domyślna |
|---------|------|----------|
| `PRIVATE_KEY` | Klucz prywatny walletu (base58) | - |
| `RPC_URL` | Endpoint RPC Solany | mainnet |
| `TAKE_PROFIT_PERCENT` | Take Profit w % | 300 |
| `STOP_LOSS_PERCENT` | Stop Loss w % | 50 |
| `BET_SIZE_SOL` | Rozmiar pozycji w SOL | 0.1 |
| `MIN_LIQUIDITY_SOL` | Min. płynność tokena | 0.5 |
| `ENABLE_RUG_CHECK` | Włącz rug-pull check | true |
| `TELEGRAM_BOT_TOKEN` | Token bota Telegram | - |
| `TELEGRAM_CHAT_ID` | ID chatu Telegram | - |
| `DRY_RUN` | Tryb symulacji | false |

### Argumenty CLI

```bash
# Tryb dry run (bez prawdziwych transakcji)
./target/release/pump-sniper --dry-run

# Tryb testnet (devnet)
./target/release/pump-sniper --testnet

# Eksport historii do CSV
./target/release/pump-sniper --export-csv trades.csv

# Pokaż statystyki
./target/release/pump-sniper --stats

# Verbose logging
./target/release/pump-sniper --log-level debug
```

## 🏗️ Architektura

```
┌─────────────────────────────────────────────────────────────────┐
│                         MAIN LOOP                                │
│  ┌──────────┐  ┌──────────┐  ┌──────────┐  ┌──────────┐        │
│  │ Detector │→ │  Filter  │→ │  Trader  │→ │ Monitor  │        │
│  └──────────┘  └──────────┘  └──────────┘  └──────────┘        │
│       ↓              ↓              ↓              ↓            │
│  ┌──────────────────────────────────────────────────────┐      │
│  │                     DATABASE                          │      │
│  └──────────────────────────────────────────────────────┘      │
│       ↓                                                         │
│  ┌──────────────────────────────────────────────────────┐      │
│  │                    NOTIFIER (Telegram)                │      │
│  └──────────────────────────────────────────────────────┘      │
└─────────────────────────────────────────────────────────────────┘
```

### Moduły

| Moduł | Opis |
|-------|------|
| `config` | Ładowanie i walidacja konfiguracji |
| `detector` | Wykrywanie nowych tokenów (WebSocket + Polling) |
| `filter` | Filtrowanie tokenów i rug-pull detection |
| `trader` | Wykonywanie transakcji buy/sell |
| `monitor` | Monitoring cen i triggering TP/SL |
| `notifier` | Powiadomienia Telegram |
| `database` | Przechowywanie historii trades |

## 📊 Strategia Trading

### Flow
1. **Detect** - Wykryj nowy token na Pump.fun
2. **Filter** - Sprawdź bezpieczeństwo (rug-check, płynność, twórca)
3. **Buy** - Kup token na bonding curve
4. **Monitor** - Śledź cenę co 2 sekundy
5. **Exit** - Sprzedaj przy TP (+300%) lub SL (-50%)
6. **Repeat** - Powtórz cykl (z cooldown)

### Take Profit / Stop Loss
- **TP**: Sprzedaj gdy cena wzrośnie o 300%
- **SL**: Sprzedaj gdy cena spadnie o 50%
- **Trailing Stop**: Po +50% zysku, aktywuj dynamiczny stop (sprzedaj jeśli cena spadnie 20% od szczytu)

### Filtry Bezpieczeństwa
- Minimalna płynność: 0.5 SOL
- Minimalny wiek tokena: 10 sekund
- Maksymalny wiek tokena: 5 minut
- Rug-check score: > 0.7

## 🔧 RPC Endpoints

### Darmowe (wolniejsze)
- `https://api.mainnet-beta.solana.com`
- `https://rpc.ankr.com/solana`

### Płatne (zalecane)
- **Helius** - `https://mainnet.helius-rpc.com/?api-key=XXX` (~$50/mc)
- **QuickNode** - Custom endpoint (~$50/mc)
- **Shyft** - `https://rpc.shyft.to/?api_key=XXX`

⚡ **Uwaga**: Darmowe RPC są zbyt wolne dla skutecznego snipingu. Premium RPC dają przewagę prędkości.

## 📱 Telegram Notifications

1. Stwórz bota: Napisz do [@BotFather](https://t.me/BotFather), `/newbot`
2. Skopiuj token do `.env`
3. Znajdź swój chat ID: Napisz do [@userinfobot](https://t.me/userinfobot)
4. Skopiuj chat ID do `.env`

## 🧪 Testowanie

```bash
# Unit testy
cargo test

# Test na devnet
./target/release/pump-sniper --testnet --dry-run

# Backtesting (wymaga danych historycznych)
cargo run --example backtest
```

## 📋 Eksport dla Podatków (PL)

Bot loguje wszystkie transakcje do bazy SQLite. Możesz wyeksportować historię:

```bash
./target/release/pump-sniper --export-csv trades_2024.csv
```

Plik CSV zawiera wszystkie dane potrzebne do PIT-38.

## 🐛 Troubleshooting

### "Failed to connect to RPC"
- Sprawdź RPC URL
- Sprawdź połączenie internetowe
- Użyj backup RPC

### "Low wallet balance"
- Doładuj wallet (min. 0.1 SOL)
- Sprawdź czy używasz właściwego walletu

### "Rug check failed"
- Token jest potencjalnym scamem
- Bot działa poprawnie - filtr zadziałał

### "Transaction failed"
- Network congestion - spróbuj zwiększyć priority fee
- Zwiększ slippage w konfiguracji

## 📜 Licencja

MIT License - używaj na własne ryzyko.

## ⚖️ Zastrzeżenia Prawne

- Ten bot jest narzędziem edukacyjnym
- Autor nie ponosi odpowiedzialności za straty finansowe
- Trading kryptowalutami podlega regulacjom (w PL: KNF)
- Zyski z tradingu podlegają opodatkowaniu

---

**Made with 🦀 Rust for Solana**
