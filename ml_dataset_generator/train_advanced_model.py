#!/usr/bin/env python3
"""
🦅 TITAN V5 - Advanced ML Trainer
=================================
Trenuje zaawansowany model ML na skompilowanym datasecie.

Features:
- XGBoost / LightGBM / Neural Network
- Cross-validation
- Hyperparameter tuning
- Feature importance analysis
- Model export for production

Użycie:
    python train_advanced_model.py --input data/compiled_ml_dataset.csv --model xgboost
"""

import argparse
import json
import pickle
import warnings
from pathlib import Path
from datetime import datetime
from typing import Dict, List, Tuple, Optional

import pandas as pd
import numpy as np

# Sklearn
from sklearn.model_selection import (
    train_test_split, 
    cross_val_score, 
    StratifiedKFold,
    GridSearchCV
)
from sklearn.preprocessing import StandardScaler, LabelEncoder
from sklearn.metrics import (
    classification_report, 
    confusion_matrix, 
    roc_auc_score,
    precision_recall_curve,
    f1_score,
    accuracy_score
)
from sklearn.ensemble import RandomForestClassifier, GradientBoostingClassifier
from sklearn.neural_network import MLPClassifier

warnings.filterwarnings('ignore')

# Try ML libraries
try:
    import xgboost as xgb
    HAS_XGB = True
except:
    HAS_XGB = False

try:
    import lightgbm as lgb
    HAS_LGB = True
except:
    HAS_LGB = False


