#!/bin/bash
# Skrypt do przywrócenia normalnej konfiguracji po testach

echo "🔄 Przywracanie normalnej konfiguracji..."

cp .env.original .env
sudo systemctl restart pump-sniper

echo "✅ Normalna konfiguracja przywrócona!"
echo ""
echo "Ustawienia:"
grep "BET_SIZE_SOL" .env
grep "MAX_DAILY_SPEND_SOL" .env
echo ""
systemctl status pump-sniper --no-pager | head -10

