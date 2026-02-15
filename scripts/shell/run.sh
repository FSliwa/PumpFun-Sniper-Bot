#!/bin/bash
# ===========================================
# PUMP.FUN SNIPER BOT - RUN SCRIPT
# ===========================================

set -e

echo "╔══════════════════════════════════════════════════════════╗"
echo "║         PUMP.FUN SNIPER BOT - LAUNCHER                    ║"
echo "╚══════════════════════════════════════════════════════════╝"

# Kolory
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
NC='\033[0m'

# Sprawdź binary
BINARY="./target/release/pump-sniper"

if [ ! -f "$BINARY" ]; then
    echo -e "${YELLOW}⚠️  Binary nie istnieje. Buduję...${NC}"
    ./build.sh
fi

# Sprawdź .env
if [ ! -f .env ]; then
    echo -e "${RED}❌ Plik .env nie istnieje!${NC}"
    echo "Skopiuj .env.example do .env i skonfiguruj"
    exit 1
fi

# Sprawdź czy PRIVATE_KEY jest skonfigurowany
if grep -q "your_base58_private_key_here" .env; then
    echo -e "${RED}❌ PRIVATE_KEY nie jest skonfigurowany!${NC}"
    echo "Edytuj plik .env i ustaw klucz prywatny walletu"
    exit 1
fi

# Parsuj argumenty
DRY_RUN=""
TESTNET=""
LOG_LEVEL="info"

while [[ $# -gt 0 ]]; do
    case $1 in
        --dry-run|-d)
            DRY_RUN="--dry-run"
            shift
            ;;
        --testnet|-t)
            TESTNET="--testnet"
            shift
            ;;
        --debug)
            LOG_LEVEL="debug"
            shift
            ;;
        --trace)
            LOG_LEVEL="trace"
            shift
            ;;
        *)
            shift
            ;;
    esac
done

# Info
echo ""
if [ -n "$DRY_RUN" ]; then
    echo -e "${YELLOW}🧪 Tryb: DRY RUN (symulacja)${NC}"
fi
if [ -n "$TESTNET" ]; then
    echo -e "${YELLOW}🧪 Sieć: TESTNET (devnet)${NC}"
fi
echo -e "📊 Log level: $LOG_LEVEL"
echo ""

# Ostrzeżenie
echo -e "${RED}════════════════════════════════════════════════════════════${NC}"
echo -e "${RED}⚠️  UWAGA: Trading memecoinami jest EKSTREMALNIE RYZYKOWNY!${NC}"
echo -e "${RED}    Używaj tylko środków, które możesz stracić!${NC}"
echo -e "${RED}════════════════════════════════════════════════════════════${NC}"
echo ""

# Czekaj na potwierdzenie
if [ -z "$DRY_RUN" ] && [ -z "$TESTNET" ]; then
    echo -e "${YELLOW}Tryb LIVE - prawdziwe transakcje!${NC}"
    read -p "Czy na pewno chcesz kontynuować? (yes/no): " confirm
    if [ "$confirm" != "yes" ]; then
        echo "Anulowano."
        exit 0
    fi
fi

# Uruchom
echo ""
echo -e "${GREEN}Starting the bot...${NC}"
echo ""

$BINARY $DRY_RUN $TESTNET --log-level $LOG_LEVEL
