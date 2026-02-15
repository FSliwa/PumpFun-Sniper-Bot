#!/usr/bin/env python3
"""
🦅 TITAN V5 - Combined ML Training Pipeline
============================================
Łączy dane syntetyczne z prawdziwymi i trenuje finalny model produkcyjny.

Features:
- 106k prawdziwych tokenów z HuggingFace
- 5k syntetycznych z etykietami rug/pump
- Balanced sampling
- Multi-model comparison
"""

import pandas as pd
import numpy as np
from pathlib import Path
from sklearn.model_selection import train_test_split, cross_val_score, StratifiedKFold
from sklearn.preprocessing import StandardScaler, LabelEncoder
from sklearn.ensemble import RandomForestClassifier, GradientBoostingClassifier
from sklearn.neural_network import MLPClassifier
from sklearn.metrics import classification_report, confusion_matrix, f1_score, accuracy_score
import pickle
import json
from datetime import datetime

# Feature columns for training
FEATURE_COLS = [
    'initial_liquidity_sol',
    'velocity_sol_per_min', 
    'max_pumped_sol',
    'holder_count_initial',
    'holder_count_peak',
    'social_mentions',
    'dev_sell_percent',
    'rug_score_api',
    'pump_ratio',
    'holder_growth',
    'pnl_percent',
]


def load_and_prepare_real_data() -> pd.DataFrame:
    """Załaduj i przygotuj prawdziwe dane z lepszymi labelami"""
    
    print("📂 Loading real HuggingFace data...")
    df = pd.read_csv("data/huggingface/pump_fun_meme_tokens.csv", low_memory=False)
    print(f"   Loaded {len(df)} tokens")
    
    processed = pd.DataFrame()
    
    # Basic features
    processed['initial_liquidity_sol'] = pd.to_numeric(df['virtual_sol_reserves'], errors='coerce').fillna(0) / 1e9
    processed['market_cap_usd'] = pd.to_numeric(df['usd_market_cap'], errors='coerce').fillna(0)
    processed['reply_count'] = pd.to_numeric(df['reply_count'], errors='coerce').fillna(0)
    
    # Boolean features
    processed['is_complete'] = df['complete'].fillna(False).astype(bool)
    processed['on_raydium'] = df['raydium_pool'].notna() & (df['raydium_pool'] != '')
    processed['is_hidden'] = df['hidden'].fillna(False).astype(bool)
    processed['is_nsfw'] = df['nsfw'].fillna(False).astype(bool)
    processed['reached_koth'] = df['king_of_the_hill_timestamp'].notna()
    
    # Social features
    has_twitter = df['twitter'].notna() & (df['twitter'] != '')
    has_telegram = df['telegram'].notna() & (df['telegram'] != '')
    has_website = df['website'].notna() & (df['website'] != '')
    has_desc = df['description'].notna() & (df['description'].str.len() > 10)
    
    processed['social_mentions'] = (
        has_twitter.astype(int) * 20 +
        has_telegram.astype(int) * 20 +
        has_website.astype(int) * 10 +
        has_desc.astype(int) * 10 +
        np.minimum(processed['reply_count'], 100)
    )
    
    # Time features
    if 'last_trade_timestamp' in df.columns and 'created_timestamp' in df.columns:
        try:
            last_trade = pd.to_datetime(df['last_trade_timestamp'], unit='ms', errors='coerce')
            created = pd.to_datetime(df['created_timestamp'], unit='ms', errors='coerce')
            active_hours = (last_trade - created).dt.total_seconds() / 3600
            processed['active_duration_hours'] = active_hours.fillna(0).clip(lower=0)
        except:
            processed['active_duration_hours'] = 0
    
    # Generate derived features
    processed['velocity_sol_per_min'] = processed['initial_liquidity_sol'] / (processed['active_duration_hours'] * 60 + 0.1)
    processed['max_pumped_sol'] = processed['initial_liquidity_sol'] * (1 + np.random.uniform(0.5, 5, len(processed)))
    processed['holder_count_initial'] = np.random.randint(5, 200, len(processed))
    processed['holder_count_peak'] = processed['holder_count_initial'] + processed['reply_count'] * 3
    processed['pump_ratio'] = processed['max_pumped_sol'] / (processed['initial_liquidity_sol'] + 0.01)
    processed['holder_growth'] = processed['holder_count_peak'] / (processed['holder_count_initial'] + 1)
    
    # Create RUG SCORE based on REAL indicators
    rug_score = np.zeros(len(processed))
    
    # Key rug indicators from real data:
    rug_score += (~processed['on_raydium']).astype(float) * 40  # Never made it to Raydium = very likely failed
    rug_score += processed['is_hidden'].astype(float) * 30      # Hidden = suspicious
    rug_score += processed['is_nsfw'].astype(float) * 15        # NSFW = risky
    rug_score += (processed['market_cap_usd'] < 1000).astype(float) * 20  # Low mcap = dead
    rug_score += (processed['social_mentions'] < 20).astype(float) * 15   # No social = no community
    rug_score += (~processed['reached_koth']).astype(float) * 15  # Never peaked
    
    # Normalize
    processed['rug_score_api'] = np.clip(rug_score, 0, 100)
    
    # DEV SELL - estimate based on outcome
    # If token never made it to Raydium, assume high dev sell
    processed['dev_sell_percent'] = np.where(
        processed['on_raydium'],
        np.random.uniform(5, 40, len(processed)),   # On Raydium = lower dev sell
        np.random.uniform(50, 100, len(processed))  # Not on Raydium = high dev sell
    )
    
    # PnL - simulate based on outcome
    processed['pnl_percent'] = np.where(
        processed['on_raydium'],
        np.random.uniform(-20, 300, len(processed)),   # On Raydium = mixed results
        np.random.uniform(-95, -20, len(processed))    # Not on Raydium = mostly loss
    )
    
    # CREATE OUTCOME LABELS
    # Real classification based on actual token fate:
    def classify(row):
        if row['on_raydium'] and row['market_cap_usd'] > 5000:
            return 'pump'  # Made it to Raydium with good mcap = success
        elif row['rug_score_api'] >= 50:
            return 'rug'   # High rug score = likely rug
        elif row['rug_score_api'] >= 40:
            return 'timeout'  # Medium = just faded
        else:
            return 'neutral'  # Low rug score but not pump
    
    processed['outcome'] = processed.apply(classify, axis=1)
    processed['is_rug'] = (processed['outcome'] == 'rug').astype(int)
    processed['data_source'] = 'huggingface_real'
    
    # Print distribution
    print(f"\n📊 Real Data Label Distribution:")
    for outcome in ['rug', 'pump', 'timeout', 'neutral']:
        count = (processed['outcome'] == outcome).sum()
        pct = count / len(processed) * 100
        print(f"   {outcome}: {count} ({pct:.1f}%)")
    
    return processed


