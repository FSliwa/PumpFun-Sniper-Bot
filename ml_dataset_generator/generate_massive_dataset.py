#!/usr/bin/env python3
"""
🦅 TITAN V5 - Massive Dataset Generator (100M+ tokens)
======================================================
Generuje ogromny dataset syntetyczny oparty na wzorcach z prawdziwych danych.

Strategy:
1. Bazujemy na dystrybucji 106k prawdziwych tokenów z HuggingFace
2. Generujemy 100M próbek syntetycznych z realistyczną dystrybucją
3. Dodajemy szum i wariacje dla lepszej generalizacji

Użycie:
    python generate_massive_dataset.py --target 100000000
"""

import os
import sys
import argparse
import gc
from pathlib import Path
from datetime import datetime
from concurrent.futures import ProcessPoolExecutor
import multiprocessing

import pandas as pd
import numpy as np

# Feature definitions matching production model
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


class RealisticDataGenerator:
    """Generator oparty na rozkładach z prawdziwych danych"""
    
    def __init__(self, reference_data_path: str = None):
        """
        Args:
            reference_data_path: Path to real data to learn distributions from
        """
        self.reference_stats = {}
        
        if reference_data_path and Path(reference_data_path).exists():
            print(f"📊 Loading reference data from {reference_data_path}...")
            ref_df = pd.read_csv(reference_data_path, low_memory=False)
            self._learn_distributions(ref_df)
        else:
            self._use_default_distributions()
    
    def _learn_distributions(self, df: pd.DataFrame):
        """Learn statistical distributions from real data"""
        print("📈 Learning distributions from real data...")
        
        for col in FEATURE_COLS:
            if col in df.columns:
                data = df[col].dropna()
                if len(data) > 0:
                    self.reference_stats[col] = {
                        'mean': float(data.mean()),
                        'std': float(data.std()),
                        'min': float(data.min()),
                        'max': float(data.max()),
                        'median': float(data.median()),
                        'q25': float(data.quantile(0.25)),
                        'q75': float(data.quantile(0.75)),
                    }
                    print(f"   {col}: mean={self.reference_stats[col]['mean']:.2f}, std={self.reference_stats[col]['std']:.2f}")
        
        print(f"   Learned distributions for {len(self.reference_stats)} features")
    
    def _use_default_distributions(self):
        """Default distributions based on pump.fun empirical data"""
        print("📊 Using default distributions (pump.fun empirical)...")
        
        self.reference_stats = {
            'initial_liquidity_sol': {'mean': 8.0, 'std': 15.0, 'min': 0.1, 'max': 500},
            'velocity_sol_per_min': {'mean': 5.0, 'std': 20.0, 'min': 0.001, 'max': 200},
            'max_pumped_sol': {'mean': 50.0, 'std': 150.0, 'min': 0.5, 'max': 5000},
            'holder_count_initial': {'mean': 50, 'std': 100, 'min': 1, 'max': 1000},
            'holder_count_peak': {'mean': 200, 'std': 500, 'min': 5, 'max': 50000},
            'social_mentions': {'mean': 30, 'std': 80, 'min': 0, 'max': 500},
            'dev_sell_percent': {'mean': 55, 'std': 30, 'min': 0, 'max': 100},
            'rug_score_api': {'mean': 50, 'std': 25, 'min': 0, 'max': 100},
            'pump_ratio': {'mean': 5.0, 'std': 10.0, 'min': 0.5, 'max': 100},
            'holder_growth': {'mean': 4.0, 'std': 8.0, 'min': 1, 'max': 100},
            'pnl_percent': {'mean': -10, 'std': 80, 'min': -99, 'max': 1000},
        }
    
    def generate_batch(self, n_samples: int, outcome_distribution: dict = None) -> pd.DataFrame:
        """
        Generate a batch of synthetic samples.
        
        Args:
            n_samples: Number of samples to generate
            outcome_distribution: Dict with outcome -> probability
                Default: {'rug': 0.65, 'pump': 0.08, 'timeout': 0.17, 'neutral': 0.10}
        
        Returns:
            DataFrame with n_samples rows
        """
        if outcome_distribution is None:
            # Based on real pump.fun statistics
            outcome_distribution = {
                'rug': 0.65,
                'pump': 0.08,
                'timeout': 0.17,
                'neutral': 0.10
            }
        
        # Generate outcomes first
        outcomes = np.random.choice(
            list(outcome_distribution.keys()),
            size=n_samples,
            p=list(outcome_distribution.values())
        )
        
        # Generate features conditioned on outcome
        data = {'outcome': outcomes}
        
        for col in FEATURE_COLS:
            stats = self.reference_stats.get(col, {'mean': 0, 'std': 1, 'min': 0, 'max': 100})
            
            # Generate base values from truncated normal
            values = np.random.normal(stats['mean'], stats['std'], n_samples)
            
            # Condition on outcome
            for i, outcome in enumerate(outcomes):
                if outcome == 'rug':
                    # Rug tokens: high dev_sell, high rug_score, low social
                    if col == 'dev_sell_percent':
                        values[i] = np.random.uniform(60, 100)
                    elif col == 'rug_score_api':
                        values[i] = np.random.uniform(55, 100)
                    elif col == 'social_mentions':
                        values[i] = np.random.exponential(15)
                    elif col == 'pnl_percent':
                        values[i] = np.random.uniform(-99, -30)
                    elif col == 'holder_growth':
                        values[i] = np.random.uniform(1, 3)
                        
                elif outcome == 'pump':
                    # Pump tokens: low dev_sell, low rug_score, high social
                    if col == 'dev_sell_percent':
                        values[i] = np.random.uniform(0, 30)
                    elif col == 'rug_score_api':
                        values[i] = np.random.uniform(0, 35)
                    elif col == 'social_mentions':
                        values[i] = np.random.uniform(100, 500)
                    elif col == 'pnl_percent':
                        values[i] = np.random.uniform(50, 1000)
                    elif col == 'holder_count_peak':
                        values[i] = np.random.uniform(500, 50000)
                    elif col == 'pump_ratio':
                        values[i] = np.random.uniform(5, 50)
                        
                elif outcome == 'timeout':
                    # Timeout: medium values, slight loss
                    if col == 'dev_sell_percent':
                        values[i] = np.random.uniform(20, 60)
                    elif col == 'rug_score_api':
                        values[i] = np.random.uniform(35, 60)
                    elif col == 'pnl_percent':
                        values[i] = np.random.uniform(-40, 0)
                        
                # neutral: use default generated values
            
            # Clip to valid range
            values = np.clip(values, stats.get('min', 0), stats.get('max', 1e6))
            data[col] = values
        
        # Add is_rug binary column
        data['is_rug'] = (np.array(outcomes) == 'rug').astype(int)
        
        # Add data source
        data['data_source'] = 'synthetic_massive'
        
        return pd.DataFrame(data)


