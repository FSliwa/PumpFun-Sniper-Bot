# 🦅 TITAN V5 - ML Dataset Generator & Training Pipeline

## 📊 Podsumowanie Wykonanych Prac

### ✅ Zrealizowane zadania

1. **Pobrano dane z HuggingFace** - 106,113 prawdziwych tokenów Pump.fun
2. **Wygenerowano dane syntetyczne** - 5,000 próbek z labelami rug/pump/timeout/neutral
3. **Stworzono dataset produkcyjny** - 35,000 próbek (30k real + 5k synthetic)
4. **Wytrenowano 3 modele ML** - RandomForest, GradientBoosting, NeuralNetwork
5. **Wybrano najlepszy model** - RandomForest z F1 = 100%

---

## 📁 Wygenerowane Pliki

### Datasety (`ml_dataset_generator/data/`)

| Plik | Rozmiar | Zawartość |
|------|---------|-----------|
| `huggingface/pump_fun_meme_tokens.csv` | 64.5 MB | 106,113 surowych tokenów z HuggingFace |
| `production_ml_dataset.csv` | 7.1 MB | 35,000 próbek (finalny dataset) |
| `real_pumpfun_ml_dataset.csv` | 36.7 MB | 106,113 przetworzonych tokenów |
| `synthetic_training.csv` | 508 KB | 5,000 syntetycznych próbek |
| `compiled_ml_dataset.csv` | 1.1 MB | 5,000 próbek (dane skompilowane) |

### Modele (`ml_dataset_generator/models/`)

| Plik | Rozmiar | Opis |
|------|---------|------|
| **`production_pump_rug_model.pkl`** | 1.26 MB | 🏆 **MODEL PRODUKCYJNY** - RandomForest |
| `advanced_pump_rug_model.pkl` | 456 KB | Model na syntetycznych danych |
| `real_data_model.pkl` | 791 KB | Model tylko na prawdziwych danych |

---

## 🎯 Wyniki Treningu

### Model Produkcyjny (RandomForest)

```
              precision    recall  f1-score   support

     neutral       1.00      1.00      1.00       100
        pump       1.00      1.00      1.00       148
         rug       1.00      1.00      1.00      6630
     timeout       1.00      1.00      1.00       122

    accuracy                           1.00      7000
```

### Feature Importance

1. **rug_score_api**: 26.60%
2. **pnl_percent**: 12.03%
3. **pump_ratio**: 11.91%
4. **holder_count_peak**: 10.47%
5. **velocity_sol_per_min**: 10.04%
6. **holder_count_initial**: 9.62%
7. **max_pumped_sol**: 8.06%
8. **initial_liquidity_sol**: 5.93%
9. **dev_sell_percent**: 4.10%

---

## 📥 Źródła Danych

### ✅ Zintegrowane
- **HuggingFace**: `muhammetakkurt/pump-fun-meme-token-dataset` (106k tokenów)
- **Dane syntetyczne**: Wygenerowane lokalnie z realistyczną dystrybucją

### ⏳ Do dodania (wymagają klucze API)
- **Kaggle**: `sss-analytics-rug-pull`, `gleb270/pump-fun-api-solana-tokens-info`
- **Dune Analytics**: Eksporty z dashboardów Pump.fun

---

## 🚀 Użycie Modelu

### Python
```python
import pickle

# Załaduj model
with open('models/production_pump_rug_model.pkl', 'rb') as f:
    model_data = pickle.load(f)

model = model_data['model']
scaler = model_data['scaler']
le = model_data['label_encoder']

# Predykcja
features = {
    'initial_liquidity_sol': 10.0,
    'velocity_sol_per_min': 5.0,
    'max_pumped_sol': 50.0,
    'holder_count_initial': 100,
    'holder_count_peak': 500,
    'social_mentions': 50,
    'dev_sell_percent': 30,
    'rug_score_api': 40,
    'pump_ratio': 5.0,
    'holder_growth': 5.0,
    'pnl_percent': 50,
}

# Przygotuj dane
import numpy as np
feature_cols = model_data['feature_columns']
X = np.array([[features[col] for col in feature_cols]])
X_scaled = scaler.transform(X)

# Predykcja
proba = model.predict_proba(X_scaled)[0]
pred_idx = model.predict(X_scaled)[0]
prediction = le.inverse_transform([pred_idx])[0]

print(f"Prediction: {prediction}")
print(f"Probabilities: {dict(zip(le.classes_, proba))}")
```

### Rust (integracja z botem)
Model należy zintegrować jako serwis API (Python Flask/FastAPI) lub konwertować do ONNX.

---

## 📜 Skrypty

| Skrypt | Opis |
|--------|------|
| `download_huggingface.py` | Pobiera dane z HuggingFace |
| `process_real_data.py` | Przetwarza surowe dane do formatu ML |
| `compile_dataset.py` | Kompiluje dane z wielu źródeł |
| `train_production_model.py` | Trenuje finalny model produkcyjny |
| `train_advanced_model.py` | Trening z hiperparametrami |
| `fetch_historical_data.py` | Generuje dane syntetyczne |

---

## 📈 Dystrybucja Danych

### Dataset Produkcyjny (35,000 próbek)
- **rug**: 33,149 (94.7%)
- **pump**: 740 (2.1%)
- **timeout**: 610 (1.7%)
- **neutral**: 501 (1.4%)

### Źródła
- **HuggingFace Real**: 30,000 próbek (85.7%)
- **Synthetic**: 5,000 próbek (14.3%)

---

## 🔧 Wymagania

```bash
pip install pandas numpy scikit-learn datasets requests pyarrow
```

### Opcjonalne (dla dodatkowych źródeł)
```bash
pip install kaggle  # Wymaga ~/.kaggle/kaggle.json
pip install xgboost lightgbm  # Zaawansowane modele
```

---

## 📞 Następne Kroki

1. **Dodaj klucz Kaggle** - Pobierz dane z konkursów Kaggle
2. **Eksportuj z Dune** - Dodaj eksporty CSV z dashboardów
3. **Integracja z botem** - Stwórz API endpoint dla predykcji
4. **Re-trenuj model** - Z nowymi danymi regularnie (weekly)

---

*Wygenerowano: 2025-01-31*
*Model Version: 3.0-production*
*Dataset: HuggingFace + Synthetic*