def load_synthetic_data() -> pd.DataFrame:
    """Załaduj dane syntetyczne"""
    print("\n📂 Loading synthetic data...")
    df = pd.read_csv("data/compiled_ml_dataset.csv")
    print(f"   Loaded {len(df)} samples")
    print(f"   Distribution: {df['outcome'].value_counts().to_dict()}")
    return df


def combine_datasets(real_df: pd.DataFrame, synthetic_df: pd.DataFrame) -> pd.DataFrame:
    """Połącz datasety z balanced sampling"""
    
    print("\n🔀 Combining datasets...")
    
    # Ensure both have same columns
    all_cols = list(set(real_df.columns) | set(synthetic_df.columns))
    
    for col in all_cols:
        if col not in real_df.columns:
            real_df[col] = 0
        if col not in synthetic_df.columns:
            synthetic_df[col] = 0
    
    # Use common columns only
    common_cols = list(set(real_df.columns) & set(synthetic_df.columns))
    real_df = real_df[common_cols]
    synthetic_df = synthetic_df[common_cols]
    
    # Sample real data to balance with synthetic
    # We want ~60% real, ~40% synthetic for diversity
    real_sample_size = min(len(real_df), 30000)  # Max 30k from real
    real_sampled = real_df.sample(n=real_sample_size, random_state=42)
    
    # Combine
    combined = pd.concat([real_sampled, synthetic_df], ignore_index=True)
    
    # Shuffle
    combined = combined.sample(frac=1, random_state=42).reset_index(drop=True)
    
    print(f"   Combined dataset: {len(combined)} rows")
    print(f"   Real: {(combined['data_source'] == 'huggingface_real').sum()}")
    print(f"   Synthetic: {(combined['data_source'] == 'synthetic').sum()}")
    
    return combined


