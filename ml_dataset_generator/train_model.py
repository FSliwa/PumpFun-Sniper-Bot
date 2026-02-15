#!/usr/bin/env python3
"""
🦅 TITAN V5 - ML Model Trainer
==============================
Trenuje model XGBoost/LightGBM na wygenerowanych danych.

Użycie:
    python train_model.py --input data/dataset.csv --model xgboost
"""

import argparse
import json
import pickle
from pathlib import Path
from datetime import datetime
import warnings
warnings.filterwarnings('ignore')

import pandas as pd
import numpy as np
from sklearn.model_selection import train_test_split, cross_val_score
from sklearn.preprocessing import StandardScaler, LabelEncoder
from sklearn.metrics import (
    classification_report, 
    confusion_matrix, 
    roc_auc_score,
    precision_recall_curve,
    f1_score
)

# ML Libraries
try:
    import xgboost as xgb
    HAS_XGB = True
except (ImportError, Exception) as e:
    HAS_XGB = False
    print(f"⚠️ XGBoost not available: {e}")

try:
    import lightgbm as lgb
    HAS_LGB = True
except (ImportError, Exception) as e:
    HAS_LGB = False
    print(f"⚠️ LightGBM not available: {e}")


# Feature columns for ML
FEATURE_COLUMNS = [
    "initial_liquidity_sol",
    "volume_5m",
    "volume_1h",
    "volume_24h",
    "price_change_5m",
    "price_change_1h",
    "price_change_24h",
    "holders_count",
    "dev_holds_pct",
    "top_10_holders_pct",
    "tx_count_5m",
    "tx_count_1h",
    "buy_sell_ratio",
    "social_score",
    "has_website",
    "has_twitter",
    "has_telegram",
    "market_cap_initial",
]

# Alternative feature columns for synthetic data
SYNTHETIC_FEATURE_COLUMNS = [
    "liquidity_initial",
    "liquidity_change_1h",
    "volume_5m",
    "volume_1h",
    "price_change_5m",
    "price_change_1h",
    "holders_count",
    "dev_holds_pct",
    "top_10_pct",
    "buy_sell_ratio",
    "has_socials",
    "tx_count_1h",
]


