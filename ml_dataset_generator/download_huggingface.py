#!/usr/bin/env python3
"""
🦅 Download Pump.fun Meme Token Dataset from HuggingFace
========================================================
Pobiera dataset bezpośrednio z URL CSV (bez parsowania)
"""

import os
import pandas as pd
import requests
from pathlib import Path

def download_hf_dataset():
    """Pobierz dataset bezpośrednio z HuggingFace"""
    
    # Direct URL to CSV file on HuggingFace
    url = "https://huggingface.co/datasets/muhammetakkurt/pump-fun-meme-token-dataset/resolve/main/pump_fun_memetoken_dataset.csv"
    
    output_dir = Path("data/huggingface")
    output_dir.mkdir(parents=True, exist_ok=True)
    output_path = output_dir / "pump_fun_meme_tokens.csv"
    
    print(f"📥 Downloading from HuggingFace...")
    print(f"   URL: {url}")
    
    # Download with streaming
    response = requests.get(url, stream=True)
    
    if response.status_code == 200:
        total_size = int(response.headers.get('content-length', 0))
        print(f"   Size: {total_size / 1024 / 1024:.2f} MB")
        
        with open(output_path, 'wb') as f:
            downloaded = 0
            for chunk in response.iter_content(chunk_size=8192):
                f.write(chunk)
                downloaded += len(chunk)
                if total_size > 0:
                    pct = (downloaded / total_size) * 100
                    print(f"\r   Progress: {pct:.1f}%", end="", flush=True)
        
        print(f"\n✅ Downloaded to {output_path}")
        
        # Load and analyze
        df = pd.read_csv(output_path)
        print(f"\n📊 Dataset Statistics:")
        print(f"   Rows: {len(df)}")
        print(f"   Columns: {list(df.columns)}")
        print(f"\n   First 5 rows:")
        print(df.head())
        
        return df
    else:
        print(f"❌ Download failed: {response.status_code}")
        return None


def process_hf_dataset(df: pd.DataFrame) -> pd.DataFrame:
    """Przetwórz dataset do formatu treningowego"""
    
    print("\n🔧 Processing dataset...")
    
    # Map columns to our format
    processed = pd.DataFrame()
    
    # Common mappings from Pump.fun datasets
    column_mappings = {
        'mint': 'mint_address',
        'address': 'mint_address',
        'token_address': 'mint_address',
        'creator': 'creator_address',
        'deployer': 'creator_address',
        'liquidity': 'initial_liquidity_sol',
        'liquidity_sol': 'initial_liquidity_sol',
        'initial_liq': 'initial_liquidity_sol',
        'volume': 'max_pumped_sol',
        'volume_sol': 'max_pumped_sol',
        'holders': 'holder_count_peak',
        'holder_count': 'holder_count_peak',
        'num_holders': 'holder_count_peak',
        'dev_sold': 'dev_sell_percent',
        'dev_sell': 'dev_sell_percent',
        'is_rug': 'is_rug',
        'rug': 'is_rug',
        'rugged': 'is_rug',
        'rug_pulled': 'is_rug',
    }
    
    for old_col, new_col in column_mappings.items():
        if old_col in df.columns and new_col not in processed.columns:
            processed[new_col] = df[old_col]
    
    # Add original columns that don't need mapping
    for col in df.columns:
        if col not in column_mappings and col not in processed.columns:
            processed[col] = df[col]
    
    # Add calculated features if possible
    if 'initial_liquidity_sol' in processed.columns and 'max_pumped_sol' in processed.columns:
        processed['pump_ratio'] = processed['max_pumped_sol'] / (processed['initial_liquidity_sol'] + 0.01)
    
    # Create outcome if is_rug exists
    if 'is_rug' in processed.columns:
        processed['outcome'] = processed['is_rug'].apply(
            lambda x: 'rug' if x else 'pump'
        )
    
    # Add data source
    processed['data_source'] = 'huggingface'
    
    print(f"✅ Processed {len(processed)} rows")
    print(f"   Columns: {list(processed.columns)}")
    
    return processed


if __name__ == "__main__":
    df = download_hf_dataset()
    
    if df is not None:
        processed = process_hf_dataset(df)
        
        # Save processed
        output_path = Path("data/huggingface_processed.csv")
        processed.to_csv(output_path, index=False)
        print(f"\n💾 Saved processed data to {output_path}")