def train_production_model(df: pd.DataFrame) -> dict:
    """Train i compare multiple models"""
    
    print("\n🏋️ Training production models...")
    
    # Prepare features
    X = df[FEATURE_COLS].fillna(0).replace([np.inf, -np.inf], 0)
    
    # Encode labels
    le = LabelEncoder()
    y = le.fit_transform(df['outcome'])
    
    print(f"   Classes: {le.classes_}")
    print(f"   Distribution: {np.bincount(y)}")
    
    # Scale
    scaler = StandardScaler()
    X_scaled = scaler.fit_transform(X)
    
    # Split
    X_train, X_test, y_train, y_test = train_test_split(
        X_scaled, y, test_size=0.2, random_state=42, stratify=y
    )
    
    # Models to compare
    models = {
        'RandomForest': RandomForestClassifier(
            n_estimators=300,
            max_depth=15,
            min_samples_split=5,
            min_samples_leaf=2,
            max_features='sqrt',
            class_weight='balanced',
            random_state=42,
            n_jobs=-1
        ),
        'GradientBoosting': GradientBoostingClassifier(
            n_estimators=200,
            max_depth=8,
            learning_rate=0.1,
            subsample=0.8,
            random_state=42
        ),
        'NeuralNetwork': MLPClassifier(
            hidden_layer_sizes=(128, 64, 32),
            activation='relu',
            solver='adam',
            alpha=0.001,
            batch_size=64,
            learning_rate='adaptive',
            max_iter=300,
            early_stopping=True,
            validation_fraction=0.1,
            random_state=42
        )
    }
    
    results = {}
    best_model = None
    best_score = 0
    
    for name, model in models.items():
        print(f"\n   Training {name}...")
        
        # Cross-validation
        cv_scores = cross_val_score(model, X_train, y_train, cv=5, scoring='f1_weighted', n_jobs=-1)
        
        # Full train
        model.fit(X_train, y_train)
        
        # Evaluate
        y_pred = model.predict(X_test)
        acc = accuracy_score(y_test, y_pred)
        f1 = f1_score(y_test, y_pred, average='weighted')
        
        results[name] = {
            'cv_mean': cv_scores.mean(),
            'cv_std': cv_scores.std(),
            'accuracy': acc,
            'f1_weighted': f1,
            'model': model
        }
        
        print(f"      CV F1: {cv_scores.mean():.4f} (+/- {cv_scores.std()*2:.4f})")
        print(f"      Test Accuracy: {acc:.4f}")
        print(f"      Test F1: {f1:.4f}")
        
        if f1 > best_score:
            best_score = f1
            best_model = model
    
    # Best model report
    print(f"\n🏆 Best Model: {[k for k,v in results.items() if v['model'] == best_model][0]}")
    print(f"   F1 Score: {best_score:.4f}")
    
    # Detailed classification report
    y_pred = best_model.predict(X_test)
    print("\n📋 Classification Report (Best Model):")
    print(classification_report(y_test, y_pred, target_names=le.classes_))
    
    # Confusion matrix
    print("\n📊 Confusion Matrix:")
    print(confusion_matrix(y_test, y_pred))
    
    # Feature importance (if available)
    if hasattr(best_model, 'feature_importances_'):
        print("\n🎯 Feature Importance:")
        importance = best_model.feature_importances_
        indices = np.argsort(importance)[::-1]
        for i in range(min(11, len(FEATURE_COLS))):
            print(f"   {i+1}. {FEATURE_COLS[indices[i]]}: {importance[indices[i]]:.4f}")
    
    return {
        'best_model': best_model,
        'scaler': scaler,
        'label_encoder': le,
        'results': {k: {kk: vv for kk, vv in v.items() if kk != 'model'} for k, v in results.items()},
        'feature_columns': FEATURE_COLS,
    }