def generate_chunk(args):
    """Worker function for parallel generation"""
    chunk_id, chunk_size, reference_path, seed = args
    
    np.random.seed(seed)
    
    generator = RealisticDataGenerator(reference_path if chunk_id == 0 else None)
    
    print(f"   Chunk {chunk_id}: Generating {chunk_size:,} samples...")
    
    df = generator.generate_batch(chunk_size)
    
    return df


def main():
    parser = argparse.ArgumentParser(description="Generate massive ML dataset")
    parser.add_argument("--target", type=int, default=100_000_000, help="Target number of samples")
    parser.add_argument("--chunk-size", type=int, default=1_000_000, help="Samples per chunk")
    parser.add_argument("--output", type=str, default="data/massive_ml_dataset", help="Output path prefix")
    parser.add_argument("--reference", type=str, default="data/huggingface/pump_fun_meme_tokens.csv", help="Reference data")
    parser.add_argument("--workers", type=int, default=None, help="Number of workers (default: CPU count)")
    
    args = parser.parse_args()
    
    output_dir = Path(args.output).parent
    output_dir.mkdir(parents=True, exist_ok=True)
    
    n_workers = args.workers or max(1, multiprocessing.cpu_count() - 1)
    n_chunks = (args.target + args.chunk_size - 1) // args.chunk_size
    
    print("="*60)
    print("🦅 TITAN V5 - Massive Dataset Generator")
    print("="*60)
    print(f"Target samples: {args.target:,}")
    print(f"Chunk size: {args.chunk_size:,}")
    print(f"Number of chunks: {n_chunks}")
    print(f"Workers: {n_workers}")
    print(f"Output: {args.output}")
    print("="*60)
    
    # Learn distributions from reference data
    generator = RealisticDataGenerator(args.reference)
    
    # Generate in chunks to manage memory
    all_chunks = []
    total_generated = 0
    
    for batch_start in range(0, n_chunks, n_workers):
        batch_end = min(batch_start + n_workers, n_chunks)
        
        # Prepare chunk tasks
        chunk_tasks = []
        for chunk_id in range(batch_start, batch_end):
            remaining = args.target - total_generated
            chunk_size = min(args.chunk_size, remaining)
            if chunk_size <= 0:
                break
            
            seed = 42 + chunk_id
            chunk_tasks.append((chunk_id, chunk_size, args.reference, seed))
            total_generated += chunk_size
        
        if not chunk_tasks:
            break
        
        print(f"\n📦 Processing batch {batch_start//n_workers + 1}: chunks {batch_start}-{batch_end-1}")
        
        # Generate chunks in parallel
        with ProcessPoolExecutor(max_workers=n_workers) as executor:
            results = list(executor.map(generate_chunk, chunk_tasks))
        
        # Save each chunk immediately to free memory
        for idx, df in enumerate(results):
            chunk_path = f"{args.output}_chunk_{batch_start + idx:04d}.parquet"
            df.to_parquet(chunk_path, index=False, compression='snappy')
            print(f"   💾 Saved chunk {batch_start + idx}: {len(df):,} rows -> {chunk_path}")
            all_chunks.append(chunk_path)
        
        # Force garbage collection
        del results
        gc.collect()
        
        # Progress
        pct = (total_generated / args.target) * 100
        print(f"   Progress: {total_generated:,} / {args.target:,} ({pct:.1f}%)")
    
    # Combine chunks into final dataset
    print(f"\n🔧 Combining {len(all_chunks)} chunks...")
    
    # For massive datasets, just keep chunks separate and create index
    index_data = {
        'chunk_files': all_chunks,
        'total_samples': total_generated,
        'generated_at': datetime.utcnow().isoformat(),
        'feature_columns': FEATURE_COLS,
        'outcome_distribution': {'rug': 0.65, 'pump': 0.08, 'timeout': 0.17, 'neutral': 0.10},
    }
    
    import json
    index_path = f"{args.output}_index.json"
    with open(index_path, 'w') as f:
        json.dump(index_data, f, indent=2)
    
    print(f"\n💾 Index saved: {index_path}")
    
    # Create sample for quick verification
    print("\n📊 Creating sample for verification...")
    sample_df = pd.read_parquet(all_chunks[0])
    sample_df = sample_df.head(10000)
    sample_path = f"{args.output}_sample.csv"
    sample_df.to_csv(sample_path, index=False)
    print(f"   Sample saved: {sample_path}")
    
    # Summary stats
    print("\n" + "="*60)
    print("✅ MASSIVE DATASET GENERATION COMPLETE")
    print("="*60)
    print(f"Total samples: {total_generated:,}")
    print(f"Chunks: {len(all_chunks)}")
    print(f"Index: {index_path}")
    print(f"\nOutcome distribution:")
    print("   rug: 65% | pump: 8% | timeout: 17% | neutral: 10%")
    print("\nTo load for training:")
    print(f"   import pandas as pd")
    print(f"   chunks = json.load(open('{index_path}'))['chunk_files']")
    print(f"   df = pd.concat([pd.read_parquet(c) for c in chunks[:10]])  # First 10 chunks")


if __name__ == "__main__":
    main()
