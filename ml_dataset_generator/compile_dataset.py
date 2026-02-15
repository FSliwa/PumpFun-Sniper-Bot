#!/usr/bin/env python3
"""
🦅 TITAN V5 - Open Source Dataset Compiler
==========================================
Kompiluje dane z wielu źródeł open-source do treningu ML.

Źródła:
1. Kaggle - Solana Skill Sprint: Rug Pull Detection
2. Kaggle - Pump Fun API Solana Tokens Info
3. Hugging Face - pump-fun-meme-token-dataset
4. Dune Analytics exports
5. Synthetic data (fallback)

Użycie:
    python compile_dataset.py --kaggle-key YOUR_KEY --output compiled_dataset.csv
"""

import os
import sys
import json
import asyncio
import argparse
from pathlib import Path
from datetime import datetime
from typing import List, Dict, Optional
import warnings
warnings.filterwarnings('ignore')

import pandas as pd
import numpy as np

# Try to import optional dependencies
try:
    from datasets import load_dataset
    HAS_HF = True
except ImportError:
    HAS_HF = False
    print("⚠️ Install datasets: pip install datasets")

try:
    import kaggle
    HAS_KAGGLE = True
except (ImportError, OSError):
    HAS_KAGGLE = False
    print("⚠️ Kaggle API not available (missing kaggle.json). Using other sources.")