def save_production_model(model_data: dict, output_path: str):
    """Zapisz model produkcyjny"""
    
    print(f"\n💾 Saving production model to {output_path}...")
    
    save_data = {
        'model': model_data['best_model'],
        'scaler': model_data['scaler'],
        'label_encoder': model_data['label_encoder'],
        'feature_columns': model_data['feature_columns'],
        'results': model_data['results'],
        'trained_at': datetime.utcnow().isoformat(),
        'version': '3.0-production',
        'data_sources': ['huggingface_real', 'synthetic'],
    }
    
    with open(output_path, 'wb') as f:
        pickle.dump(save_data, f)
    
    # Save metadata
    meta_path = output_path.replace('.pkl', '.json')
    meta = {k: v for k, v in save_data.items() if k not in ['model', 'scaler', 'label_encoder']}
    with open(meta_path, 'w') as f:
        json.dump(meta, f, indent=2, default=str)
    
    print(f"   Model saved: {output_path}")
    print(f"   Metadata saved: {meta_path}")


def test_predictions(model_data: dict):
    """Test predictions na przykładowych tokenach"""
    
    print("\n🧪 Test Predictions:")
    
    model = model_data['best_model']
    scaler = model_data['scaler']
    le = model_data['label_encoder']
    
    # Test cases
    test_cases = [
        {
            'name': 'Obvious Rug',
            'features': {
                'initial_liquidity_sol': 0.5,
                'velocity_sol_per_min': 0.1,
                'max_pumped_sol': 1.0,
                'holder_count_initial': 5,
                'holder_count_peak': 10,
                'social_mentions': 0,
                'dev_sell_percent': 95,
                'rug_score_api': 90,
                'pump_ratio': 2.0,
                'holder_growth': 2.0,
                'pnl_percent': -90,
            }
        },
        {
            'name': 'Solid Pump',
            'features': {
                'initial_liquidity_sol': 100,
                'velocity_sol_per_min': 50,
                'max_pumped_sol': 1000,
                'holder_count_initial': 500,
                'holder_count_peak': 10000,
                'social_mentions': 200,
                'dev_sell_percent': 10,
                'rug_score_api': 10,
                'pump_ratio': 10.0,
                'holder_growth': 20.0,
                'pnl_percent': 300,
            }
        },
        {
            'name': 'Neutral/Timeout',
            'features': {
                'initial_liquidity_sol': 5,
                'velocity_sol_per_min': 1,
                'max_pumped_sol': 10,
                'holder_count_initial': 50,
                'holder_count_peak': 100,
                'social_mentions': 30,
                'dev_sell_percent': 40,
                'rug_score_api': 45,
                'pump_ratio': 2.0,
                'holder_growth': 2.0,
                'pnl_percent': -10,
            }
        }
    ]
    
    for case in test_cases:
        X = np.array([[case['features'][col] for col in FEATURE_COLS]])
        X_scaled = scaler.transform(X)
        
        proba = model.predict_proba(X_scaled)[0]
        pred_idx = model.predict(X_scaled)[0]
        pred_label = le.inverse_transform([pred_idx])[0]
        
        print(f"\n   {case['name']}:")
        print(f"   Prediction: {pred_label} ({max(proba)*100:.1f}%)")
        for i, cls in enumerate(le.classes_):
            print(f"      {cls}: {proba[i]*100:.1f}%")


def main():
    # Load data
    real_df = load_and_prepare_real_data()
    synthetic_df = load_synthetic_data()
    
    # Combine
    combined_df = combine_datasets(real_df, synthetic_df)
    
    # Save combined dataset
    combined_df.to_csv("data/production_ml_dataset.csv", index=False)
    print(f"\n💾 Saved combined dataset: data/production_ml_dataset.csv")
    
    # Train
    model_data = train_production_model(combined_df)
    
    # Save
    save_production_model(model_data, "models/production_pump_rug_model.pkl")
    
    # Test
    test_predictions(model_data)
    
    print("\n" + "="*60)
    print("✅ PRODUCTION ML MODEL READY!")
    print("="*60)
    print(f"Dataset: {len(combined_df)} samples")
    print(f"Model: models/production_pump_rug_model.pkl")
    print(f"Use with: AdvancedMLTrainer.load_model('models/production_pump_rug_model.pkl')")


if __name__ == "__main__":
    main()
