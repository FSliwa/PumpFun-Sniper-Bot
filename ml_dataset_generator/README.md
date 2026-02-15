# 🦅 TITAN V5 ML Dataset Generator

Generator datasetów ML do treningu modelu przewidywania pump/rug tokenów na Pump.fun.

## 📦 Instalacja

```bash
cd ml_dataset_generator
pip install -r requirements.txt
```

## 🚀 Użycie

### 1. Pobierz dane z API (DexScreener + Pump.fun)

```bash
python fetch_pumpfun_data.py --tokens 1000 --output pumpfun_dataset
```

**Parametry:**
- `--tokens` - liczba tokenów do pobrania (domyślnie 500)
- `--output` - nazwa pliku wyjściowego (bez rozszerzenia)
- `--format` - `csv`, `json`, lub `both` (domyślnie `both`)

**Źródła danych:**
| Źródło | Typ | Limit | Dane |
|--------|-----|-------|------|
| DexScreener | REST API | ~1000/h | Volume, Price, Txns |
| Pump.fun | REST API | ~500/h | Name, Symbol, Socials |
| RugCheck | REST API | ~100/h | Risk scores |

### 2. Generuj dane syntetyczne

```bash
python fetch_historical_data.py
```

Generuje 2000 próbek syntetycznych opartych na realnych wzorcach:
- **70% Rugs** - wysokie dev hold, niskie liquidity
- **10% Pumps** - wysoki volume, dużo holderów
- **20% Neutral** - średnie metryki

### 3. Trenuj model

```bash
python train_model.py --input data/synthetic_training.csv --model xgboost
```

**Modele:**
- `xgboost` - XGBoost Classifier (zalecane)
- `lightgbm` - LightGBM Classifier
- `random_forest` - Sklearn RandomForest (fallback)

## 📊 Format danych

### Real Data (fetch_pumpfun_data.py)

| Kolumna | Typ | Opis |
|---------|-----|------|
| `mint_address` | str | Adres tokena |
| `initial_liquidity_sol` | float | Początkowa płynność |
| `volume_5m/1h/24h` | float | Wolumen w USD |
| `price_change_5m/1h/24h` | float | Zmiana ceny % |
| `holders_count` | int | Liczba holderów |
| `dev_holds_pct` | float | % tokenów dev |
| `is_rug` | bool | **TARGET** - czy zrugował |
| `is_pump` | bool | **TARGET** - czy dał >100% |

### Synthetic Data (fetch_historical_data.py)

| Kolumna | Typ | Opis |
|---------|-----|------|
| `liquidity_initial` | float | SOL na starcie |
| `liquidity_change_1h` | float | Zmiana % w 1h |
| `dev_holds_pct` | float | % supply u dev |
| `buy_sell_ratio` | float | Stosunek buy/sell |
| `label` | str | **TARGET** - "rug", "pump", "neutral" |

## 📈 Wyniki treningu

Typowe wyniki na danych syntetycznych:

```
Training XGBoost model...
   Train size: 1600
   Test size: 400

✅ Training complete!
   Accuracy: 0.9525
   F1 Score: 0.9520
   ROC AUC:  0.9912

📋 Classification Report:
              precision    recall  f1-score   support
     neutral       0.93      0.96      0.95       158
        pump       0.91      0.88      0.89        52
         rug       0.98      0.95      0.97       190

🎯 Top 10 Feature Importance:
   1. liquidity_change_1h: 0.2541
   2. dev_holds_pct: 0.1823
   3. buy_sell_ratio: 0.1456
   4. price_change_1h: 0.1102
   5. volume_1h: 0.0891
```

## 🔗 Integracja z TITAN V5

Wytrenowany model można użyć w Python ML Service:

```python
from train_model import PumpRugPredictor

# Load trained model
predictor = PumpRugPredictor.load("models/pump_rug_model.pkl")

# Predict for new token
result = predictor.predict({
    "liquidity_initial": 5.0,
    "dev_holds_pct": 80,
    "buy_sell_ratio": 0.2,
    ...
})

print(result)
# {'prediction': 'rug', 'confidence': 0.94, 'probabilities': {...}}
```

## 📁 Struktura plików

```
ml_dataset_generator/
├── fetch_pumpfun_data.py      # Pobieranie z DexScreener/Pump.fun
├── fetch_historical_data.py   # Dane historyczne + syntetyczne
├── train_model.py             # Trening XGBoost/LightGBM
├── requirements.txt           # Zależności Python
├── README.md                  # Ten plik
├── data/                      # Wygenerowane datasety
│   ├── dataset.csv
│   ├── dataset.json
│   └── synthetic_training.csv
└── models/                    # Wytrenowane modele
    └── pump_rug_model.pkl
```

## ⚠️ Limitacje

1. **Rate Limiting** - API publiczne mają limity (~1000 req/h)
2. **Data Quality** - Dane historyczne mogą być niekompletne
3. **Market Shift** - Wzorce rug/pump zmieniają się w czasie

## 🔄 Rekomendowany workflow

1. Uruchom `fetch_pumpfun_data.py` (raz dziennie)
2. Połącz z danymi syntetycznymi
3. Trenuj model co tydzień
4. Deploy do TITAN V5 ML Service