class DatasetCompiler:
    """Kompilator datasetów z wielu źródeł"""
    
    def __init__(self, data_dir: str = "data"):
        self.data_dir = Path(data_dir)
        self.data_dir.mkdir(parents=True, exist_ok=True)
        self.dataframes = {}
        
    # ========================================
    # SOURCE 1: Hugging Face Dataset
    # ========================================
    
    def load_huggingface_dataset(self) -> Optional[pd.DataFrame]:
        """Pobierz dataset z Hugging Face"""
        print("\n📥 SOURCE 1: Hugging Face - pump-fun-meme-token-dataset")
        print("-" * 50)
        
        if not HAS_HF:
            print("  ❌ datasets library not installed")
            return None
            
        try:
            print("  Loading from huggingface.co...")
            ds = load_dataset("muhammetakkurt/pump-fun-meme-token-dataset")
            
            # Convert to DataFrame
            if 'train' in ds:
                df = pd.DataFrame(ds['train'])
            else:
                df = pd.DataFrame(ds)
            
            print(f"  ✅ Loaded {len(df)} rows from Hugging Face")
            print(f"  Columns: {list(df.columns)[:10]}...")
            
            # Standardize column names
            df = self._standardize_hf_columns(df)
            
            self.dataframes['huggingface'] = df
            return df
            
        except Exception as e:
            print(f"  ❌ Error loading HF dataset: {e}")
            return None
    
    def _standardize_hf_columns(self, df: pd.DataFrame) -> pd.DataFrame:
        """Standaryzuj kolumny z Hugging Face"""
        column_mapping = {
            'address': 'mint_address',
            'token_address': 'mint_address',
            'mint': 'mint_address',
            'creator': 'creator_address',
            'deployer': 'creator_address',
            'liquidity': 'initial_liquidity_sol',
            'volume': 'volume_24h',
            'price': 'price_usd',
            'holders': 'holder_count_initial',
            'created_at': 'launch_timestamp',
            'timestamp': 'launch_timestamp',
        }
        
        df = df.rename(columns={k: v for k, v in column_mapping.items() if k in df.columns})
        df['data_source'] = 'huggingface'
        
        return df
    
    # ========================================
    # SOURCE 2: Kaggle Datasets
    # ========================================
    
    def download_kaggle_datasets(self) -> List[pd.DataFrame]:
        """Pobierz datasety z Kaggle"""
        print("\n📥 SOURCE 2: Kaggle Datasets")
        print("-" * 50)
        
        if not HAS_KAGGLE:
            print("  ❌ kaggle library not installed")
            print("  📝 Manual download instructions:")
            print("     1. Go to: https://www.kaggle.com/competitions/sss-analytics-rug-pull/data")
            print("     2. Download and extract to: data/kaggle/")
            print("     3. Re-run this script")
            return []
        
        datasets = [
            # Competition dataset
            ("sss-analytics-rug-pull", "competition"),
            # Token info dataset
            ("gleb270/pump-fun-api-solana-tokens-info", "dataset"),
        ]
        
        dfs = []
        kaggle_dir = self.data_dir / "kaggle"
        kaggle_dir.mkdir(exist_ok=True)
        
        for dataset_ref, dtype in datasets:
            try:
                print(f"  Downloading: {dataset_ref}...")
                
                if dtype == "competition":
                    kaggle.api.competition_download_files(
                        dataset_ref, 
                        path=str(kaggle_dir),
                        quiet=True
                    )
                else:
                    kaggle.api.dataset_download_files(
                        dataset_ref,
                        path=str(kaggle_dir),
                        unzip=True,
                        quiet=True
                    )
                
                # Load CSV files
                for csv_file in kaggle_dir.glob("**/*.csv"):
                    df = pd.read_csv(csv_file)
                    df['data_source'] = f'kaggle_{dataset_ref.split("/")[-1]}'
                    dfs.append(df)
                    print(f"  ✅ Loaded {len(df)} rows from {csv_file.name}")
                
                # Load Parquet files
                for pq_file in kaggle_dir.glob("**/*.parquet"):
                    df = pd.read_parquet(pq_file)
                    df['data_source'] = f'kaggle_{dataset_ref.split("/")[-1]}'
                    dfs.append(df)
                    print(f"  ✅ Loaded {len(df)} rows from {pq_file.name}")
                    
            except Exception as e:
                print(f"  ⚠️ Error with {dataset_ref}: {e}")
        
        return dfs
    
    def load_local_kaggle_data(self) -> List[pd.DataFrame]:
        """Załaduj lokalnie pobrane dane Kaggle"""
        print("\n📂 Loading local Kaggle data...")
        
        kaggle_dir = self.data_dir / "kaggle"
        if not kaggle_dir.exists():
            print("  No local Kaggle data found")
            return []
        
        dfs = []
        
        for file in kaggle_dir.glob("**/*"):
            if file.suffix == '.csv':
                try:
                    df = pd.read_csv(file)
                    df['data_source'] = f'kaggle_{file.stem}'
                    dfs.append(df)
                    print(f"  ✅ Loaded {len(df)} rows from {file.name}")
                except Exception as e:
                    print(f"  ⚠️ Error loading {file.name}: {e}")
                    
            elif file.suffix == '.parquet':
                try:
                    df = pd.read_parquet(file)
                    df['data_source'] = f'kaggle_{file.stem}'
                    dfs.append(df)
                    print(f"  ✅ Loaded {len(df)} rows from {file.name}")
                except Exception as e:
                    print(f"  ⚠️ Error loading {file.name}: {e}")
        
        return dfs
    
    # ========================================
    # SOURCE 3: Dune Analytics Exports
    # ========================================
    
    def load_dune_exports(self) -> List[pd.DataFrame]:
        """Załaduj eksporty z Dune Analytics"""
        print("\n📥 SOURCE 3: Dune Analytics Exports")
        print("-" * 50)
        print("  📝 To add Dune data:")
        print("     1. Go to: https://dune.com/hashed_official/pumpdotfun")
        print("     2. Export query results as CSV")
        print("     3. Save to: data/dune/")
        
        dune_dir = self.data_dir / "dune"
        dune_dir.mkdir(exist_ok=True)
        
        dfs = []
        
        for csv_file in dune_dir.glob("*.csv"):
            try:
                df = pd.read_csv(csv_file)
                df['data_source'] = f'dune_{csv_file.stem}'
                dfs.append(df)
                print(f"  ✅ Loaded {len(df)} rows from {csv_file.name}")
            except Exception as e:
                print(f"  ⚠️ Error loading {csv_file.name}: {e}")
        
        if not dfs:
            print("  No Dune exports found in data/dune/")
        
        return dfs
    
    # ========================================
    # SOURCE 4: Synthetic Data (fallback)
    # ========================================
    
    def generate_synthetic_data(self, count: int = 5000) -> pd.DataFrame:
        """Generuj syntetyczne dane jako fallback"""
        print(f"\n🔧 SOURCE 4: Generating {count} synthetic samples...")
        print("-" * 50)
        
        np.random.seed(42)
        
        data = []
        
        for i in range(count):
            # Determine outcome first
            outcome_roll = np.random.random()
            
            if outcome_roll < 0.65:  # 65% rugs (realistic for pump.fun)
                outcome = "rug"
                is_rug = True
                initial_liq = np.random.uniform(0.5, 10)
                velocity = np.random.uniform(0, 5)
                max_pumped = np.random.uniform(initial_liq, initial_liq * 3)
                holder_count = np.random.randint(1, 100)
                dev_sell_pct = np.random.uniform(50, 100)
                rug_score = np.random.uniform(60, 100)
                pnl = np.random.uniform(-100, -30)
                
            elif outcome_roll < 0.80:  # 15% pumps
                outcome = "pump"
                is_rug = False
                initial_liq = np.random.uniform(5, 100)
                velocity = np.random.uniform(10, 100)
                max_pumped = np.random.uniform(initial_liq * 5, initial_liq * 50)
                holder_count = np.random.randint(500, 10000)
                dev_sell_pct = np.random.uniform(0, 30)
                rug_score = np.random.uniform(0, 30)
                pnl = np.random.uniform(100, 2000)
                
            elif outcome_roll < 0.90:  # 10% timeout
                outcome = "timeout"
                is_rug = False
                initial_liq = np.random.uniform(0.5, 5)
                velocity = np.random.uniform(0, 2)
                max_pumped = np.random.uniform(initial_liq, initial_liq * 1.5)
                holder_count = np.random.randint(1, 50)
                dev_sell_pct = np.random.uniform(0, 50)
                rug_score = np.random.uniform(30, 60)
                pnl = np.random.uniform(-50, 0)
                
            else:  # 10% neutral
                outcome = "neutral"
                is_rug = False
                initial_liq = np.random.uniform(2, 20)
                velocity = np.random.uniform(2, 10)
                max_pumped = np.random.uniform(initial_liq * 1.5, initial_liq * 3)
                holder_count = np.random.randint(50, 500)
                dev_sell_pct = np.random.uniform(20, 60)
                rug_score = np.random.uniform(30, 50)
                pnl = np.random.uniform(-30, 50)
            
            # Generate sample
            sample = {
                'mint_address': f"{''.join(np.random.choice(list('ABCDEFGHJKLMNPQRSTUVWXYZabcdefghjkmnpqrstuvwxyz123456789'), 44))}",
                'creator_address': f"{''.join(np.random.choice(list('ABCDEFGHJKLMNPQRSTUVWXYZabcdefghjkmnpqrstuvwxyz123456789'), 44))}",
                'launch_timestamp': datetime(2025, 1, 1) + pd.Timedelta(days=np.random.randint(0, 365)),
                'initial_liquidity_sol': round(initial_liq, 4),
                'velocity_sol_per_min': round(velocity, 4),
                'max_pumped_sol': round(max_pumped, 4),
                'holder_count_initial': holder_count,
                'holder_count_peak': holder_count + np.random.randint(0, holder_count * 2),
                'social_mentions': np.random.randint(0, 1000),
                'dev_sell_percent': round(dev_sell_pct, 2),
                'rug_score_api': round(rug_score, 2),
                'outcome': outcome,
                'pnl_percent': round(pnl, 2),
                'is_rug': is_rug,
                'data_source': 'synthetic',
            }
            
            data.append(sample)
        
        df = pd.DataFrame(data)
        
        # Print distribution
        print(f"  ✅ Generated {len(df)} samples:")
        for outcome in ['rug', 'pump', 'timeout', 'neutral']:
            count = len(df[df['outcome'] == outcome])
            print(f"     {outcome}: {count} ({count/len(df)*100:.1f}%)")
        
        self.dataframes['synthetic'] = df
        return df
    
    # ========================================
    # COMPILATION & FEATURE ENGINEERING
    # ========================================
    
    def compile_all_sources(self) -> pd.DataFrame:
        """Skompiluj wszystkie źródła w jeden dataset"""
        print("\n" + "=" * 60)
        print("🔧 COMPILING ALL DATA SOURCES")
        print("=" * 60)
        
        all_dfs = []
        
        # 1. Hugging Face
        hf_df = self.load_huggingface_dataset()
        if hf_df is not None and len(hf_df) > 0:
            all_dfs.append(hf_df)
        
        # 2. Kaggle (local)
        kaggle_dfs = self.load_local_kaggle_data()
        all_dfs.extend(kaggle_dfs)
        
        # 3. Dune exports
        dune_dfs = self.load_dune_exports()
        all_dfs.extend(dune_dfs)
        
        # 4. Synthetic (always add as baseline)
        synthetic_df = self.generate_synthetic_data(5000)
        all_dfs.append(synthetic_df)
        
        # Combine all
        print(f"\n📊 Combining {len(all_dfs)} data sources...")
        
        if not all_dfs:
            print("  ❌ No data to compile!")
            return pd.DataFrame()
        
        # Standardize columns before concat
        standardized = []
        for df in all_dfs:
            std_df = self._standardize_columns(df)
            standardized.append(std_df)
        
        combined = pd.concat(standardized, ignore_index=True)
        
        print(f"  ✅ Combined dataset: {len(combined)} rows")
        
        # Add calculated features
        combined = self._add_calculated_features(combined)
        
        # Ensure required columns exist
        combined = self._ensure_required_columns(combined)
        
        return combined
    
    def _standardize_columns(self, df: pd.DataFrame) -> pd.DataFrame:
        """Standaryzuj nazwy kolumn"""
        # Common mappings
        mappings = {
            'address': 'mint_address',
            'token_address': 'mint_address',
            'mint': 'mint_address',
            'token_mint': 'mint_address',
            
            'creator': 'creator_address',
            'deployer': 'creator_address',
            'dev_address': 'creator_address',
            
            'liquidity': 'initial_liquidity_sol',
            'initial_liq': 'initial_liquidity_sol',
            'liq_sol': 'initial_liquidity_sol',
            
            'volume': 'volume_24h',
            'volume_usd': 'volume_24h',
            
            'holders': 'holder_count_initial',
            'holder_count': 'holder_count_initial',
            
            'created_at': 'launch_timestamp',
            'timestamp': 'launch_timestamp',
            'created': 'launch_timestamp',
            
            'label': 'outcome',
            'rug_label': 'is_rug',
            'rugged': 'is_rug',
        }
        
        return df.rename(columns={k: v for k, v in mappings.items() if k in df.columns})
    
    def _add_calculated_features(self, df: pd.DataFrame) -> pd.DataFrame:
        """Dodaj obliczone features"""
        print("  Adding calculated features...")
        
        # Velocity (if we have pump data and time)
        if 'max_pumped_sol' in df.columns and 'initial_liquidity_sol' in df.columns:
            df['pump_ratio'] = df['max_pumped_sol'] / (df['initial_liquidity_sol'] + 0.001)
        
        # Holder growth
        if 'holder_count_peak' in df.columns and 'holder_count_initial' in df.columns:
            df['holder_growth'] = df['holder_count_peak'] / (df['holder_count_initial'] + 1)
        
        # Rug probability (if not present)
        if 'rug_probability' not in df.columns and 'rug_score_api' in df.columns:
            df['rug_probability'] = df['rug_score_api'] / 100.0
        
        return df
    
    def _ensure_required_columns(self, df: pd.DataFrame) -> pd.DataFrame:
        """Upewnij się, że wymagane kolumny istnieją"""
        required = [
            'mint_address',
            'initial_liquidity_sol',
            'holder_count_initial',
            'outcome',
            'is_rug',
            'data_source',
        ]
        
        for col in required:
            if col not in df.columns:
                if col == 'outcome':
                    df[col] = 'unknown'
                elif col == 'is_rug':
                    df[col] = False
                elif col in ['initial_liquidity_sol', 'holder_count_initial']:
                    df[col] = 0
                else:
                    df[col] = ''
        
        return df
    
    def save_compiled_dataset(self, df: pd.DataFrame, filename: str = "compiled_ml_dataset"):
        """Zapisz skompilowany dataset"""
        if df.empty:
            print("❌ No data to save!")
            return
        
        # CSV
        csv_path = self.data_dir / f"{filename}.csv"
        df.to_csv(csv_path, index=False)
        print(f"\n💾 Saved CSV: {csv_path} ({len(df)} rows)")
        
        # Parquet (more efficient)
        try:
            pq_path = self.data_dir / f"{filename}.parquet"
            df.to_parquet(pq_path, index=False)
            print(f"💾 Saved Parquet: {pq_path}")
        except Exception as e:
            print(f"⚠️ Parquet save failed: {e}")
        
        # Statistics
        self._print_dataset_stats(df)
    
    def _print_dataset_stats(self, df: pd.DataFrame):
        """Wyświetl statystyki datasetu"""
        print("\n" + "=" * 60)
        print("📊 COMPILED DATASET STATISTICS")
        print("=" * 60)
        
        print(f"\nTotal rows: {len(df)}")
        print(f"Total columns: {len(df.columns)}")
        
        # By source
        print("\n📁 By Data Source:")
        for source in df['data_source'].unique():
            count = len(df[df['data_source'] == source])
            print(f"   {source}: {count} ({count/len(df)*100:.1f}%)")
        
        # By outcome
        if 'outcome' in df.columns:
            print("\n🎯 By Outcome:")
            for outcome in df['outcome'].unique():
                count = len(df[df['outcome'] == outcome])
                print(f"   {outcome}: {count} ({count/len(df)*100:.1f}%)")
        
        # Rug ratio
        if 'is_rug' in df.columns:
            rug_count = df['is_rug'].sum()
            print(f"\n⚠️ Rug Ratio: {rug_count}/{len(df)} ({rug_count/len(df)*100:.1f}%)")
        
        # Numeric features
        print("\n📈 Numeric Features (mean):")
        numeric_cols = df.select_dtypes(include=[np.number]).columns
        for col in numeric_cols[:10]:
            if col not in ['is_rug']:
                print(f"   {col}: {df[col].mean():.4f}")


def main():
    parser = argparse.ArgumentParser(description="Compile ML dataset from multiple sources")
    parser.add_argument("--data-dir", type=str, default="data", help="Data directory")
    parser.add_argument("--output", type=str, default="compiled_ml_dataset", help="Output filename")
    parser.add_argument("--synthetic-count", type=int, default=5000, help="Synthetic samples count")
    
    args = parser.parse_args()
    
    compiler = DatasetCompiler(data_dir=args.data_dir)
    
    # Compile all sources
    df = compiler.compile_all_sources()
    
    # Save
    compiler.save_compiled_dataset(df, filename=args.output)
    
    print("\n✅ Dataset compilation complete!")
    print(f"   Output: {args.data_dir}/{args.output}.csv")


if __name__ == "__main__":
    main()
