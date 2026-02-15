// ============================================================================
// DEXSCREENER API CLIENT
// ============================================================================
//
// DexScreener integration for Pump.fun Sniper Bot
// Provides token data as alternative to GMGN (which has no public API)
//
// API Endpoints used:
// - /latest/dex/tokens/{address} - Token info by address
// - /latest/dex/pairs/solana/{pairAddress} - Pair info
//
// Rate limits: ~300 requests/minute (no API key needed)
// ============================================================================

use anyhow::{Result, anyhow};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tracing::{info, warn, debug};

/// DexScreener API base URL
const DEXSCREENER_API: &str = "https://api.dexscreener.com/latest";

/// Request timeout
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);

/// DexScreener token pair data
#[derive(Debug, Clone, Deserialize)]
pub struct DexPair {
    #[serde(rename = "chainId")]
    pub chain_id: String,
    
    #[serde(rename = "dexId")]
    pub dex_id: String,
    
    pub url: Option<String>,
    
    #[serde(rename = "pairAddress")]
    pub pair_address: String,
    
    #[serde(rename = "baseToken")]
    pub base_token: TokenInfo,
    
    #[serde(rename = "quoteToken")]
    pub quote_token: TokenInfo,
    
    #[serde(rename = "priceNative")]
    pub price_native: Option<String>,
    
    #[serde(rename = "priceUsd")]
    pub price_usd: Option<String>,
    
    #[serde(rename = "txns")]
    pub transactions: Option<TxnStats>,
    
    pub volume: Option<VolumeStats>,
    
    #[serde(rename = "priceChange")]
    pub price_change: Option<PriceChangeStats>,
    
    pub liquidity: Option<LiquidityInfo>,
    
    #[serde(rename = "fdv")]
    pub fully_diluted_valuation: Option<f64>,
    
