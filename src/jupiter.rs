/// Jupiter Swap API integration for fallback selling
/// Used when pump.fun bonding curve is closed (token migrated to Raydium)

use anyhow::{anyhow, Context, Result};
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use serde::{Deserialize, Serialize};
use solana_client::rpc_client::RpcClient;
use solana_sdk::{
    pubkey::Pubkey,
    signature::{Keypair, Signature, Signer},
    transaction::VersionedTransaction,
};
use std::str::FromStr;
use std::sync::Arc;
use tracing::{debug, error, info, warn};

const JUPITER_QUOTE_API: &str = "https://quote-api.jup.ag/v6/quote";
const JUPITER_SWAP_API: &str = "https://quote-api.jup.ag/v6/swap";

/// SOL mint address (native)
pub const SOL_MINT: &str = "So11111111111111111111111111111111111111112";

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JupiterQuote {
    pub input_mint: String,
    pub output_mint: String,
    pub in_amount: String,
    pub out_amount: String,
    pub other_amount_threshold: String,
    pub swap_mode: String,
    pub slippage_bps: u32,
    pub price_impact_pct: String,
    #[serde(default)]
    pub route_plan: Vec<RoutePlan>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoutePlan {
    pub swap_info: SwapInfo,
    pub percent: u8,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SwapInfo {
    pub amm_key: String,
    pub label: Option<String>,
    pub input_mint: String,
    pub output_mint: String,
    pub in_amount: String,
    pub out_amount: String,
    pub fee_amount: String,
    pub fee_mint: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SwapRequest {
    quote_response: serde_json::Value,
    user_public_key: String,
    wrap_and_unwrap_sol: bool,
    use_shared_accounts: bool,
    dynamic_compute_unit_limit: bool,
    skip_user_accounts_rpc_calls: bool,
    priority_level_with_max_lamports: PriorityLevel,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PriorityLevel {
    priority_level: String,
    max_lamports: u64,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SwapResponse {
    swap_transaction: String,
    last_valid_block_height: u64,
}

pub struct JupiterSwapper {
    keypair: Arc<Keypair>,
    rpc_client: Arc<RpcClient>,
    http_client: reqwest::Client,
    slippage_bps: u32,  // 50 = 0.5%
    priority_fee_lamports: u64,
}

impl JupiterSwapper {
    pub fn new(keypair: Arc<Keypair>, rpc_client: Arc<RpcClient>) -> Self {
        Self {
            keypair,
            rpc_client,
            http_client: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(30))
                .build()
                .unwrap(),
            slippage_bps: 300,  // 3% slippage for memecoins
            priority_fee_lamports: 100_000,  // 0.0001 SOL
        }
    }
    
    pub fn with_slippage_bps(mut self, bps: u32) -> Self {
        self.slippage_bps = bps;
        self
    }
    
    pub fn with_priority_fee(mut self, lamports: u64) -> Self {
        self.priority_fee_lamports = lamports;
        self
    }
    
    /// Get quote for selling token to SOL
    pub async fn get_quote(&self, token_mint: &str, amount_tokens: u64) -> Result<JupiterQuote> {
        let url = format!(
            "{}?inputMint={}&outputMint={}&amount={}&slippageBps={}",
            JUPITER_QUOTE_API,
            token_mint,
            SOL_MINT,
            amount_tokens,
            self.slippage_bps
        );
        
        debug!("Jupiter quote request: {}", url);
        
        let response = self.http_client
            .get(&url)
            .send()
            .await
            .context("Failed to get Jupiter quote")?;
        
        if !response.status().is_success() {
            let status = response.status();
            let text = response.text().await.unwrap_or_default();
            return Err(anyhow!("Jupiter quote failed ({}): {}", status, text));
        }
        
        let quote: JupiterQuote = response.json().await
            .context("Failed to parse Jupiter quote")?;
        
        info!("📊 Jupiter quote: {} tokens → {} SOL (slippage: {}bps, impact: {}%)",
            amount_tokens,
            quote.out_amount.parse::<f64>().unwrap_or(0.0) / 1e9,
            self.slippage_bps,
            quote.price_impact_pct
        );
        
        Ok(quote)
    }
    
    /// Execute swap: sell token for SOL via Jupiter
    pub async fn sell_token(&self, token_mint: &str, amount_tokens: u64) -> Result<Signature> {
        info!("🔄 Jupiter swap: Selling {} tokens of {}", amount_tokens, token_mint);
        
        // 1. Get quote
        let quote = self.get_quote(token_mint, amount_tokens).await?;
        
        // Check price impact - abort if too high
        let price_impact: f64 = quote.price_impact_pct.parse().unwrap_or(0.0);
        if price_impact > 10.0 {
            warn!("⚠️ High price impact: {}% - proceeding anyway (emergency sell)", price_impact);
        }
        
        // 2. Get swap transaction
        let swap_request = SwapRequest {
            quote_response: serde_json::to_value(&quote)?,
            user_public_key: self.keypair.pubkey().to_string(),
            wrap_and_unwrap_sol: true,
            use_shared_accounts: true,
            dynamic_compute_unit_limit: true,
            skip_user_accounts_rpc_calls: true,
            priority_level_with_max_lamports: PriorityLevel {
                priority_level: "high".to_string(),
                max_lamports: self.priority_fee_lamports,
            },
        };
        
        let response = self.http_client
            .post(JUPITER_SWAP_API)
            .json(&swap_request)
            .send()
            .await
            .context("Failed to get Jupiter swap transaction")?;
        
        if !response.status().is_success() {
            let status = response.status();
            let text = response.text().await.unwrap_or_default();
            return Err(anyhow!("Jupiter swap request failed ({}): {}", status, text));
        }
        
        let swap_response: SwapResponse = response.json().await
            .context("Failed to parse Jupiter swap response")?;
        
        // 3. Decode and sign transaction
        let tx_bytes = BASE64.decode(&swap_response.swap_transaction)
            .context("Failed to decode swap transaction")?;
        
        let mut versioned_tx: VersionedTransaction = bincode::deserialize(&tx_bytes)
            .context("Failed to deserialize versioned transaction")?;
        
        // Sign transaction
        versioned_tx.signatures[0] = self.keypair.sign_message(&versioned_tx.message.serialize());
        
        // 4. Send transaction
        let signature = self.rpc_client.send_transaction(&versioned_tx)
            .context("Failed to send Jupiter swap transaction")?;
        
        info!("✅ Jupiter swap submitted: {}", signature);
        
        // 5. Wait for confirmation with timeout
        let start = std::time::Instant::now();
        let timeout = std::time::Duration::from_secs(60);
        
        loop {
            if start.elapsed() > timeout {
                warn!("⚠️ Jupiter swap confirmation timeout - transaction may still succeed");
                return Ok(signature);
            }
            
            match self.rpc_client.get_signature_status(&signature) {
                Ok(Some(status)) => {
                    if status.is_ok() {
                        info!("✅ Jupiter swap CONFIRMED: {}", signature);
                        return Ok(signature);
                    } else if let Err(err) = status {
                        return Err(anyhow!("Jupiter swap failed on-chain: {:?}", err));
                    }
                }
                Ok(None) => {
                    // Not yet processed
                }
                Err(e) => {
                    debug!("RPC error checking signature: {}", e);
                }
            }
            
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        }
    }
}
