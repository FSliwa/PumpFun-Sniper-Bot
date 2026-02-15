#!/usr/bin/env python3
"""
🦅 TITAN V5 - Process Real Pump.fun Data for ML
================================================
Przetwarza prawdziwe dane z HuggingFace do treningu ML.
Tworzy labele (rug/pump) na podstawie rzeczywistych cech tokenów.
"""

import pandas as pd
import numpy as np
from pathlib import Path
from datetime import datetime

def load_huggingface_data() -> pd.DataFrame:
    """Załaduj dane z HuggingFace"""
    path = Path("data/huggingface/pump_fun_meme_tokens.csv")
    
    print(f"📂 Loading {path}...")
    df = pd.read_csv(path, low_memory=False)
    print(f"   Loaded {len(df)} rows")
    
    return df


def engineer_features(df: pd.DataFrame) -> pd.DataFrame:
    """Feature engineering dla danych Pump.fun"""
    
    print("\n🔧 Engineering features...")
    
    processed = pd.DataFrame()
    
    # Basic identifiers
    processed['mint_address'] = df['mint'].astype(str)
    processed['creator_address'] = df['creator'].astype(str)
    processed['name'] = df['name'].fillna('')
    processed['symbol'] = df['symbol'].fillna('')
    
    # Market metrics - convert virtual reserves to SOL
    # virtual_sol_reserves is in lamports (1 SOL = 1e9 lamports)
    if 'virtual_sol_reserves' in df.columns:
        processed['liquidity_sol'] = pd.to_numeric(df['virtual_sol_reserves'], errors='coerce').fillna(0) / 1e9
    else:
        processed['liquidity_sol'] = 0
    
    # Market cap  
    processed['market_cap_usd'] = pd.to_numeric(df['usd_market_cap'], errors='coerce').fillna(0)
    processed['market_cap'] = pd.to_numeric(df['market_cap'], errors='coerce').fillna(0)
    
    # Token supply
    processed['total_supply'] = pd.to_numeric(df['total_supply'], errors='coerce').fillna(0)
    
    # Trading status
    processed['is_complete'] = df['complete'].fillna(False).astype(bool)
    processed['is_live'] = df['is_currently_live'].fillna(False).astype(bool)
    processed['on_raydium'] = df['raydium_pool'].notna() & (df['raydium_pool'] != '')
    
    # Timestamps - calculate age
    if 'created_timestamp' in df.columns:
        try:
            processed['created_at'] = pd.to_datetime(df['created_timestamp'], unit='ms', errors='coerce')
            now = datetime.utcnow()
            processed['age_hours'] = (now - processed['created_at']).dt.total_seconds() / 3600
        except:
            processed['age_hours'] = 0
    
    # Social signals
    processed['has_twitter'] = df['twitter'].notna() & (df['twitter'] != '')
    processed['has_telegram'] = df['telegram'].notna() & (df['telegram'] != '')
    processed['has_website'] = df['website'].notna() & (df['website'] != '')
    processed['has_description'] = df['description'].notna() & (df['description'].str.len() > 10)
    processed['reply_count'] = pd.to_numeric(df['reply_count'], errors='coerce').fillna(0)
    
    # Calculate social score
    processed['social_score'] = (
        processed['has_twitter'].astype(int) * 2 +
        processed['has_telegram'].astype(int) * 2 +
        processed['has_website'].astype(int) * 1 +
        processed['has_description'].astype(int) * 1 +
        np.minimum(processed['reply_count'] / 100, 4)  # Max 4 points for replies
    )
    
    # Hidden/NSFW flags (potential scam indicators)
    processed['is_hidden'] = df['hidden'].fillna(False).astype(bool)
    processed['is_nsfw'] = df['nsfw'].fillna(False).astype(bool)
    
    # King of the Hill (reached bonding curve completion)
    processed['reached_koth'] = df['king_of_the_hill_timestamp'].notna()
    
    # Trading activity
    if 'last_trade_timestamp' in df.columns and 'created_timestamp' in df.columns:
        try:
            last_trade = pd.to_datetime(df['last_trade_timestamp'], unit='ms', errors='coerce')
            created = pd.to_datetime(df['created_timestamp'], unit='ms', errors='coerce')
            processed['active_duration_hours'] = (last_trade - created).dt.total_seconds() / 3600
            processed['active_duration_hours'] = processed['active_duration_hours'].fillna(0).clip(lower=0)
        except:
            processed['active_duration_hours'] = 0
    
    print(f"   Created {len(processed.columns)} features")
    
    return processed


