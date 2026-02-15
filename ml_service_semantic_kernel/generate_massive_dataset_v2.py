#!/usr/bin/env python3
"""
TITAN V5 Massive Dataset Generator V2
======================================

Generates 10M-100M+ synthetic training samples for ML model.
Uses realistic distributions learned from production data.

Features:
- Parallel processing with multiprocessing
- Memory-efficient chunk-based generation
- Realistic feature correlations
- Outcome-based feature distributions
- Parquet output for efficiency
"""

import os
import sys
import json
import time
import random
import argparse
import hashlib
from datetime import datetime, timezone
from pathlib import Path
from typing import Dict, List, Tuple, Optional
from dataclasses import dataclass
from concurrent.futures import ProcessPoolExecutor, as_completed
import multiprocessing as mp

import numpy as np
import pandas as pd

# ============================================================================
# CONFIGURATION
# ============================================================================

FEATURE_COLS = [
    "velocity_pattern",
    "volume_acceleration", 
    "buyer_diversity",
    "social_momentum",
    "creator_history",
    "price_stability",
    "time_pattern",
    "dev_hold_change",
    "holder_concentration"
]

OUTCOME_LABELS = ["pump", "rug", "timeout", "neutral"]

# Outcome distribution (based on real pump.fun data)
OUTCOME_DISTRIBUTION = {
    "rug": 0.65,      # 65% rugs
    "timeout": 0.17,  # 17% timeout (no action)
    "neutral": 0.10,  # 10% small loss/gain
    "pump": 0.08      # 8% actual pumps
}

# Feature distributions per outcome (mean, std)
# Based on analysis of production data
FEATURE_DISTRIBUTIONS = {
    "pump": {
        "velocity_pattern": (75, 15),
        "volume_acceleration": (70, 20),
        "buyer_diversity": (80, 12),
        "social_momentum": (60, 25),
        "creator_history": (75, 18),
        "price_stability": (65, 15),
        "time_pattern": (70, 20),
        "dev_hold_change": (95, 5),  # Devs hold in pumps
        "holder_concentration": (75, 15)
    },
    "rug": {
        "velocity_pattern": (40, 20),
        "volume_acceleration": (50, 25),
        "buyer_diversity": (30, 20),
        "social_momentum": (20, 30),
        "creator_history": (25, 20),
        "price_stability": (30, 20),
        "time_pattern": (50, 25),
        "dev_hold_change": (20, 25),  # Devs dump in rugs
        "holder_concentration": (25, 20)
    },
    "timeout": {
        "velocity_pattern": (50, 20),
        "volume_acceleration": (45, 20),
        "buyer_diversity": (50, 20),
        "social_momentum": (30, 25),
        "creator_history": (50, 25),
        "price_stability": (50, 20),
        "time_pattern": (50, 25),
        "dev_hold_change": (70, 25),
        "holder_concentration": (50, 20)
    },
    "neutral": {
        "velocity_pattern": (55, 18),
        "volume_acceleration": (50, 18),
        "buyer_diversity": (55, 18),
        "social_momentum": (35, 22),
        "creator_history": (55, 22),
        "price_stability": (55, 18),
        "time_pattern": (55, 22),
        "dev_hold_change": (80, 20),
        "holder_concentration": (55, 18)
    }
}

# PnL distributions per outcome
PNL_DISTRIBUTIONS = {
    "pump": (80, 50, 10, 500),    # mean, std, min, max
    "rug": (-70, 20, -100, -30),
    "timeout": (-5, 10, -30, 10),
    "neutral": (-10, 15, -40, 30)
}

# ============================================================================
# GENERATOR FUNCTIONS
# ============================================================================

