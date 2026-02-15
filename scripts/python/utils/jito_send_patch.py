# Read trader.rs
with open("src/trader.rs", "r") as f:
    content = f.read()

# 1. Add send_transaction_jito method right after send_transaction
jito_send_method = '''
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

# Find send_transaction end and add jito method after
old_send_end = '''        Err(anyhow::anyhow!("Transaction send failed after {} attempts: {:?}", max_retries, last_error))
    }'''

new_send_end = '''        Err(anyhow::anyhow!("Transaction send failed after {} attempts: {:?}", max_retries, last_error))
    }
''' + jito_send_method

content = content.replace(old_send_end, new_send_end, 1)

# 2. Change buy() to use send_transaction_jito
old_buy_send = "let signature = match self.send_transaction(transaction).await {"
new_buy_send = '''let signature = match if self.use_jito {
            self.send_transaction_jito(transaction, true).await  // High priority for buy
        } else {
            self.send_transaction(transaction).await
        } {'''

content = content.replace(old_buy_send, new_buy_send, 1)

# Write back
with open("src/trader.rs", "w") as f:
    f.write(content)

print("Jito send method and buy() modification added!")
