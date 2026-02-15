# Read trader.rs
with open("src/trader.rs", "r") as f:
    content = f.read()

# Fix send_transaction_jito to match the actual jito.rs signature
old_method = '''    /// Sends a transaction via Jito Bundle for priority execution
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
    }'''

new_method = '''    /// Sends a transaction via Jito Bundle for priority execution
    async fn send_transaction_jito(&self, transaction: Transaction, use_high_tip: bool) -> Result<Signature> {
        if let Some(ref jito_manager) = self.jito_manager {
            // Get dynamic tip based on priority
            let tip_lamports = if use_high_tip {
                jito_manager.get_dynamic_tip(TipPriority::High)
            } else {
                jito_manager.get_dynamic_tip(TipPriority::Medium)
            };
            
            // Get recent blockhash
            let blockhash = self.get_recent_blockhash().await?;
            
            info!("🚀 Sending via Jito Bundle with {} lamports tip...", tip_lamports);
            
            match jito_manager.send_bundle(&transaction, Some(tip_lamports), blockhash).await {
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
    }'''

if old_method in content:
    content = content.replace(old_method, new_method)
    print("Fixed send_transaction_jito signature!")
else:
    print("ERROR: Pattern not found")

# Write back
with open("src/trader.rs", "w") as f:
    f.write(content)
