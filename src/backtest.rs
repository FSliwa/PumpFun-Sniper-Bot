//! # Backtest Module
//! 
//! Moduł do backtestingu strategii na danych historycznych.

use crate::config::Config;
use anyhow::{Context, Result};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use tracing::info;

/// Dane historyczne tokena
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoricalToken {
    /// Adres mint
    pub mint_address: String,
    
    /// Symbol
    pub symbol: String,
    
    /// Czas utworzenia (timestamp)
    pub created_at: i64,
    
    /// Historia cen (timestamp -> price)
    pub price_history: Vec<(i64, f64)>,
    
    /// Czy był rug-pull
    pub was_rug_pull: bool,
    
    /// Maksymalna cena
    pub max_price: f64,
    
    /// Minimalna cena
    pub min_price: f64,
    
    /// Początkowa płynność
    pub initial_liquidity_sol: f64,
}

/// Wynik backtestu
#[derive(Debug, Clone, Default)]
pub struct BacktestResult {
    /// Liczba tokenów przetestowanych
    pub total_tokens: usize,
    
    /// Liczba kupionych tokenów
    pub bought_tokens: usize,
    
    /// Liczba odrzuconych przez filter
    pub filtered_out: usize,
    
    /// Liczba TP
    pub take_profits: usize,
    
    /// Liczba SL
    pub stop_losses: usize,
    
    /// Całkowity P&L w SOL
    pub total_pnl_sol: f64,
    
    /// Średni P&L per trade
    pub avg_pnl_per_trade: f64,
    
    /// Win rate
    pub win_rate: f64,
    
    /// Najlepszy trade
    pub best_trade_pnl: f64,
    
    /// Najgorszy trade
    pub worst_trade_pnl: f64,
    
    /// Maksymalny drawdown
    pub max_drawdown: f64,
    
    /// Sharpe ratio (uproszczone)
    pub sharpe_ratio: f64,
}

/// Parametry backtestu
#[derive(Debug, Clone)]
pub struct BacktestParams {
    /// Take Profit %
    pub take_profit: f64,
    
    /// Stop Loss %
    pub stop_loss: f64,
    
    /// Rozmiar pozycji w SOL
    pub bet_size: f64,
    
    /// Minimalna płynność
    pub min_liquidity: f64,
    
    /// Włącz rug-pull filter
    pub filter_rug_pulls: bool,
    
    /// Maksymalny czas trzymania (sekundy)
    pub max_hold_time: Option<u64>,
}

impl Default for BacktestParams {
    fn default() -> Self {
        Self {
            take_profit: 300.0,
            stop_loss: 50.0,
            bet_size: 0.1,
            min_liquidity: 0.5,
            filter_rug_pulls: true,
            max_hold_time: None,
        }
    }
}

/// Engine backtestingu
pub struct BacktestEngine {
    params: BacktestParams,
    historical_data: Vec<HistoricalToken>,
}

impl BacktestEngine {
    /// Tworzy nowy engine
    pub fn new(params: BacktestParams) -> Self {
        Self {
            params,
            historical_data: Vec::new(),
        }
    }
    
    /// Ładuje dane historyczne z pliku JSON
    pub fn load_data(&mut self, path: &Path) -> Result<()> {
        let content = std::fs::read_to_string(path)
            .context("Failed to read historical data file")?;
        
        self.historical_data = serde_json::from_str(&content)
            .context("Failed to parse historical data")?;
        
        info!("Loaded {} historical tokens", self.historical_data.len());
        Ok(())
    }
    
    /// Dodaje dane historyczne
    pub fn add_data(&mut self, tokens: Vec<HistoricalToken>) {
        self.historical_data.extend(tokens);
    }
    
