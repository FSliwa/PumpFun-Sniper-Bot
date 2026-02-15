//! # Zero-Copy Parsing Module
//! 
//! Szybki parsing danych bonding curve używając bytemuck.
//! Eliminuje kosztowne alokacje i deserializację.
//! 
//! Layout bonding curve (49 bytes total):
//! - [0..8]: discriminator
//! - [8..16]: virtual_token_reserves (u64)
//! - [16..24]: virtual_sol_reserves (u64)  
//! - [24..32]: real_token_reserves (u64)
//! - [32..40]: real_sol_reserves (u64)
//! - [40..48]: total_supply (u64)
//! - [48]: complete (bool)
//! - [49..81]: creator (Pubkey, 32 bytes)

use bytemuck::{Pod, Zeroable};
use std::mem::size_of;

/// Discriminator for bonding curve accounts (first 8 bytes)
pub const BONDING_CURVE_DISCRIMINATOR: [u8; 8] = [23, 183, 248, 55, 96, 216, 172, 96];

/// Rozmiar głównych danych bonding curve (bez creatora)
pub const BONDING_CURVE_DATA_SIZE: usize = 49;

/// Rozmiar pełnego konta bonding curve
pub const BONDING_CURVE_FULL_SIZE: usize = 81;

/// Zero-copy struktura bonding curve (core data only)
#[repr(C, packed)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct BondingCurveRaw {
    /// Account discriminator
    pub discriminator: [u8; 8],
    
    /// Virtual token reserves (lamports equivalent)
    pub virtual_token_reserves: u64,
    
    /// Virtual SOL reserves (lamports)
    pub virtual_sol_reserves: u64,
    
    /// Real token reserves 
    pub real_token_reserves: u64,
    
    /// Real SOL reserves (lamports)
    pub real_sol_reserves: u64,
    
    /// Total supply
    pub total_supply: u64,
    
    /// Complete flag (migrated to Raydium)
    pub complete: u8,
}

/// Parsed bonding curve data with calculated values
#[derive(Debug, Clone)]
pub struct ParsedBondingCurve {
    /// Virtual token reserves
    pub virtual_token: u64,
    
    /// Virtual SOL reserves (lamports)
    pub virtual_sol: u64,
    
    /// Real token reserves
    pub real_token: u64,
    
    /// Real SOL reserves (lamports)
    pub real_sol: u64,
    
    /// Total supply
    pub total_supply: u64,
    
    /// Is complete (migrated)
    pub is_complete: bool,
    
    /// Creator pubkey (if available)
    pub creator: Option<[u8; 32]>,
    
    // === Calculated values ===
    
    /// Current price (SOL per token)
    pub price: f64,
    
    /// Market cap in SOL
    pub market_cap_sol: f64,
    
    /// Progress to migration (0-100%)
    pub migration_progress: f64,
}

impl BondingCurveRaw {
    /// Parse raw bytes into BondingCurveRaw (zero-copy)
    #[inline(always)]
    pub fn from_bytes(data: &[u8]) -> Option<&Self> {
        if data.len() < size_of::<Self>() {
            return None;
        }
        
        // Verify discriminator
        if &data[0..8] != &BONDING_CURVE_DISCRIMINATOR {
            return None;
        }
        
        // Zero-copy cast
        Some(bytemuck::from_bytes(&data[0..size_of::<Self>()]))
    }
    
    /// Parse into full ParsedBondingCurve with calculations
    #[inline]
    pub fn parse(&self, data: &[u8]) -> ParsedBondingCurve {
        // Extract creator if data is long enough
        let creator = if data.len() >= BONDING_CURVE_FULL_SIZE {
            let mut creator_bytes = [0u8; 32];
            creator_bytes.copy_from_slice(&data[49..81]);
            Some(creator_bytes)
        } else {
            None
        };
        
        let virtual_token = self.virtual_token_reserves;
        let virtual_sol = self.virtual_sol_reserves;
        
        // Calculate price
        let price = if virtual_token > 0 {
            (virtual_sol as f64) / (virtual_token as f64)
        } else {
            0.0
        };
        
        // Market cap = price * total_supply
        let market_cap_sol = price * (self.total_supply as f64) / 1e9; // Convert to SOL
        
        // Migration progress (bonding curve fills up to ~85 SOL)
        let migration_threshold_lamports = 85_000_000_000u64; // 85 SOL
        let migration_progress = ((self.real_sol_reserves as f64) / (migration_threshold_lamports as f64) * 100.0).min(100.0);
        
        ParsedBondingCurve {
            virtual_token,
            virtual_sol,
            real_token: self.real_token_reserves,
            real_sol: self.real_sol_reserves,
            total_supply: self.total_supply,
            is_complete: self.complete != 0,
            creator,
            price,
            market_cap_sol,
            migration_progress,
        }
    }
}

/// Szybkie parsowanie tylko ceny (minimal allocation)
#[inline(always)]
pub fn parse_price_only(data: &[u8]) -> Option<f64> {
    if data.len() < 24 {
        return None;
    }
    
    // Skip discriminator verification for speed
    let virtual_token = u64::from_le_bytes(data[8..16].try_into().ok()?);
    let virtual_sol = u64::from_le_bytes(data[16..24].try_into().ok()?);
    
    if virtual_token == 0 {
        return None;
    }
    
    Some((virtual_sol as f64) / (virtual_token as f64))
}

/// Szybkie sprawdzenie czy complete (migrated)
#[inline(always)]
pub fn is_complete(data: &[u8]) -> bool {
    if data.len() < 49 {
        return false;
    }
    data[48] != 0
}

