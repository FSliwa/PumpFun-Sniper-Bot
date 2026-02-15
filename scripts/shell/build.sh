#!/bin/bash
# ===========================================
# PUMP.FUN SNIPER BOT - BUILD SCRIPT
# ===========================================

set -e

echo "╔══════════════════════════════════════════════════════════╗"
echo "║         PUMP.FUN SNIPER BOT - BUILD                       ║"
echo "╚══════════════════════════════════════════════════════════╝"

# Kolory
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
NC='\033[0m' # No Color

# Sprawdź Rust
if ! command -v cargo &> /dev/null; then
    echo -e "${RED}❌ Rust/Cargo nie jest zainstalowany!${NC}"
    echo "Zainstaluj via: curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh"
    exit 1
fi

echo -e "${GREEN}✅ Rust detected:${NC} $(rustc --version)"

# Sprawdź wersję Rust
RUST_VERSION=$(rustc --version | cut -d' ' -f2)
REQUIRED_VERSION="1.75.0"

if [ "$(printf '%s\n' "$REQUIRED_VERSION" "$RUST_VERSION" | sort -V | head -n1)" != "$REQUIRED_VERSION" ]; then
    echo -e "${YELLOW}⚠️  Zalecana wersja Rust: >= $REQUIRED_VERSION${NC}"
    echo "Aktualizuj via: rustup update stable"
fi

# Sprawdź .env
if [ ! -f .env ]; then
    echo -e "${YELLOW}⚠️  Plik .env nie istnieje!${NC}"
    echo "Kopiuję .env.example -> .env"
    cp .env.example .env
    echo -e "${YELLOW}📝 Edytuj plik .env przed uruchomieniem bota!${NC}"
fi

# Stwórz katalogi
echo "📁 Tworzę katalogi..."
mkdir -p logs
mkdir -p data

# Build
echo ""
echo "🔨 Building release..."
cargo build --release

if [ $? -eq 0 ]; then
    echo ""
    echo -e "${GREEN}════════════════════════════════════════════════════════════${NC}"
    echo -e "${GREEN}✅ BUILD SUCCESSFUL!${NC}"
    echo -e "${GREEN}════════════════════════════════════════════════════════════${NC}"
    echo ""
    echo "📦 Binary: ./target/release/pump-sniper"
    echo ""
    echo "🚀 Uruchom bota:"
    echo "   ./target/release/pump-sniper"
    echo ""
    echo "🧪 Tryb testowy (dry run):"
    echo "   ./target/release/pump-sniper --dry-run"
    echo ""
    echo "📊 Statystyki:"
    echo "   ./target/release/pump-sniper --stats"
    echo ""
else
    echo -e "${RED}❌ Build failed!${NC}"
    exit 1
fi