    /// Uruchamia backtest
    pub fn run(&self) -> BacktestResult {
        let mut result = BacktestResult::default();
        let mut equity_curve: Vec<f64> = vec![0.0];
        let mut trade_pnls: Vec<f64> = Vec::new();
        
        for token in &self.historical_data {
            result.total_tokens += 1;
            
            // Filtruj
            if self.params.filter_rug_pulls && token.was_rug_pull {
                // Symuluj niedoskonały filter (70% skuteczności)
                if rand::random::<f64>() < 0.7 {
                    result.filtered_out += 1;
                    continue;
                }
            }
            
            if token.initial_liquidity_sol < self.params.min_liquidity {
                result.filtered_out += 1;
                continue;
            }
            
            // Symuluj trade
            if let Some((pnl, exit_type)) = self.simulate_trade(token) {
                result.bought_tokens += 1;
                trade_pnls.push(pnl);
                
                let pnl_sol = self.params.bet_size * (pnl / 100.0);
                result.total_pnl_sol += pnl_sol;
                
                // Update equity curve
                let last_equity = *equity_curve.last().unwrap_or(&0.0);
                equity_curve.push(last_equity + pnl_sol);
                
                match exit_type {
                    ExitType::TakeProfit => result.take_profits += 1,
                    ExitType::StopLoss => result.stop_losses += 1,
                    ExitType::Timeout => {} // Nie liczymy jako TP ani SL
                }
                
                if pnl > result.best_trade_pnl {
                    result.best_trade_pnl = pnl;
                }
                if pnl < result.worst_trade_pnl {
                    result.worst_trade_pnl = pnl;
                }
            }
        }
        
        // Oblicz statystyki
        if result.bought_tokens > 0 {
            result.avg_pnl_per_trade = result.total_pnl_sol / result.bought_tokens as f64;
            result.win_rate = (result.take_profits as f64 / result.bought_tokens as f64) * 100.0;
        }
        
        // Max drawdown
        result.max_drawdown = self.calculate_max_drawdown(&equity_curve);
        
        // Sharpe ratio (uproszczone)
        result.sharpe_ratio = self.calculate_sharpe_ratio(&trade_pnls);
        
        result
    }
    
    /// Symuluje pojedynczy trade
    fn simulate_trade(&self, token: &HistoricalToken) -> Option<(f64, ExitType)> {
        if token.price_history.is_empty() {
            return None;
        }
        
        let entry_price = token.price_history[0].1;
        let entry_time = token.price_history[0].0;
        
        for (timestamp, price) in &token.price_history[1..] {
            let pnl_percent = ((price - entry_price) / entry_price) * 100.0;
            
            // Check TP
            if pnl_percent >= self.params.take_profit {
                return Some((self.params.take_profit, ExitType::TakeProfit));
            }
            
            // Check SL
            if pnl_percent <= -self.params.stop_loss {
                return Some((-self.params.stop_loss, ExitType::StopLoss));
            }
            
            // Check timeout
            if let Some(max_hold) = self.params.max_hold_time {
                if (*timestamp - entry_time) as u64 > max_hold {
                    return Some((pnl_percent, ExitType::Timeout));
                }
            }
        }
        
        // Nie osiągnięto TP/SL - użyj ostatniej ceny
        let final_price = token.price_history.last()?.1;
        let final_pnl = ((final_price - entry_price) / entry_price) * 100.0;
        
        Some((final_pnl, ExitType::Timeout))
    }
    
    /// Oblicza maksymalny drawdown
    fn calculate_max_drawdown(&self, equity_curve: &[f64]) -> f64 {
        let mut max_equity = 0.0f64;
        let mut max_drawdown = 0.0f64;
        
        for equity in equity_curve {
            max_equity = max_equity.max(*equity);
            let drawdown = max_equity - equity;
            max_drawdown = max_drawdown.max(drawdown);
        }
        
        max_drawdown
    }
    
    /// Oblicza Sharpe ratio (uproszczone)
    fn calculate_sharpe_ratio(&self, returns: &[f64]) -> f64 {
        if returns.is_empty() {
            return 0.0;
        }
        
        let mean: f64 = returns.iter().sum::<f64>() / returns.len() as f64;
        let variance: f64 = returns
            .iter()
            .map(|r| (r - mean).powi(2))
            .sum::<f64>()
            / returns.len() as f64;
        let std_dev = variance.sqrt();
        
        if std_dev == 0.0 {
            return 0.0;
        }
        
        mean / std_dev
    }
    
    /// Optymalizuje parametry
    pub fn optimize(&self, param_ranges: OptimizationRanges) -> Vec<(BacktestParams, BacktestResult)> {
        let mut results = Vec::new();
        
        for tp in param_ranges.take_profit_range.clone() {
            for sl in param_ranges.stop_loss_range.clone() {
                for liq in param_ranges.min_liquidity_range.clone() {
                    let params = BacktestParams {
                        take_profit: tp,
                        stop_loss: sl,
                        min_liquidity: liq,
                        ..self.params.clone()
                    };
                    
                    let engine = BacktestEngine {
                        params: params.clone(),
                        historical_data: self.historical_data.clone(),
                    };
                    
                    let result = engine.run();
                    results.push((params, result));
                }
            }
        }
        
        // Sortuj po total P&L
        results.sort_by(|a, b| {
            b.1.total_pnl_sol.partial_cmp(&a.1.total_pnl_sol).unwrap()
        });
        
        results
    }
}