# Feature definitions
NUMERIC_FEATURES = [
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

CATEGORICAL_FEATURES = [
    'data_source',
]

TARGET_COLUMN = 'outcome'  # 'rug', 'pump', 'timeout', 'neutral'
BINARY_TARGET = 'is_rug'   # For binary classification


class AdvancedMLTrainer:
    """Zaawansowany trener modeli ML"""
    
    def __init__(self, model_type: str = "xgboost"):
        self.model_type = model_type
        self.model = None
        self.scaler = StandardScaler()
        self.label_encoder = LabelEncoder()
        self.feature_columns = []
        self.metrics = {}
        self.cv_scores = []
        
    def load_and_prepare_data(self, filepath: str, target: str = "outcome") -> Tuple[np.ndarray, np.ndarray]:
        """Załaduj i przygotuj dane"""
        print(f"\n📂 Loading data from {filepath}...")
        
        df = pd.read_csv(filepath) if filepath.endswith('.csv') else pd.read_parquet(filepath)
        print(f"   Loaded {len(df)} rows, {len(df.columns)} columns")
        
        # Select features that exist
        available_numeric = [f for f in NUMERIC_FEATURES if f in df.columns]
        print(f"   Available numeric features: {len(available_numeric)}")
        
        # Prepare features
        X = df[available_numeric].copy()
        
        # Handle missing values
        X = X.fillna(0)
        
        # Handle infinities
        X = X.replace([np.inf, -np.inf], 0)
        
        # Store feature columns
        self.feature_columns = available_numeric
        
        # Prepare target
        if target == "outcome":
            # Multi-class classification
            y = self.label_encoder.fit_transform(df[TARGET_COLUMN].fillna('unknown'))
            print(f"   Classes: {self.label_encoder.classes_}")
        else:
            # Binary classification
            y = df[BINARY_TARGET].astype(int).values
            self.label_encoder.classes_ = np.array(['not_rug', 'rug'])
        
        # Scale features
        X_scaled = self.scaler.fit_transform(X)
        
        print(f"   Feature matrix shape: {X_scaled.shape}")
        print(f"   Target distribution: {np.bincount(y)}")
        
        return X_scaled, y
    
    def create_model(self):
        """Utwórz model"""
        if self.model_type == "xgboost" and HAS_XGB:
            self.model = xgb.XGBClassifier(
                n_estimators=300,
                max_depth=8,
                learning_rate=0.05,
                subsample=0.8,
                colsample_bytree=0.8,
                min_child_weight=3,
                gamma=0.1,
                reg_alpha=0.1,
                reg_lambda=1.0,
                objective='multi:softprob',
                random_state=42,
                use_label_encoder=False,
                eval_metric='mlogloss',
                n_jobs=-1,
            )
            
        elif self.model_type == "lightgbm" and HAS_LGB:
            self.model = lgb.LGBMClassifier(
                n_estimators=300,
                max_depth=8,
                learning_rate=0.05,
                subsample=0.8,
                colsample_bytree=0.8,
                min_child_samples=20,
                reg_alpha=0.1,
                reg_lambda=1.0,
                random_state=42,
                verbose=-1,
                n_jobs=-1,
            )
            
        elif self.model_type == "neural_network":
            self.model = MLPClassifier(
                hidden_layer_sizes=(256, 128, 64),
                activation='relu',
                solver='adam',
                alpha=0.001,
                batch_size=64,
                learning_rate='adaptive',
                max_iter=500,
                early_stopping=True,
                validation_fraction=0.1,
                random_state=42,
            )
            
        elif self.model_type == "gradient_boosting":
            self.model = GradientBoostingClassifier(
                n_estimators=200,
                max_depth=6,
                learning_rate=0.1,
                subsample=0.8,
                random_state=42,
            )
            
        else:
            # Fallback to RandomForest
            self.model = RandomForestClassifier(
                n_estimators=300,
                max_depth=12,
                min_samples_split=5,
                min_samples_leaf=2,
                max_features='sqrt',
                random_state=42,
                n_jobs=-1,
            )
            print(f"   Using RandomForest (fallback)")
    
    def train_with_cv(self, X: np.ndarray, y: np.ndarray, n_folds: int = 5) -> Dict:
        """Trenuj z cross-validation"""
        print(f"\n📈 Training {self.model_type.upper()} with {n_folds}-fold CV...")
        
        # Create model
        self.create_model()
        
        # Stratified K-Fold
        skf = StratifiedKFold(n_splits=n_folds, shuffle=True, random_state=42)
        
        # Cross-validation
        cv_scores = cross_val_score(self.model, X, y, cv=skf, scoring='f1_weighted', n_jobs=-1)
        self.cv_scores = cv_scores
        
        print(f"   CV F1 Scores: {cv_scores}")
        print(f"   Mean CV F1: {cv_scores.mean():.4f} (+/- {cv_scores.std() * 2:.4f})")
        
        # Train on full data
        X_train, X_test, y_train, y_test = train_test_split(
            X, y, test_size=0.2, random_state=42, stratify=y
        )
        
        print(f"\n   Training on {len(X_train)} samples...")
        self.model.fit(X_train, y_train)
        
        # Evaluate
        y_pred = self.model.predict(X_test)
        y_prob = self.model.predict_proba(X_test)
        
        # Metrics
        self.metrics = {
            'accuracy': accuracy_score(y_test, y_pred),
            'f1_weighted': f1_score(y_test, y_pred, average='weighted'),
            'cv_mean': float(cv_scores.mean()),
            'cv_std': float(cv_scores.std()),
        }
        
        # Multi-class AUC
        try:
            if len(np.unique(y)) > 2:
                self.metrics['roc_auc_ovr'] = roc_auc_score(y_test, y_prob, multi_class='ovr')
            else:
                self.metrics['roc_auc'] = roc_auc_score(y_test, y_prob[:, 1])
        except:
            pass
        
        print(f"\n✅ Training complete!")
        print(f"   Accuracy:    {self.metrics['accuracy']:.4f}")
        print(f"   F1 Weighted: {self.metrics['f1_weighted']:.4f}")
        print(f"   CV Mean:     {self.metrics['cv_mean']:.4f}")
        
        # Classification report
        print(f"\n📋 Classification Report:")
        print(classification_report(y_test, y_pred, target_names=self.label_encoder.classes_))
        
        # Confusion matrix
        print(f"\n📊 Confusion Matrix:")
        cm = confusion_matrix(y_test, y_pred)
        print(cm)
        
        # Feature importance
        self._analyze_feature_importance()
        
        return self.metrics
    
    def hyperparameter_tuning(self, X: np.ndarray, y: np.ndarray) -> Dict:
        """Optymalizacja hiperparametrów"""
        print(f"\n🔧 Hyperparameter tuning for {self.model_type}...")
        
        if self.model_type == "random_forest":
            param_grid = {
                'n_estimators': [100, 200, 300],
                'max_depth': [8, 12, 16],
                'min_samples_split': [2, 5, 10],
            }
            base_model = RandomForestClassifier(random_state=42, n_jobs=-1)
            
        elif self.model_type == "xgboost" and HAS_XGB:
            param_grid = {
                'n_estimators': [100, 200],
                'max_depth': [4, 6, 8],
                'learning_rate': [0.05, 0.1],
            }
            base_model = xgb.XGBClassifier(random_state=42, use_label_encoder=False, eval_metric='mlogloss')
            
        else:
            print("   Skipping tuning for this model type")
            return {}
        
        # Grid search
        grid_search = GridSearchCV(
            base_model, 
            param_grid, 
            cv=3, 
            scoring='f1_weighted',
            n_jobs=-1,
            verbose=1
        )
        
        grid_search.fit(X, y)
        
        print(f"\n   Best params: {grid_search.best_params_}")
        print(f"   Best score: {grid_search.best_score_:.4f}")
        
        # Use best model
        self.model = grid_search.best_estimator_
        
        return grid_search.best_params_
    
    def _analyze_feature_importance(self):
        """Analiza ważności cech"""
        if not hasattr(self.model, 'feature_importances_'):
            return
        
        importance = self.model.feature_importances_
        indices = np.argsort(importance)[::-1]
        
        print(f"\n🎯 Feature Importance:")
        for i in range(min(15, len(self.feature_columns))):
            idx = indices[i]
            print(f"   {i+1}. {self.feature_columns[idx]}: {importance[idx]:.4f}")
        
        # Save importance
        self.feature_importance = {
            self.feature_columns[i]: float(importance[i]) 
            for i in range(len(self.feature_columns))
        }
    
    def save_model(self, filepath: str):
        """Zapisz model"""
        filepath = Path(filepath)
        filepath.parent.mkdir(parents=True, exist_ok=True)
        
        model_data = {
            'model': self.model,
            'scaler': self.scaler,
            'label_encoder': self.label_encoder,
            'feature_columns': self.feature_columns,
            'metrics': self.metrics,
            'cv_scores': list(self.cv_scores),
            'model_type': self.model_type,
            'feature_importance': getattr(self, 'feature_importance', {}),
            'trained_at': datetime.utcnow().isoformat(),
            'version': '2.0',
        }
        
        with open(filepath, 'wb') as f:
            pickle.dump(model_data, f)
        
        print(f"\n💾 Model saved to {filepath}")
        
        # Also save metadata as JSON
        meta_path = filepath.with_suffix('.json')
        meta = {k: v for k, v in model_data.items() if k not in ['model', 'scaler', 'label_encoder']}
        with open(meta_path, 'w') as f:
            json.dump(meta, f, indent=2, default=str)
        print(f"💾 Metadata saved to {meta_path}")
    
    @classmethod
    def load_model(cls, filepath: str) -> 'AdvancedMLTrainer':
        """Załaduj model"""
        with open(filepath, 'rb') as f:
            model_data = pickle.load(f)
        
        trainer = cls(model_type=model_data['model_type'])
        trainer.model = model_data['model']
        trainer.scaler = model_data['scaler']
        trainer.label_encoder = model_data['label_encoder']
        trainer.feature_columns = model_data['feature_columns']
        trainer.metrics = model_data['metrics']
        
        return trainer
    
    def predict(self, features: Dict) -> Dict:
        """Przewiduj dla nowego tokena"""
        if self.model is None:
            raise ValueError("Model not trained!")
        
        # Build feature vector
        X = np.array([[features.get(col, 0) for col in self.feature_columns]])
        X_scaled = self.scaler.transform(X)
        
        # Predict
        proba = self.model.predict_proba(X_scaled)[0]
        pred_class = self.model.predict(X_scaled)[0]
        
        # Decode
        label = self.label_encoder.inverse_transform([pred_class])[0]
        
        return {
            'prediction': label,
            'confidence': float(max(proba)),
            'probabilities': {
                cls: float(p) 
                for cls, p in zip(self.label_encoder.classes_, proba)
            },
            'is_rug': label == 'rug',
            'risk_score': float(proba[list(self.label_encoder.classes_).index('rug')]) if 'rug' in self.label_encoder.classes_ else 0.0,
        }


def main():
    parser = argparse.ArgumentParser(description="Train advanced ML model")
    parser.add_argument("--input", type=str, default="data/compiled_ml_dataset.csv")
    parser.add_argument("--model", type=str, choices=["xgboost", "lightgbm", "random_forest", "neural_network", "gradient_boosting"], default="random_forest")
    parser.add_argument("--output", type=str, default="models/advanced_pump_rug_model.pkl")
    parser.add_argument("--tune", action="store_true", help="Run hyperparameter tuning")
    parser.add_argument("--target", type=str, choices=["outcome", "binary"], default="outcome")
    
    args = parser.parse_args()
    
    # Initialize trainer
    trainer = AdvancedMLTrainer(model_type=args.model)
    
    # Load data
    X, y = trainer.load_and_prepare_data(args.input, target=args.target)
    
    # Hyperparameter tuning (optional)
    if args.tune:
        trainer.hyperparameter_tuning(X, y)
    
    # Train with cross-validation
    trainer.train_with_cv(X, y, n_folds=5)
    
    # Save model
    trainer.save_model(args.output)
    
    # Test prediction
    print("\n🧪 Test Predictions:")
    
    # Rug-like token
    rug_features = {
        'initial_liquidity_sol': 1.0,
        'velocity_sol_per_min': 0.5,
        'max_pumped_sol': 2.0,
        'holder_count_initial': 10,
        'holder_count_peak': 30,
        'social_mentions': 5,
        'dev_sell_percent': 85,
        'rug_score_api': 75,
        'pump_ratio': 2.0,
        'holder_growth': 3.0,
        'pnl_percent': -80,
    }
    
    result = trainer.predict(rug_features)
    print(f"\n   Rug-like token:")
    print(f"   Prediction: {result['prediction']} ({result['confidence']:.2%})")
    print(f"   Risk Score: {result['risk_score']:.2%}")
    
    # Pump-like token
    pump_features = {
        'initial_liquidity_sol': 50.0,
        'velocity_sol_per_min': 100,
        'max_pumped_sol': 500.0,
        'holder_count_initial': 500,
        'holder_count_peak': 5000,
        'social_mentions': 500,
        'dev_sell_percent': 10,
        'rug_score_api': 15,
        'pump_ratio': 10.0,
        'holder_growth': 10.0,
        'pnl_percent': 500,
    }
    
    result = trainer.predict(pump_features)
    print(f"\n   Pump-like token:")
    print(f"   Prediction: {result['prediction']} ({result['confidence']:.2%})")
    print(f"   Risk Score: {result['risk_score']:.2%}")


if __name__ == "__main__":
    main()
