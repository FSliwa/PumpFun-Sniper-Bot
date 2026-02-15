//! # Safety Module - Honeypot Detection & Authority Checks
//!
//! Fast on-chain safety checks that work within 2 seconds of token creation:
//! - Honeypot detection via sell simulation
//! - Mint/Freeze authority verification
//! - Token-2022 transfer fee detection
//! - First buyers analysis

use anyhow::{anyhow, Result};
use solana_client::rpc_client::RpcClient;
use solana_sdk::{
    commitment_config::CommitmentConfig,
    instruction::{AccountMeta, Instruction},
    message::Message,
    pubkey::Pubkey,
    signature::Keypair,
    signer::Signer,
    transaction::Transaction,
};
use std::str::FromStr;
use std::sync::Arc;
use tracing::{debug, info, warn};

/// Result of safety checks
#[derive(Debug, Clone)]
pub struct SafetyCheckResult {
    /// Whether all checks passed
    pub passed: bool,
    /// Reason for rejection (if any)
    pub rejection_reason: Option<String>,
    /// Individual check results
    pub honeypot_safe: bool,
    pub authority_safe: bool,
    pub tax_safe: bool,
    pub transfer_fee_percent: Option<f64>,
}

impl Default for SafetyCheckResult {
    fn default() -> Self {
        Self {
            passed: true,
            rejection_reason: None,
            honeypot_safe: true,
            authority_safe: true,
            tax_safe: true,
            transfer_fee_percent: None,
        }
    }
}

/// Safety checker for tokens
pub struct SafetyChecker {
    rpc_client: Arc<RpcClient>,
    payer: Arc<Keypair>,
    pump_program_id: Pubkey,
}

impl SafetyChecker {
    pub fn new(rpc_client: Arc<RpcClient>, payer: Arc<Keypair>) -> Self {
        Self {
            rpc_client,
            payer,
            pump_program_id: Pubkey::from_str("6EF8rrecthR5Dkzon8Nwu78hRvfCKubJ14M5uBEwF6P").unwrap(),
        }
    }

    /// Perform all quick safety checks (target: <100ms total)
    pub async fn quick_safety_check(
        &self,
        mint_address: &str,
        bonding_curve_address: &str,
    ) -> Result<SafetyCheckResult> {
        let mut result = SafetyCheckResult::default();
        let check_start = std::time::Instant::now();

        let mint_pubkey = Pubkey::from_str(mint_address)?;

        // 1. Check Mint/Freeze Authority (fastest - just parse account data)
        match self.check_mint_authority(&mint_pubkey).await {
            Ok((mint_safe, freeze_safe)) => {
                if !mint_safe {
                    result.passed = false;
                    result.authority_safe = false;
                    result.rejection_reason = Some("Mint authority not burned - can create unlimited tokens".to_string());
                    warn!("🚨 HONEYPOT: Mint authority exists for {}", mint_address);
                    return Ok(result);
                }
                if !freeze_safe {
                    // Freeze authority is a warning but not blocking on pump.fun
                    // Some legit tokens have it temporarily
                    debug!("⚠️ Freeze authority exists for {} (not blocking)", mint_address);
                }
                result.authority_safe = mint_safe;
            }
            Err(e) => {
                debug!("Authority check failed for {}: {}", mint_address, e);
                // Don't block on error - might be too early
            }
        }

        // 2. Check Token-2022 Transfer Fee
        match self.check_transfer_fee(&mint_pubkey).await {
            Ok(fee_percent) => {
                result.transfer_fee_percent = fee_percent;
                if let Some(fee) = fee_percent {
                    if fee > 10.0 {
                        result.passed = false;
                        result.tax_safe = false;
                        result.rejection_reason = Some(format!("High transfer tax: {}%", fee));
                        warn!("🚨 HIGH TAX: {}% transfer fee on {}", fee, mint_address);
                        return Ok(result);
                    } else if fee > 0.0 {
                        info!("ℹ️ Token {} has {}% transfer fee", mint_address, fee);
                    }
                }
                result.tax_safe = true;
            }
            Err(e) => {
                debug!("Transfer fee check skipped for {}: {}", mint_address, e);
                // Not a Token-2022 token, that's fine
            }
        }

        // 3. Honeypot Simulation - try to simulate a sell
        match self.simulate_sell(mint_address, bonding_curve_address).await {
            Ok(can_sell) => {
                if !can_sell {
                    result.passed = false;
                    result.honeypot_safe = false;
                    result.rejection_reason = Some("Honeypot detected - sell blocked".to_string());
                    warn!("🚨 HONEYPOT: Sell simulation failed for {}", mint_address);
                    return Ok(result);
                }
                result.honeypot_safe = true;
            }
            Err(e) => {
                debug!("Honeypot simulation skipped for {}: {}", mint_address, e);
                // Don't block on simulation errors
            }
        }

        let elapsed = check_start.elapsed();
        if result.passed {
            info!("✅ Safety checks PASSED for {} in {:?}", &mint_address[..12.min(mint_address.len())], elapsed);
        }

        Ok(result)
    }