/// Parse multiple bonding curves in batch
pub fn parse_batch(accounts: &[Option<Vec<u8>>]) -> Vec<Option<ParsedBondingCurve>> {
    accounts.iter().map(|opt| {
        opt.as_ref().and_then(|data| {
            BondingCurveRaw::from_bytes(data).map(|raw| raw.parse(data))
        })
    }).collect()
}

/// Batch price parsing (for monitoring)
pub fn parse_prices_batch(accounts: &[Option<Vec<u8>>]) -> Vec<Option<f64>> {
    accounts.iter().map(|opt| {
        opt.as_ref().and_then(|data| parse_price_only(data))
    }).collect()
}

/// Calculate buy/sell amounts using constant product formula
pub mod calculations {
    use super::*;
    
    /// Fee percentage (1% = 0.01)
    pub const FEE_RATE: f64 = 0.01;
    
    /// Calculate tokens received for SOL input (buy)
    #[inline]
    pub fn calculate_buy_tokens(
        virtual_sol: u64,
        virtual_token: u64,
        sol_amount_lamports: u64,
    ) -> u64 {
        // Constant product: k = virtual_sol * virtual_token
        // After buy: (virtual_sol + sol_in) * (virtual_token - tokens_out) = k
        // tokens_out = virtual_token - k / (virtual_sol + sol_in)
        
        let sol_after_fee = sol_amount_lamports as f64 * (1.0 - FEE_RATE);
        let k = (virtual_sol as f64) * (virtual_token as f64);
        let new_sol = virtual_sol as f64 + sol_after_fee;
        let new_token = k / new_sol;
        let tokens_out = virtual_token as f64 - new_token;
        
        tokens_out.max(0.0) as u64
    }
    
    /// Calculate SOL received for token input (sell)
    #[inline]
    pub fn calculate_sell_sol(
        virtual_sol: u64,
        virtual_token: u64,
        token_amount: u64,
    ) -> u64 {
        // Constant product: k = virtual_sol * virtual_token
        // After sell: (virtual_sol - sol_out) * (virtual_token + tokens_in) = k
        // sol_out = virtual_sol - k / (virtual_token + tokens_in)
        
        let k = (virtual_sol as f64) * (virtual_token as f64);
        let new_token = virtual_token as f64 + token_amount as f64;
        let new_sol = k / new_token;
        let sol_out_before_fee = virtual_sol as f64 - new_sol;
        let sol_out = sol_out_before_fee * (1.0 - FEE_RATE);
        
        sol_out.max(0.0) as u64
    }
    
    /// Calculate price impact for a trade
    #[inline]
    pub fn calculate_price_impact(
        virtual_sol: u64,
        virtual_token: u64,
        sol_amount_lamports: u64,
        is_buy: bool,
    ) -> f64 {
        let price_before = (virtual_sol as f64) / (virtual_token as f64);
        
        let price_after = if is_buy {
            let new_sol = virtual_sol as f64 + sol_amount_lamports as f64;
            let tokens_out = calculate_buy_tokens(virtual_sol, virtual_token, sol_amount_lamports);
            let new_token = virtual_token as f64 - tokens_out as f64;
            new_sol / new_token
        } else {
            // For sell, estimate token amount from SOL value
            let est_tokens = (sol_amount_lamports as f64 / price_before) as u64;
            let new_token = virtual_token as f64 + est_tokens as f64;
            let sol_out = calculate_sell_sol(virtual_sol, virtual_token, est_tokens);
            let new_sol = virtual_sol as f64 - sol_out as f64;
            new_sol / new_token
        };
        
        ((price_after - price_before) / price_before * 100.0).abs()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_parse_price_only() {
        // Simulated bonding curve data
        let mut data = vec![0u8; 49];
        
        // Set virtual_token = 1_000_000_000 (1B tokens)
        data[8..16].copy_from_slice(&1_000_000_000u64.to_le_bytes());
        
        // Set virtual_sol = 30_000_000_000 (30 SOL in lamports)
        data[16..24].copy_from_slice(&30_000_000_000u64.to_le_bytes());
        
        let price = parse_price_only(&data).unwrap();
        assert!((price - 30.0).abs() < 0.001);
    }
    
    #[test]
    fn test_is_complete() {
        let mut data = vec![0u8; 49];
        assert!(!is_complete(&data));
        
        data[48] = 1;
        assert!(is_complete(&data));
    }
    
    #[test]
    fn test_buy_calculation() {
        use calculations::*;
        
        // 30 SOL virtual, 1B tokens virtual
        let virtual_sol = 30_000_000_000u64;
        let virtual_token = 1_000_000_000u64;
        
        // Buy with 1 SOL
        let tokens = calculate_buy_tokens(virtual_sol, virtual_token, 1_000_000_000);
        
        // Should get roughly 32M tokens (with slippage)
        assert!(tokens > 30_000_000);
        assert!(tokens < 35_000_000);
    }
    
    #[test]
    fn test_price_impact() {
        use calculations::*;
        
        let virtual_sol = 30_000_000_000u64;
        let virtual_token = 1_000_000_000u64;
        
        // Small trade = small impact
        let impact_small = calculate_price_impact(virtual_sol, virtual_token, 100_000_000, true);
        assert!(impact_small < 1.0);
        
        // Large trade = larger impact
        let impact_large = calculate_price_impact(virtual_sol, virtual_token, 5_000_000_000, true);
        assert!(impact_large > 10.0);
    }
}