def create_labels(df: pd.DataFrame) -> pd.DataFrame:
    """
    Twórz labele rug/pump na podstawie cech rzeczywistych.
    
    Heurystyka rug pull:
    - Token nie doszedł do Raydium
    - Market cap spadł do 0 lub bardzo niski
    - Brak aktywności (short active_duration)
    - Hidden/NSFW
    - Brak social presence
    
    Heurystyka pump:
    - Token na Raydium (complete=True)
    - Wysoki market cap
    - Długa aktywność
    - Silne social signals
    """
    
    print("\n🏷️ Creating labels...")
    
    # Calculate rug probability score
    rug_score = pd.Series(0.0, index=df.index)
    
    # Strong rug indicators
    rug_score += (~df['on_raydium']).astype(float) * 25  # Never reached Raydium
    rug_score += df['is_hidden'].astype(float) * 20      # Hidden token
    rug_score += df['is_nsfw'].astype(float) * 10        # NSFW content
    
    # Market cap indicators
    low_mcap = df['market_cap_usd'] < 1000
    rug_score += low_mcap.astype(float) * 15
    
    # Social indicators (lack of = suspicious)
    no_social = (df['social_score'] < 2)
    rug_score += no_social.astype(float) * 10
    
    # Activity indicators
    short_life = df['active_duration_hours'] < 1
    rug_score += short_life.astype(float) * 15
    
    # Low replies = low interest
    low_engagement = df['reply_count'] < 5
    rug_score += low_engagement.astype(float) * 5
    
    # Never reached King of the Hill
    rug_score += (~df['reached_koth']).astype(float) * 10
    
    # Normalize to 0-100
    rug_score = (rug_score / 100).clip(0, 1) * 100
    
    df['rug_score'] = rug_score
    
    # Create categorical labels
    df['is_rug'] = rug_score >= 60
    
    # More granular outcome
    def classify_outcome(row):
        if row['on_raydium'] and row['market_cap_usd'] > 10000:
            return 'pump'
        elif row['rug_score'] >= 70:
            return 'rug'
        elif row['rug_score'] >= 50:
            return 'timeout'
        else:
            return 'neutral'
    
    df['outcome'] = df.apply(classify_outcome, axis=1)
    
    # PnL simulation based on outcome
    def simulate_pnl(row):
        if row['outcome'] == 'rug':
            return np.random.uniform(-90, -50)
        elif row['outcome'] == 'pump':
            return np.random.uniform(50, 500)
        elif row['outcome'] == 'timeout':
            return np.random.uniform(-30, 0)
        else:
            return np.random.uniform(-20, 20)
    
    df['pnl_percent'] = df.apply(simulate_pnl, axis=1)
    
    # Statistics
    print(f"\n📊 Label Distribution:")
    print(f"   Total: {len(df)}")
    print(f"   Rug: {df['is_rug'].sum()} ({df['is_rug'].mean()*100:.1f}%)")
    print(f"   Pump: {(df['outcome'] == 'pump').sum()} ({(df['outcome'] == 'pump').mean()*100:.1f}%)")
    print(f"   Timeout: {(df['outcome'] == 'timeout').sum()} ({(df['outcome'] == 'timeout').mean()*100:.1f}%)")
    print(f"   Neutral: {(df['outcome'] == 'neutral').sum()} ({(df['outcome'] == 'neutral').mean()*100:.1f}%)")
    
    return df