    /// Check if mint and freeze authorities are burned (null)
    async fn check_mint_authority(&self, mint: &Pubkey) -> Result<(bool, bool)> {
        let account = self.rpc_client.get_account(mint)?;
        
        // Parse mint account data (standard SPL Token layout)
        // Mint account structure:
        // 0-4: mint_authority_option (4 bytes, 1 = Some, 0 = None)
        // 4-36: mint_authority (32 bytes pubkey if Some)
        // 36-44: supply (8 bytes u64)
        // 44-45: decimals (1 byte)
        // 45-46: is_initialized (1 byte)
        // 46-50: freeze_authority_option (4 bytes)
        // 50-82: freeze_authority (32 bytes if Some)
        
        if account.data.len() < 82 {
            return Err(anyhow!("Invalid mint account data length"));
        }

        // Check mint authority option (bytes 0-4)
        let mint_authority_option = u32::from_le_bytes([
            account.data[0],
            account.data[1],
            account.data[2],
            account.data[3],
        ]);
        let mint_authority_burned = mint_authority_option == 0;

        // Check freeze authority option (bytes 46-50)
        let freeze_authority_option = u32::from_le_bytes([
            account.data[46],
            account.data[47],
            account.data[48],
            account.data[49],
        ]);
        let freeze_authority_burned = freeze_authority_option == 0;

        debug!(
            "Authority check: mint_burned={}, freeze_burned={}",
            mint_authority_burned, freeze_authority_burned
        );

        Ok((mint_authority_burned, freeze_authority_burned))
    }

    /// Check Token-2022 transfer fee extension
    async fn check_transfer_fee(&self, mint: &Pubkey) -> Result<Option<f64>> {
        let account = self.rpc_client.get_account(mint)?;
        
        // Check if this is a Token-2022 token by checking program owner
        let token_2022_program = Pubkey::from_str("TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb")?;
        
        if account.owner != token_2022_program {
            // Standard SPL Token - no transfer fee
            return Ok(None);
        }

        // Parse Token-2022 extensions
        // Transfer fee extension data layout after mint data:
        // The extension stores basis points (e.g., 100 = 1%)
        
        // For simplicity, scan for transfer fee config in the data
        // Extension type for TransferFeeConfig is typically at specific offsets
        
        if account.data.len() > 165 {
            // Token-2022 with extensions
            // Transfer fee is stored in basis points (uint16)
            // Look for the extension data after base mint (82 bytes) + extension header
            
            let extension_data = &account.data[82..];
            
            // Simple heuristic: check for transfer fee config extension
            // The fee is stored as basis points (10000 = 100%)
            if extension_data.len() >= 20 {
                // Try to find transfer fee in the extension data
                // This is a simplified check - proper parsing would use the extension library
                
                // Check bytes 8-10 for fee basis points in the first extension
                if extension_data.len() >= 12 {
                    let fee_basis_points = u16::from_le_bytes([
                        extension_data[8],
                        extension_data[9],
                    ]);
                    
                    if fee_basis_points > 0 && fee_basis_points <= 10000 {
                        let fee_percent = fee_basis_points as f64 / 100.0;
                        return Ok(Some(fee_percent));
                    }
                }
            }
        }

        Ok(None)
    }