def generate_sample(outcome: str, sample_id: int) -> Dict:
    """Generate a single training sample"""
    np.random.seed(sample_id % (2**31))
    random.seed(sample_id)
    
    features = {}
    dist = FEATURE_DISTRIBUTIONS[outcome]
    
    for col in FEATURE_COLS:
        mean, std = dist[col]
        # Truncated normal distribution [0, 100]
        value = np.clip(np.random.normal(mean, std), 0, 100)
        features[col] = round(value, 2)
    
    # Add correlations
    if outcome == "rug":
        # Rugs: low dev_hold correlates with low holder_concentration
        if features["dev_hold_change"] < 30:
            features["holder_concentration"] = min(features["holder_concentration"], 40)
        # Low creator_history correlates with low buyer_diversity
        if features["creator_history"] < 30:
            features["buyer_diversity"] = min(features["buyer_diversity"], 50)
    
    elif outcome == "pump":
        # Pumps: high buyer_diversity correlates with high velocity
        if features["buyer_diversity"] > 70:
            features["velocity_pattern"] = max(features["velocity_pattern"], 60)
        # High creator_history correlates with high dev_hold
        if features["creator_history"] > 70:
            features["dev_hold_change"] = max(features["dev_hold_change"], 80)
    
    # Generate PnL
    pnl_mean, pnl_std, pnl_min, pnl_max = PNL_DISTRIBUTIONS[outcome]
    pnl = np.clip(np.random.normal(pnl_mean, pnl_std), pnl_min, pnl_max)
    
    # Generate additional fields
    sol_pumped = abs(np.random.exponential(2.0))
    buyer_count = max(1, int(np.random.exponential(5)))
    token_age = max(1, int(np.random.exponential(30)))
    hold_time = max(10, int(np.random.exponential(120)))
    
    # Generate fake addresses
    mint_address = hashlib.sha256(f"mint_{sample_id}".encode()).hexdigest()[:44]
    creator_address = hashlib.sha256(f"creator_{sample_id % 10000}".encode()).hexdigest()[:44]
    
    return {
        "sample_id": sample_id,
        "mint_address": mint_address,
        "creator_address": creator_address,
        "outcome": outcome,
        "outcome_binary": 1 if outcome == "pump" else 0,
        "is_rug": 1 if outcome == "rug" else 0,
        "pnl_percent": round(pnl, 2),
        "sol_pumped": round(sol_pumped, 4),
        "buyer_count": buyer_count,
        "token_age_seconds": token_age,
        "hold_time_seconds": hold_time,
        "timestamp": datetime.now(timezone.utc).isoformat(),
        **features
    }

def generate_chunk(args: Tuple[int, int, int]) -> pd.DataFrame:
    """Generate a chunk of samples"""
    chunk_id, chunk_size, start_id = args
    
    samples = []
    outcomes = list(OUTCOME_DISTRIBUTION.keys())
    weights = list(OUTCOME_DISTRIBUTION.values())
    
    for i in range(chunk_size):
        sample_id = start_id + i
        outcome = random.choices(outcomes, weights=weights, k=1)[0]
        sample = generate_sample(outcome, sample_id)
        samples.append(sample)
    
    return pd.DataFrame(samples)

