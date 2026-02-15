//! Force-sell all tokens in wallet (emergency cleanup)

use anyhow::{Result, Context};
use pump_sniper::{Config, Trader, Database};
use solana_client::rpc_client::RpcClient;
use std::sync::Arc;
use tracing::{info, Level};
use tracing_subscriber;

#[tokio::main]
async fn main() -> Result<()> {
    // Setup logging
    tracing_subscriber::fmt()
        .with_max_level(Level::INFO)
        .init();
    
    info!("🚨 FORCE SELL ALL TOKENS");
    info!("====================================");
    
    // Load config
    let config = Config::load().context("Failed to load configuration")?;
    let config = Arc::new(config);
    
    // Create RPC client
    let rpc_client = Arc::new(RpcClient::new(config.rpc.rpc_url.clone()));
    
    // Create database
    let database = Arc::new(Database::new(&config.database.database_path)
        .await
        .context("Failed to initialize database")?);
    
    // Create trader
    let trader = Arc::new(Trader::new(
        Arc::clone(&config),
        Arc::clone(&rpc_client),
        Arc::clone(&database),
    ).context("Failed to initialize trader")?);
    
    // Execute force sell
    match trader.force_sell_all_wallet_tokens().await {
        Ok(count) => {
            info!("✅ Successfully sold {} tokens", count);
            Ok(())
        }
        Err(e) => {
            eprintln!("❌ Force sell failed: {:?}", e);
            Err(e)
        }
    }
}