    #[serde(rename = "pairCreatedAt")]
    pub pair_created_at: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TokenInfo {
    pub address: String,
    pub name: Option<String>,
    pub symbol: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TxnStats {
    pub m5: Option<TxnPeriod>,
    pub h1: Option<TxnPeriod>,
    pub h6: Option<TxnPeriod>,
    pub h24: Option<TxnPeriod>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TxnPeriod {
    pub buys: Option<u32>,
    pub sells: Option<u32>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct VolumeStats {
    pub m5: Option<f64>,
    pub h1: Option<f64>,
    pub h6: Option<f64>,
    pub h24: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PriceChangeStats {
    pub m5: Option<f64>,
    pub h1: Option<f64>,
    pub h6: Option<f64>,
    pub h24: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LiquidityInfo {
    pub usd: Option<f64>,
    pub base: Option<f64>,
    pub quote: Option<f64>,
}

/// DexScreener API response for token search
#[derive(Debug, Clone, Deserialize)]
pub struct DexTokenResponse {
    #[serde(rename = "schemaVersion")]
    pub schema_version: Option<String>,
    pub pairs: Option<Vec<DexPair>>,
}

/// Processed token data from DexScreener
#[derive(Debug, Clone, Serialize)]
pub struct DexTokenData {
    pub mint_address: String,
    pub symbol: String,
    pub name: String,
    pub price_usd: f64,
    pub price_native: f64,  // SOL price
    pub liquidity_usd: f64,
    pub fdv: f64,
    pub volume_5m: f64,
    pub volume_1h: f64,
    pub volume_24h: f64,
    pub buys_5m: u32,
    pub sells_5m: u32,
    pub buys_1h: u32,
    pub sells_1h: u32,
    pub price_change_5m: f64,
    pub price_change_1h: f64,
    pub pair_age_sec: i64,
    pub buy_sell_ratio_5m: f64,
    pub buy_sell_ratio_1h: f64,
    pub dex_id: String,
    pub dexscreener_url: String,
}

impl DexTokenData {
    /// Check if token passes minimum quality filters
    pub fn passes_quality_filter(&self) -> bool {
        // Minimum liquidity: $100
        if self.liquidity_usd < 100.0 {
            return false;
        }
        
        // Must have some trading activity
        if self.buys_5m == 0 && self.sells_5m == 0 {
            return false;
        }
        
        // Healthy buy/sell ratio (not pure dumps)
        if self.buy_sell_ratio_5m < 0.2 && self.sells_5m > 5 {
            return false;  // Too many sells, likely dumping
        }
        
        true
    }
    
    /// Get momentum score (0-100)
    pub fn momentum_score(&self) -> f64 {
        let mut score: f64 = 50.0;
        
        // Volume momentum
        if self.volume_5m > 1000.0 {
            score += 10.0;
        }
        
        // Buy pressure
        if self.buy_sell_ratio_5m > 2.0 {
            score += 15.0;
        } else if self.buy_sell_ratio_5m > 1.0 {
            score += 8.0;
        } else if self.buy_sell_ratio_5m < 0.5 {
            score -= 15.0;
        }
        
        // Price momentum
        if self.price_change_5m > 10.0 {
            score += 10.0;
        } else if self.price_change_5m > 5.0 {
            score += 5.0;
        } else if self.price_change_5m < -10.0 {
            score -= 15.0;
        }
        
        // Fresh tokens get boost
        if self.pair_age_sec < 300 && self.pair_age_sec > 0 {
            score += 10.0;  // < 5 minutes old
        }
        
        score.clamp(0.0, 100.0)
    }
}

/// DexScreener API client
pub struct DexScreenerClient {
    client: Client,
}

impl DexScreenerClient {
    pub fn new() -> Self {
        let client = Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .build()
            .expect("Failed to create HTTP client");
        
        Self { client }
    }
    
    /// Get token data by mint address
    pub async fn get_token(&self, mint_address: &str) -> Result<Option<DexTokenData>> {
        let url = format!("{}/dex/tokens/{}", DEXSCREENER_API, mint_address);
        
        debug!("🔍 DexScreener: Fetching {}", mint_address);
        
        let response = self.client
            .get(&url)
            .header("Accept", "application/json")
            .send()
            .await?;
        
        if !response.status().is_success() {
            warn!("DexScreener API error: {}", response.status());
            return Ok(None);
        }
        
        let data: DexTokenResponse = response.json().await?;
        
        // Find Solana pair (prioritize raydium, then any)
        let pairs = data.pairs.unwrap_or_default();
        
        let solana_pairs: Vec<_> = pairs
            .into_iter()
            .filter(|p| p.chain_id == "solana")
            .collect();
        
        if solana_pairs.is_empty() {
            debug!("No Solana pairs found for {}", mint_address);
            return Ok(None);
        }
        
        // Prefer Raydium, then highest liquidity
        let best_pair = solana_pairs
            .iter()
            .filter(|p| p.dex_id == "raydium")
            .next()
            .or_else(|| {
                solana_pairs
                    .iter()
                    .max_by(|a, b| {
                        let liq_a = a.liquidity.as_ref().and_then(|l| l.usd).unwrap_or(0.0);
                        let liq_b = b.liquidity.as_ref().and_then(|l| l.usd).unwrap_or(0.0);
                        liq_a.partial_cmp(&liq_b).unwrap()
                    })
            });
        
        match best_pair {
            Some(pair) => Ok(Some(self.convert_pair_to_token_data(pair, mint_address))),
            None => Ok(None),
        }
    }
    
    /// Convert DexPair to our DexTokenData struct
    fn convert_pair_to_token_data(&self, pair: &DexPair, mint_address: &str) -> DexTokenData {
        let txns = pair.transactions.as_ref();
        let volume = pair.volume.as_ref();
        let price_change = pair.price_change.as_ref();
        let liquidity = pair.liquidity.as_ref();
        
        let buys_5m = txns.and_then(|t| t.m5.as_ref()).and_then(|p| p.buys).unwrap_or(0);
        let sells_5m = txns.and_then(|t| t.m5.as_ref()).and_then(|p| p.sells).unwrap_or(0);
        let buys_1h = txns.and_then(|t| t.h1.as_ref()).and_then(|p| p.buys).unwrap_or(0);
        let sells_1h = txns.and_then(|t| t.h1.as_ref()).and_then(|p| p.sells).unwrap_or(0);
        
        // Calculate age
        let pair_age_sec = pair.pair_created_at
            .map(|ts| {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_millis() as i64;
                (now - ts) / 1000
            })
            .unwrap_or(0);
        
        DexTokenData {
            mint_address: mint_address.to_string(),
            symbol: pair.base_token.symbol.clone().unwrap_or_default(),
            name: pair.base_token.name.clone().unwrap_or_default(),
            price_usd: pair.price_usd.as_ref()
                .and_then(|p| p.parse().ok())
                .unwrap_or(0.0),
            price_native: pair.price_native.as_ref()
                .and_then(|p| p.parse().ok())
                .unwrap_or(0.0),
            liquidity_usd: liquidity.and_then(|l| l.usd).unwrap_or(0.0),
            fdv: pair.fully_diluted_valuation.unwrap_or(0.0),
            volume_5m: volume.and_then(|v| v.m5).unwrap_or(0.0),
            volume_1h: volume.and_then(|v| v.h1).unwrap_or(0.0),
            volume_24h: volume.and_then(|v| v.h24).unwrap_or(0.0),
            buys_5m,
            sells_5m,
            buys_1h,
            sells_1h,
            price_change_5m: price_change.and_then(|p| p.m5).unwrap_or(0.0),
            price_change_1h: price_change.and_then(|p| p.h1).unwrap_or(0.0),
            pair_age_sec,
            buy_sell_ratio_5m: if sells_5m > 0 {
                buys_5m as f64 / sells_5m as f64
            } else if buys_5m > 0 {
                10.0  // All buys, no sells
            } else {
                1.0  // No activity
            },
            buy_sell_ratio_1h: if sells_1h > 0 {
                buys_1h as f64 / sells_1h as f64
            } else if buys_1h > 0 {
                10.0
            } else {
                1.0
            },
            dex_id: pair.dex_id.clone(),
            dexscreener_url: pair.url.clone().unwrap_or_else(|| {
                format!("https://dexscreener.com/solana/{}", mint_address)
            }),
        }
    }
    
    /// Search for new tokens (trending)
    pub async fn search_trending(&self, query: &str) -> Result<Vec<DexTokenData>> {
        let url = format!("https://api.dexscreener.com/latest/dex/search?q={}", query);
        
        let response = self.client
            .get(&url)
            .header("Accept", "application/json")
            .send()
            .await?;
        
        if !response.status().is_success() {
            return Ok(vec![]);
        }
        
        let data: DexTokenResponse = response.json().await?;
        
        let tokens: Vec<DexTokenData> = data.pairs
            .unwrap_or_default()
            .iter()
            .filter(|p| p.chain_id == "solana")
            .map(|p| self.convert_pair_to_token_data(p, &p.base_token.address))
            .collect();
        
        Ok(tokens)
    }
}

impl Default for DexScreenerClient {
    fn default() -> Self {
        Self::new()
    }
}

// ============================================================================
// TESTS
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_momentum_score() {
        let token = DexTokenData {
            mint_address: "test".to_string(),
            symbol: "TEST".to_string(),
            name: "Test Token".to_string(),
            price_usd: 0.001,
            price_native: 0.00001,
            liquidity_usd: 10000.0,
            fdv: 100000.0,
            volume_5m: 5000.0,
            volume_1h: 50000.0,
            volume_24h: 500000.0,
            buys_5m: 50,
            sells_5m: 10,
            buys_1h: 500,
            sells_1h: 100,
            price_change_5m: 15.0,
            price_change_1h: 50.0,
            pair_age_sec: 120,
            buy_sell_ratio_5m: 5.0,
            buy_sell_ratio_1h: 5.0,
            dex_id: "raydium".to_string(),
            dexscreener_url: "https://dexscreener.com".to_string(),
        };
        
        let score = token.momentum_score();
        assert!(score > 70.0, "Expected high momentum score");
    }
    
    #[test]
    fn test_quality_filter() {
        // Good token
        let good_token = DexTokenData {
            mint_address: "test".to_string(),
            symbol: "TEST".to_string(),
            name: "Test Token".to_string(),
            price_usd: 0.001,
            price_native: 0.00001,
            liquidity_usd: 1000.0,
            fdv: 10000.0,
            volume_5m: 500.0,
            volume_1h: 5000.0,
            volume_24h: 50000.0,
            buys_5m: 10,
            sells_5m: 5,
            buys_1h: 100,
            sells_1h: 50,
            price_change_5m: 5.0,
            price_change_1h: 20.0,
            pair_age_sec: 60,
            buy_sell_ratio_5m: 2.0,
            buy_sell_ratio_1h: 2.0,
            dex_id: "raydium".to_string(),
            dexscreener_url: "https://dexscreener.com".to_string(),
        };
        
        assert!(good_token.passes_quality_filter());
        
        // Bad token - low liquidity
        let bad_token = DexTokenData {
            liquidity_usd: 10.0,
            ..good_token.clone()
        };
        
        assert!(!bad_token.passes_quality_filter());
    }
}