def generate_massive_dataset(
    target_samples: int = 10_000_000,
    chunk_size: int = 500_000,
    workers: int = 8,
    output_dir: str = "datasets"
) -> str:
    """
    Generate massive dataset with parallel processing.
    Returns path to output file.
    """
    output_path = Path(output_dir)
    output_path.mkdir(parents=True, exist_ok=True)
    
    timestamp = datetime.now().strftime("%Y%m%d_%H%M%S")
    output_file = output_path / f"massive_dataset_{target_samples // 1_000_000}M_{timestamp}.parquet"
    
    num_chunks = (target_samples + chunk_size - 1) // chunk_size
    
    print(f"=" * 60)
    print(f"TITAN V5 Massive Dataset Generator V2")
    print(f"=" * 60)
    print(f"Target samples: {target_samples:,}")
    print(f"Chunk size: {chunk_size:,}")
    print(f"Number of chunks: {num_chunks}")
    print(f"Workers: {workers}")
    print(f"Output: {output_file}")
    print(f"=" * 60)
    
    # Prepare chunk arguments
    chunk_args = []
    for i in range(num_chunks):
        start_id = i * chunk_size
        remaining = min(chunk_size, target_samples - start_id)
        if remaining > 0:
            chunk_args.append((i, remaining, start_id))
    
    all_dfs = []
    start_time = time.time()
    
    # Process chunks in parallel
    with ProcessPoolExecutor(max_workers=workers) as executor:
        futures = {executor.submit(generate_chunk, args): args[0] for args in chunk_args}
        
        completed = 0
        for future in as_completed(futures):
            chunk_id = futures[future]
            try:
                df = future.result()
                all_dfs.append(df)
                completed += 1
                
                elapsed = time.time() - start_time
                samples_done = sum(len(d) for d in all_dfs)
                rate = samples_done / elapsed if elapsed > 0 else 0
                eta = (target_samples - samples_done) / rate if rate > 0 else 0
                
                print(f"Chunk {completed}/{len(chunk_args)} done | "
                      f"Samples: {samples_done:,} | "
                      f"Rate: {rate:,.0f}/sec | "
                      f"ETA: {eta/60:.1f} min")
                
            except Exception as e:
                print(f"Error in chunk {chunk_id}: {e}")
    
    # Combine and save
    print(f"\nCombining {len(all_dfs)} chunks...")
    final_df = pd.concat(all_dfs, ignore_index=True)
    
    print(f"Saving to {output_file}...")
    final_df.to_parquet(output_file, index=False, compression='snappy')
    
    total_time = time.time() - start_time
    file_size = os.path.getsize(output_file) / (1024 * 1024 * 1024)
    
    print(f"\n" + "=" * 60)
    print(f"GENERATION COMPLETE")
    print(f"=" * 60)
    print(f"Total samples: {len(final_df):,}")
    print(f"Total time: {total_time/60:.1f} minutes")
    print(f"Average rate: {len(final_df)/total_time:,.0f} samples/sec")
    print(f"File size: {file_size:.2f} GB")
    print(f"Output: {output_file}")
    
    # Print distribution stats
    print(f"\nOutcome distribution:")
    for outcome, count in final_df['outcome'].value_counts().items():
        pct = count / len(final_df) * 100
        print(f"  {outcome}: {count:,} ({pct:.1f}%)")
    
    # Print feature stats
    print(f"\nFeature statistics:")
    for col in FEATURE_COLS:
        print(f"  {col}: mean={final_df[col].mean():.1f}, std={final_df[col].std():.1f}")
    
    # Save metadata (convert numpy types to Python types)
    outcome_counts = final_df['outcome'].value_counts()
    metadata = {
        "total_samples": int(len(final_df)),
        "generation_time_seconds": float(total_time),
        "chunk_size": int(chunk_size),
        "workers": int(workers),
        "timestamp": timestamp,
        "outcome_distribution": {str(k): int(v) for k, v in outcome_counts.items()},
        "feature_stats": {
            col: {"mean": float(final_df[col].mean()), "std": float(final_df[col].std())}
            for col in FEATURE_COLS
        }
    }
    
    metadata_file = output_path / f"metadata_{timestamp}.json"
    with open(metadata_file, 'w') as f:
        json.dump(metadata, f, indent=2)
    
    return str(output_file)

# ============================================================================
# MAIN
# ============================================================================

if __name__ == "__main__":
    parser = argparse.ArgumentParser(description="Generate massive ML training dataset")
    parser.add_argument("--target", type=int, default=10_000_000, 
                        help="Target number of samples")
    parser.add_argument("--chunk-size", type=int, default=500_000,
                        help="Samples per chunk")
    parser.add_argument("--workers", type=int, default=mp.cpu_count(),
                        help="Number of parallel workers")
    parser.add_argument("--output-dir", type=str, default="datasets",
                        help="Output directory")
    
    args = parser.parse_args()
    
    output_file = generate_massive_dataset(
        target_samples=args.target,
        chunk_size=args.chunk_size,
        workers=args.workers,
        output_dir=args.output_dir
    )
    
    print(f"\nDataset saved to: {output_file}")