class PumpRugPredictor:
    """Model do przewidywania pump/rug tokenów"""
    
    def __init__(self, model_type: str = "xgboost"):
        self.model_type = model_type
        self.model = None
        self.scaler = StandardScaler()
        self.label_encoder = LabelEncoder()
        self.feature_columns = []
        self.metrics = {}
        
    def prepare_data(self, df: pd.DataFrame) -> tuple:
        """Przygotuj dane do treningu"""
        # Detect which features are available
        if "liquidity_initial" in df.columns:
            self.feature_columns = [c for c in SYNTHETIC_FEATURE_COLUMNS if c in df.columns]
            target_col = "label"
        else:
            self.feature_columns = [c for c in FEATURE_COLUMNS if c in df.columns]
            target_col = "is_rug" if "is_rug" in df.columns else "label"
        
        print(f"📊 Using {len(self.feature_columns)} features")
        
        # Extract features and target
        X = df[self.feature_columns].copy()
        
        # Handle target
        if target_col == "label":
            # Convert text labels to numeric
            y = self.label_encoder.fit_transform(df[target_col])
        else:
            y = df[target_col].astype(int)
        
        # Handle missing values
        X = X.fillna(0)
        
        # Convert booleans
        for col in X.columns:
            if X[col].dtype == bool:
                X[col] = X[col].astype(int)
        
        # Scale features
        X_scaled = self.scaler.fit_transform(X)
        
        return X_scaled, y
    
    def train(self, X: np.ndarray, y: np.ndarray, test_size: float = 0.2):
        """Trenuj model"""
        # Split data
        X_train, X_test, y_train, y_test = train_test_split(
            X, y, test_size=test_size, random_state=42, stratify=y
        )
        
        print(f"\n📈 Training {self.model_type.upper()} model...")
        print(f"   Train size: {len(X_train)}")
        print(f"   Test size: {len(X_test)}")
        
        if self.model_type == "xgboost" and HAS_XGB:
            self.model = xgb.XGBClassifier(
                n_estimators=200,
                max_depth=6,
                learning_rate=0.1,
                subsample=0.8,
                colsample_bytree=0.8,
                objective='multi:softprob' if len(np.unique(y)) > 2 else 'binary:logistic',
                random_state=42,
                use_label_encoder=False,
                eval_metric='logloss'
            )
        elif self.model_type == "lightgbm" and HAS_LGB:
            self.model = lgb.LGBMClassifier(
                n_estimators=200,
                max_depth=6,
                learning_rate=0.1,
                subsample=0.8,
                colsample_bytree=0.8,
                random_state=42,
                verbose=-1
            )
        else:
            # Fallback to RandomForest
            from sklearn.ensemble import RandomForestClassifier
            self.model = RandomForestClassifier(
                n_estimators=200,
                max_depth=10,
                random_state=42
            )
            print("   Using RandomForest (fallback)")
        
        # Train
        self.model.fit(X_train, y_train)
        
        # Evaluate
        y_pred = self.model.predict(X_test)
        y_prob = self.model.predict_proba(X_test)
        
        # Metrics
        self.metrics = {
            "accuracy": (y_pred == y_test).mean(),
            "f1_weighted": f1_score(y_test, y_pred, average='weighted'),
        }
        
        # Multi-class or binary AUC
        if len(np.unique(y)) > 2:
            self.metrics["roc_auc"] = roc_auc_score(y_test, y_prob, multi_class='ovr')
        else:
            self.metrics["roc_auc"] = roc_auc_score(y_test, y_prob[:, 1])
        
        print(f"\n✅ Training complete!")
        print(f"   Accuracy: {self.metrics['accuracy']:.4f}")
        print(f"   F1 Score: {self.metrics['f1_weighted']:.4f}")
        print(f"   ROC AUC:  {self.metrics['roc_auc']:.4f}")
        
        # Classification report
        print(f"\n📋 Classification Report:")
        if hasattr(self.label_encoder, 'classes_'):
            target_names = self.label_encoder.classes_
        else:
            target_names = ['Not Rug', 'Rug']
        print(classification_report(y_test, y_pred, target_names=target_names))
        
        # Feature importance
        self._print_feature_importance()
        
        return self.metrics
    
    def _print_feature_importance(self):
        """Wyświetl ważność cech"""
        if hasattr(self.model, 'feature_importances_'):
            importance = self.model.feature_importances_
            indices = np.argsort(importance)[::-1]
            
            print(f"\n🎯 Top 10 Feature Importance:")
            for i in range(min(10, len(self.feature_columns))):
                idx = indices[i]
                print(f"   {i+1}. {self.feature_columns[idx]}: {importance[idx]:.4f}")
    
    def save(self, filepath: str):
        """Zapisz model"""
        filepath = Path(filepath)
        filepath.parent.mkdir(parents=True, exist_ok=True)
        
        model_data = {
            "model": self.model,
            "scaler": self.scaler,
            "label_encoder": self.label_encoder,
            "feature_columns": self.feature_columns,
            "metrics": self.metrics,
            "model_type": self.model_type,
            "trained_at": datetime.utcnow().isoformat(),
        }
        
        with open(filepath, 'wb') as f:
            pickle.dump(model_data, f)
        
        print(f"\n💾 Model saved to {filepath}")
    
    @classmethod
    def load(cls, filepath: str) -> 'PumpRugPredictor':
        """Wczytaj model"""
        with open(filepath, 'rb') as f:
            model_data = pickle.load(f)
        
        predictor = cls(model_type=model_data["model_type"])
        predictor.model = model_data["model"]
        predictor.scaler = model_data["scaler"]
        predictor.label_encoder = model_data["label_encoder"]
        predictor.feature_columns = model_data["feature_columns"]
        predictor.metrics = model_data["metrics"]
        
        return predictor
    
    def predict(self, features: dict) -> dict:
        """Przewiduj dla pojedynczego tokena"""
        if self.model is None:
            raise ValueError("Model not trained!")
        
        # Prepare features
        X = np.array([[features.get(col, 0) for col in self.feature_columns]])
        X_scaled = self.scaler.transform(X)
        
        # Predict
        proba = self.model.predict_proba(X_scaled)[0]
        pred_class = self.model.predict(X_scaled)[0]
        
        # Decode label
        if hasattr(self.label_encoder, 'classes_'):
            label = self.label_encoder.inverse_transform([pred_class])[0]
        else:
            label = "rug" if pred_class == 1 else "safe"
        
        return {
            "prediction": label,
            "confidence": float(max(proba)),
            "probabilities": {
                cls: float(p) 
                for cls, p in zip(self.label_encoder.classes_ if hasattr(self.label_encoder, 'classes_') else ['safe', 'rug'], proba)
            }
        }


def main():
    parser = argparse.ArgumentParser(description="Train ML model for TITAN V5")
    parser.add_argument("--input", type=str, default="data/synthetic_training.csv")
    parser.add_argument("--model", type=str, choices=["xgboost", "lightgbm", "random_forest"], default="xgboost")
    parser.add_argument("--output", type=str, default="models/pump_rug_model.pkl")
    
    args = parser.parse_args()
    
    # Load data
    input_path = Path(__file__).parent / args.input
    print(f"📂 Loading data from {input_path}...")
    
    if input_path.suffix == ".csv":
        df = pd.read_csv(input_path)
    else:
        df = pd.read_json(input_path)
    
    print(f"   Loaded {len(df)} samples")
    
    # Train model
    predictor = PumpRugPredictor(model_type=args.model)
    X, y = predictor.prepare_data(df)
    predictor.train(X, y)
    
    # Save model
    output_path = Path(__file__).parent / args.output
    predictor.save(output_path)
    
    # Test prediction
    print("\n🧪 Test prediction:")
    test_features = {
        "liquidity_initial": 5.0,
        "liquidity_change_1h": -80,
        "volume_5m": 100,
        "volume_1h": 500,
        "price_change_5m": -30,
        "price_change_1h": -70,
        "holders_count": 10,
        "dev_holds_pct": 80,
        "top_10_pct": 95,
        "buy_sell_ratio": 0.2,
        "has_socials": 0,
        "tx_count_1h": 20,
    }
    
    result = predictor.predict(test_features)
    print(f"   Input: High dev hold (80%), low liquidity change (-80%)")
    print(f"   Prediction: {result['prediction']}")
    print(f"   Confidence: {result['confidence']:.2%}")
    print(f"   Probabilities: {result['probabilities']}")


if __name__ == "__main__":
    main()