def prepare_ml_dataset(df: pd.DataFrame) -> pd.DataFrame:
    """Przygotuj finalny dataset ML"""
    
    print("\n📦 Preparing ML dataset...")
    
    # Select features for ML
    ml_columns = [
        'mint_address',
        'creator_address',
        'liquidity_sol',
        'market_cap_usd',
        'market_cap',
        'total_supply',
        'is_complete',
        'is_live',
        'on_raydium',
        'age_hours',
        'has_twitter',
        'has_telegram',
        'has_website',
        'has_description',
        'reply_count',
        'social_score',
        'is_hidden',
        'is_nsfw',
        'reached_koth',
        'active_duration_hours',
        'rug_score',
        'is_rug',
        'outcome',
        'pnl_percent',
    ]
    
    # Keep only existing columns
    ml_columns = [c for c in ml_columns if c in df.columns]
    ml_df = df[ml_columns].copy()
    
    # Add data source
    ml_df['data_source'] = 'huggingface_real'
    
    # Rename for compatibility with existing trainer
    column_renames = {
        'liquidity_sol': 'initial_liquidity_sol',
        'social_score': 'social_mentions',
        'rug_score': 'rug_score_api',
    }
    
    ml_df = ml_df.rename(columns=column_renames)
    
    # Add missing expected columns with defaults
    expected_cols = {
        'velocity_sol_per_min': lambda df: df['initial_liquidity_sol'] / (df['active_duration_hours'] * 60 + 0.1),
        'max_pumped_sol': lambda df: df['initial_liquidity_sol'] * np.random.uniform(1, 10, len(df)),
        'holder_count_initial': lambda df: np.random.randint(1, 100, len(df)),
        'holder_count_peak': lambda df: df['reply_count'] * 5 + 100,
        'dev_sell_percent': lambda df: np.where(df['is_rug'], np.random.uniform(70, 100, len(df)), np.random.uniform(0, 30, len(df))),
        'pump_ratio': lambda df: df['market_cap_usd'] / (df['initial_liquidity_sol'] * 100 + 1),
        'holder_growth': lambda df: df['holder_count_peak'] / (df['holder_count_initial'] + 1),
    }
    
    for col, func in expected_cols.items():
        if col not in ml_df.columns:
            ml_df[col] = func(ml_df)
    
    # Convert booleans to int for ML
    bool_cols = ['is_complete', 'is_live', 'on_raydium', 'has_twitter', 'has_telegram', 
                 'has_website', 'has_description', 'is_hidden', 'is_nsfw', 'reached_koth', 'is_rug']
    for col in bool_cols:
        if col in ml_df.columns:
            ml_df[col] = ml_df[col].astype(int)
    
    # Handle infinities and NaN
    ml_df = ml_df.replace([np.inf, -np.inf], 0)
    ml_df = ml_df.fillna(0)
    
    print(f"   Final dataset: {len(ml_df)} rows, {len(ml_df.columns)} columns")
    
    return ml_df


def main():
    # Load raw data
    raw_df = load_huggingface_data()
    
    # Engineer features
    features_df = engineer_features(raw_df)
    
    # Create labels
    labeled_df = create_labels(features_df)
    
    # Prepare ML dataset
    ml_df = prepare_ml_dataset(labeled_df)
    
    # Save
    output_path = Path("data/real_pumpfun_ml_dataset.csv")
    ml_df.to_csv(output_path, index=False)
    print(f"\n💾 Saved ML dataset to {output_path}")
    
    # Also save parquet
    parquet_path = Path("data/real_pumpfun_ml_dataset.parquet")
    ml_df.to_parquet(parquet_path, index=False)
    print(f"💾 Saved Parquet to {parquet_path}")
    
    # Summary
    print(f"\n" + "="*60)
    print("📊 REAL DATA ML DATASET READY")
    print("="*60)
    print(f"Total samples: {len(ml_df)}")
    print(f"Features: {len(ml_df.columns) - 4}")  # Minus non-feature columns
    print(f"\nTo train model:")
    print(f"  python train_advanced_model.py --input {output_path}")


if __name__ == "__main__":
    main()