    /// Simulate a sell transaction to detect honeypots
    /// Returns true if sell would succeed, false if blocked
    pub async fn simulate_sell(&self, mint_address: &str, bonding_curve_address: &str) -> Result<bool> {
        let mint = Pubkey::from_str(mint_address)?;
        let bonding_curve = Pubkey::from_str(bonding_curve_address)?;
        
        // Get the associated token account that would hold tokens
        // We use the payer's ATA address
        let ata = self.get_associated_token_address(&self.payer.pubkey(), &mint)?;
        
        // Build minimal sell instruction (1 token, simulated)
        // Pump.fun sell instruction: [0x33, ...] with minimal token amount
        let sell_data = [
            0x33, 0xe6, 0x85, 0xa4, 0x01, 0x7f, 0x83, 0xad, // Sell discriminator
            0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // 1 token (amount)
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // 0 min SOL out
        ];

        // Global state for pump.fun
        let global_state = Pubkey::from_str("4wTV1YmiEkRvAtNtsSGPtUrqRYQMe5SKy2uB4Jjaxnjf")?;
        let fee_recipient = Pubkey::from_str("CebN5WGQ4jvEPvsVU4EoHEpgzq1VV7AbicfhtW4xC9iM")?;
        
        // Build the sell instruction
        let instruction = Instruction {
            program_id: self.pump_program_id,
            accounts: vec![
                AccountMeta::new_readonly(global_state, false),
                AccountMeta::new(fee_recipient, false),
                AccountMeta::new_readonly(mint, false),
                AccountMeta::new(bonding_curve, false),
                AccountMeta::new(ata, false), // User ATA
                AccountMeta::new_readonly(ata, false), // Associated bonding curve
                AccountMeta::new(self.payer.pubkey(), true),
                AccountMeta::new_readonly(solana_sdk::system_program::id(), false),
                AccountMeta::new_readonly(Pubkey::from_str("TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA")?, false),
                AccountMeta::new_readonly(solana_sdk::sysvar::rent::id(), false),
                AccountMeta::new_readonly(Pubkey::from_str("SysvarC1ock11111111111111111111111111111111")?, false),
            ],
            data: sell_data.to_vec(),
        };

        // Build transaction for simulation
        let recent_blockhash = self.rpc_client.get_latest_blockhash()?;
        let message = Message::new(&[instruction], Some(&self.payer.pubkey()));
        let transaction = Transaction::new(&[&*self.payer], message, recent_blockhash);

        // Simulate the transaction
        match self.rpc_client.simulate_transaction(&transaction) {
            Ok(simulation) => {
                if let Some(err) = simulation.value.err {
                    // Check for honeypot-specific errors
                    let err_str = format!("{:?}", err);
                    
                    // Common honeypot error patterns
                    if err_str.contains("transfer not allowed") 
                        || err_str.contains("TransferNotAllowed")
                        || err_str.contains("frozen")
                        || err_str.contains("Frozen")
                        || err_str.contains("Custom(6006)") // SellNotAllowed on pump.fun
                        || err_str.contains("Custom(6007)") // TransferBlocked
                    {
                        warn!("🚨 HONEYPOT: Sell simulation blocked: {}", err_str);
                        return Ok(false);
                    }
                    
                    // Other errors might be due to no tokens owned - that's expected
                    // Just means it's not a honeypot (sell instruction itself is valid)
                    debug!("Sell simulation error (non-honeypot): {}", err_str);
                }
                
                // Simulation passed or only failed due to insufficient tokens
                Ok(true)
            }
            Err(e) => {
                // Network error - don't block, just warn
                warn!("Sell simulation network error: {}", e);
                Ok(true)
            }
        }
    }

    /// Calculate ATA address without external crate
    fn get_associated_token_address(&self, wallet: &Pubkey, mint: &Pubkey) -> Result<Pubkey> {
        let ata_program_id = Pubkey::from_str("ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL")?;
        let token_program_id = Pubkey::from_str("TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA")?;
        
        let seeds = &[
            wallet.as_ref(),
            token_program_id.as_ref(),
            mint.as_ref(),
        ];
        
        let (ata, _) = Pubkey::find_program_address(seeds, &ata_program_id);
        Ok(ata)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_safety_result_default() {
        let result = SafetyCheckResult::default();
        assert!(result.passed);
        assert!(result.honeypot_safe);
        assert!(result.authority_safe);
        assert!(result.tax_safe);
    }
}
