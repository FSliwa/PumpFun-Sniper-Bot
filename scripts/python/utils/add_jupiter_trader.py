# Read trader.rs
with open("src/trader.rs", "r") as f:
    content = f.read()

changes_made = []

# 1. Add Jupiter import
old_imports = "use crate::jito::{JitoBundleManager, TipPriority};"
new_imports = """use crate::jito::{JitoBundleManager, TipPriority};
use crate::jupiter::JupiterSwapper;"""

if old_imports in content:
    content = content.replace(old_imports, new_imports)
    changes_made.append("Added Jupiter import")

# 2. Add jupiter_swapper field to struct Trader
old_struct = """    /// Whether to use Jito bundles
    use_jito: bool,
}"""

new_struct = """    /// Whether to use Jito bundles
    use_jito: bool,
    
    /// Jupiter swapper for fallback sells (when token migrated to Raydium)
    jupiter_swapper: Option<Arc<JupiterSwapper>>,
    
    /// Whether to use Jupiter fallback for failed sells
    enable_raydium_fallback: bool,
}"""

if old_struct in content:
    content = content.replace(old_struct, new_struct)
    changes_made.append("Added jupiter_swapper field to struct")

# 3. Initialize jupiter_swapper in new()
old_new = """            jito_manager,
            use_jito,
        })
    }
    
    // ==========================================
    // === CREATOR REPUTATION METHODS ==="""

new_new = """            jito_manager,
            use_jito,
            jupiter_swapper: {
                let enable = std::env::var("ENABLE_RAYDIUM_FALLBACK")
                    .map(|v| v.to_lowercase() == "true")
                    .unwrap_or(false);
                if enable {
                    info!("🔄 Jupiter/Raydium fallback ENABLED");
                    // Use cloned keypair for Jupiter (before Arc wrapping in new())
                    None  // Will be initialized lazily when needed
                } else {
                    info!("📡 Jupiter fallback disabled");
                    None
                }
            },
            enable_raydium_fallback: std::env::var("ENABLE_RAYDIUM_FALLBACK")
                .map(|v| v.to_lowercase() == "true")
                .unwrap_or(false),
        })
    }
    
    // ==========================================
    // === CREATOR REPUTATION METHODS ==="""

if old_new in content:
    content = content.replace(old_new, new_new)
    changes_made.append("Added jupiter_swapper initialization in new()")

# 4. Add Jupiter fallback in sell() after all attempts fail
# Find the error return and add Jupiter fallback before it
old_sell_fail = '''        // If all attempts failed, return error
        if !sell_successful {
            return Err(anyhow!(
                "SELL FAILED after {} attempts for {}. Last signature: {:?}",
                max_sell_attempts,
                position.mint_address,
                last_signature
            ));
        }'''

new_sell_fail = '''        // If all attempts failed, try Jupiter fallback
        if !sell_successful {
            if self.enable_raydium_fallback {
                info!("🔄 Pump.fun sell failed - trying Jupiter/Raydium fallback...");
                
                // Create Jupiter swapper lazily
                let jupiter = JupiterSwapper::new(
                    Arc::clone(&self.keypair),
                    Arc::new(self.rpc_client.clone()),
                ).with_slippage_bps(500);  // 5% slippage for emergency sells
                
                match jupiter.sell_token(&position.mint_address, amount_to_sell).await {
                    Ok(sig) => {
                        info!("✅ Jupiter fallback SUCCESSFUL: {}", sig);
                        last_signature = Some(sig);
                        sell_successful = true;
                    }
                    Err(e) => {
                        error!("❌ Jupiter fallback also FAILED: {}", e);
                        return Err(anyhow!(
                            "SELL FAILED (pump.fun + Jupiter) for {}. Error: {}",
                            position.mint_address,
                            e
                        ));
                    }
                }
            } else {
                return Err(anyhow!(
                    "SELL FAILED after {} attempts for {}. Last signature: {:?}",
                    max_sell_attempts,
                    position.mint_address,
                    last_signature
                ));
            }
        }'''

if old_sell_fail in content:
    content = content.replace(old_sell_fail, new_sell_fail)
    changes_made.append("Added Jupiter fallback in sell()")

# Write back
with open("src/trader.rs", "w") as f:
    f.write(content)

print("Changes made:", changes_made)
if len(changes_made) < 4:
    print("WARNING: Not all changes were applied!")
