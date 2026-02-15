# Read trader.rs
with open("src/trader.rs", "r") as f:
    content = f.read()

# Add send_transaction_jito method after send_transaction
jito_method = '''
    /// Sends a transaction via Jito Bundle for priority execution
    async fn send_transaction_jito(&self, transaction: Transaction, use_high_tip: bool) -> Result<Signature> {
        if let Some(ref jito_manager) = self.jito_manager {
            let priority = if use_high_tip {
                TipPriority::High
            } else {
                TipPriority::Medium
            };
            
            info!("🚀 Sending via Jito Bundle with {:?} priority...", priority);
            
            match jito_manager.send_bundle(transaction.clone(), priority).await {
                Ok(bundle_id) => {
                    info!("✅ Jito bundle submitted: {}", bundle_id);
                    // Return the transaction signature
                    return Ok(transaction.signatures[0]);
                }
                Err(e) => {
                    warn!("⚠️ Jito bundle failed ({}), falling back to standard RPC", e);
                    // Fallback to standard send
                    return self.send_transaction(transaction).await;
                }
            }
        } else {
            // No Jito manager, use standard
            self.send_transaction(transaction).await
        }
    }

'''

# Find the end of send_transaction and insert after
old_pattern = '''        error!("❌ ALL TRANSACTION ATTEMPTS FAILED after {} tries. Last error: {:?}", max_retries, last_error);
        Err(anyhow!(
            "Transaction failed after {} attempts: {:?}",
            max_retries,
            last_error
        ))
    }
    
    /// Verifies if a transaction was successful on-chain'''

new_pattern = '''        error!("❌ ALL TRANSACTION ATTEMPTS FAILED after {} tries. Last error: {:?}", max_retries, last_error);
        Err(anyhow!(
            "Transaction failed after {} attempts: {:?}",
            max_retries,
            last_error
        ))
    }
''' + jito_method + '''    /// Verifies if a transaction was successful on-chain'''

if old_pattern in content:
    content = content.replace(old_pattern, new_pattern)
    print("Added send_transaction_jito method!")
else:
    print("ERROR: Pattern not found!")

# Write back
with open("src/trader.rs", "w") as f:
    f.write(content)
