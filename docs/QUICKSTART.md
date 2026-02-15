# 🚀 Quick Start Guide

## 1. Instalacja Rust (jeśli nie masz)

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source ~/.cargo/env
```

## 2. Instalacja Solana CLI (opcjonalnie)

```bash
sh -c "$(curl -sSfL https://release.solana.com/stable/install)"
```

## 3. Konfiguracja

```bash
# Skopiuj przykładowy config
cp .env.example .env

# Edytuj konfigurację
nano .env
```

### Minimalna konfiguracja w `.env`:

```env
# Twój klucz prywatny (base58)
PRIVATE_KEY=twoj_klucz_prywatny_base58

# Adres walletu
WALLET_ADDRESS=twoj_adres_publiczny

# RPC (darmowy, ale wolny)
RPC_URL=https://api.mainnet-beta.solana.com

# Tryb testowy (zalecany na początek!)
DRY_RUN=true
```

## 4. Generowanie klucza (jeśli nie masz)

```bash
solana-keygen new --outfile ~/.config/solana/sniper.json

# Wyświetl klucz prywatny (base58)
cat ~/.config/solana/sniper.json

# Wyświetl adres publiczny
solana address -k ~/.config/solana/sniper.json
```

## 5. Build

```bash
chmod +x build.sh
./build.sh
```

## 6. Uruchomienie

### Tryb testowy (DRY RUN) - zalecany na początek!

```bash
./target/release/pump-sniper --dry-run
```

### Tryb produkcyjny (UWAGA: prawdziwe transakcje!)

```bash
./target/release/pump-sniper
```

## 7. Telegram (opcjonalnie)

1. Napisz do [@BotFather](https://t.me/BotFather) na Telegramie
2. Użyj `/newbot` i postępuj według instrukcji
3. Skopiuj token bota do `.env`
4. Napisz do [@userinfobot](https://t.me/userinfobot) żeby poznać swój Chat ID
5. Skopiuj Chat ID do `.env`

## 8. Sprawdzenie statystyk

```bash
./target/release/pump-sniper --stats
```

## 9. Eksport historii (dla podatków)

```bash
./target/release/pump-sniper --export-csv moje_trades.csv
```

---

## ⚠️ Ważne uwagi

1. **ZAWSZE zacznij od DRY RUN** (`--dry-run`)
2. **Używaj tylko środków, które możesz stracić**
3. **Większość tokenów na Pump.fun to scamy**
4. **Darmowe RPC są wolne** - rozważ Helius/QuickNode
5. **Monitoruj logi** - bot zapisuje wszystko do `./logs/`

## 🆘 Troubleshooting

### "Failed to connect to RPC"
- Sprawdź połączenie internetowe
- Użyj backup RPC: `RPC_BACKUP_URL=https://rpc.ankr.com/solana`

### "Low wallet balance"
- Doładuj wallet min. 0.1 SOL
- Sprawdź czy używasz właściwego klucza

### "Private key is not configured"
- Sprawdź czy `.env` zawiera poprawny `PRIVATE_KEY`
- Upewnij się że klucz jest w formacie base58

---

Happy sniping! 🎯 (ale pamiętaj o ryzyku!)