/// Typ wyjścia z pozycji
#[derive(Debug, Clone, Copy)]
enum ExitType {
    TakeProfit,
    StopLoss,
    Timeout,
}

/// Zakresy parametrów do optymalizacji
#[derive(Debug, Clone)]
pub struct OptimizationRanges {
    pub take_profit_range: Vec<f64>,
    pub stop_loss_range: Vec<f64>,
    pub min_liquidity_range: Vec<f64>,
}

impl Default for OptimizationRanges {
    fn default() -> Self {
        Self {
            take_profit_range: vec![100.0, 200.0, 300.0, 400.0, 500.0],
            stop_loss_range: vec![30.0, 50.0, 70.0],
            min_liquidity_range: vec![0.3, 0.5, 1.0],
        }
    }
}

impl std::fmt::Display for BacktestResult {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            r#"
╔══════════════════════════════════════════════════════════╗
║                   BACKTEST RESULTS                        ║
╠══════════════════════════════════════════════════════════╣
║ Total Tokens Analyzed: {:>34} ║
║ Tokens Bought: {:>43} ║
║ Tokens Filtered Out: {:>37} ║
╠══════════════════════════════════════════════════════════╣
║ Take Profits: {:>44} ║
║ Stop Losses: {:>45} ║
║ Win Rate: {:>45.1}% ║
╠══════════════════════════════════════════════════════════╣
║ Total P&L: {:>42.4} SOL ║
║ Avg P&L per Trade: {:>34.4} SOL ║
║ Best Trade: {:>41.1}% ║
║ Worst Trade: {:>40.1}% ║
╠══════════════════════════════════════════════════════════╣
║ Max Drawdown: {:>39.4} SOL ║
║ Sharpe Ratio: {:>44.2} ║
╚══════════════════════════════════════════════════════════╝
"#,
            self.total_tokens,
            self.bought_tokens,
            self.filtered_out,
            self.take_profits,
            self.stop_losses,
            self.win_rate,
            self.total_pnl_sol,
            self.avg_pnl_per_trade,
            self.best_trade_pnl,
            self.worst_trade_pnl,
            self.max_drawdown,
            self.sharpe_ratio
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    fn create_test_token(max_gain: f64, was_rug: bool) -> HistoricalToken {
        let mut price_history = vec![(0, 0.00001)];
        
        // Symuluj ruch ceny
        let mut price = 0.00001;
        for i in 1..100 {
            if was_rug && i > 50 {
                price *= 0.5; // Rug pull
            } else {
                price *= 1.0 + (max_gain / 100.0) / 50.0;
            }
            price_history.push((i * 60, price)); // Co 60 sekund
        }
        
        HistoricalToken {
            mint_address: "test".to_string(),
            symbol: "TEST".to_string(),
            created_at: 0,
            price_history,
            was_rug_pull: was_rug,
            max_price: price_history.iter().map(|(_, p)| *p).fold(0.0, f64::max),
            min_price: price_history.iter().map(|(_, p)| *p).fold(f64::MAX, f64::min),
            initial_liquidity_sol: 1.0,
        }
    }
    
    #[test]
    fn test_backtest_take_profit() {
        let mut engine = BacktestEngine::new(BacktestParams {
            take_profit: 100.0, // +100%
            stop_loss: 50.0,
            ..Default::default()
        });
        
        // Token który robi 200%
        engine.add_data(vec![create_test_token(200.0, false)]);
        
        let result = engine.run();
        
        assert_eq!(result.bought_tokens, 1);
        assert_eq!(result.take_profits, 1);
        assert_eq!(result.stop_losses, 0);
    }
    
    #[test]
    fn test_backtest_stop_loss() {
        let mut engine = BacktestEngine::new(BacktestParams {
            take_profit: 300.0,
            stop_loss: 50.0,
            filter_rug_pulls: false, // Wyłącz filter
            ..Default::default()
        });
        
        // Rug pull token
        engine.add_data(vec![create_test_token(-80.0, true)]);
        
        let result = engine.run();
        
        assert_eq!(result.bought_tokens, 1);
        assert_eq!(result.stop_losses, 1);
    }
}
