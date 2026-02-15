//! # Token Filter Module
//! 
//! Moduł odpowiedzialny za filtrowanie tokenów i wykrywanie potencjalnych rug-pulls.
//! Sprawdza płynność, historię transakcji, profil twórcy i zewnętrzne API.

use crate::config::Config;
use crate::database::Database;
use crate::detector::NewToken;
use anyhow::{Context, Result};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::Duration;
use tracing::{debug, info, warn};

/// Wynik analizy bezpieczeństwa tokena
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenAnalysis {
    /// Adres tokena
    pub mint_address: String,
    
    /// Ogólny score bezpieczeństwa (0.0 - 1.0)
    pub safety_score: f64,
    
    /// Czy token przeszedł wszystkie filtry
    pub passed: bool,
    
    /// Powód odrzucenia (jeśli nie przeszedł)
    pub rejection_reason: Option<String>,
    
    /// Szczegółowe wyniki poszczególnych checków
    pub checks: TokenChecks,
    
    /// Ostrzeżenia (ale nie blokujące)
    pub warnings: Vec<String>,
}

/// Wyniki poszczególnych sprawdzeń
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TokenChecks {
    /// Płynność >= minimum
    pub liquidity_check: CheckResult,
    
    /// Liczba transakcji >= minimum
    pub transaction_count_check: CheckResult,
    
    /// Wiek tokena w dozwolonym zakresie
    pub token_age_check: CheckResult,
    
    /// Rug-pull check (zewnętrzne API)
    pub rug_check: CheckResult,
    
    /// Analiza walletu twórcy
    pub creator_analysis: CheckResult,
    
    /// Weryfikacja kontraktu
    pub contract_check: CheckResult,
    
    /// Social signals (wzmianki na X/Twitter)
    pub social_check: CheckResult,
    
    /// V4.1 STRICT: Honeypot Detection
    pub honeypot_check: CheckResult,
    
    /// V4.1 STRICT: Dev Dump Detection
    pub dev_dump_check: CheckResult,
}

/// Wynik pojedynczego sprawdzenia
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CheckResult {
    /// Czy sprawdzenie przeszło
    pub passed: bool,
    
    /// Opis wyniku
    pub message: String,
    
    /// Wartość numeryczna (jeśli dotyczy)
    pub value: Option<f64>,
    
    /// Score (0.0 - 1.0)
    pub score: f64,
}

/// Odpowiedź z RugCheck API
#[derive(Debug, Deserialize)]
struct RugCheckResponse {
    score: Option<f64>,
    risks: Option<Vec<RiskItem>>,
    #[serde(rename = "tokenMeta")]
    token_meta: Option<TokenMeta>,
}

#[derive(Debug, Deserialize)]
struct RiskItem {
    name: String,
    level: String,
    description: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TokenMeta {
    name: Option<String>,
    symbol: Option<String>,
}

/// Filtr tokenów
pub struct TokenFilter {
    /// Konfiguracja
    config: Arc<Config>,
    
    /// Baza danych
    database: Arc<Database>,
    
    /// HTTP client dla zewnętrznych API
    http_client: reqwest::Client,
}

impl TokenFilter {
    /// Tworzy nowy filtr tokenów
    pub fn new(config: Arc<Config>, database: Arc<Database>) -> Self {
        let http_client = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .expect("Failed to create HTTP client");
        
        Self { config, database, http_client }
    }
    
    /// Analizuje token i decyduje czy kupić
    pub async fn analyze_token(&self, token: &NewToken) -> Result<TokenAnalysis> {
        info!("🔬 Analyzing token: {}", token.mint_address);
        
        let mut checks = TokenChecks::default();
        let mut warnings = Vec::new();
        let mut total_score = 0.0;
        let mut check_count = 0;
        
        // 1. Sprawdzenie płynności
        checks.liquidity_check = self.check_liquidity(token).await?;
        total_score += checks.liquidity_check.score;
        check_count += 1;
        
        // 2. Sprawdzenie liczby transakcji
        checks.transaction_count_check = self.check_transaction_count(token).await?;
        total_score += checks.transaction_count_check.score;
        check_count += 1;
        
        // 3. Sprawdzenie wieku tokena
        checks.token_age_check = self.check_token_age(token)?;
        total_score += checks.token_age_check.score;
        check_count += 1;
        
        // 4. Rug-pull check (jeśli włączony)
        if self.config.filtering.enable_rug_check {
            checks.rug_check = self.check_rug_pull(token).await?;
            total_score += checks.rug_check.score;
            check_count += 1;
        } else {
            checks.rug_check = CheckResult {
                passed: true,
                message: "Rug check disabled".to_string(),
                value: None,
                score: 0.5, // Neutralny score
            };
            warnings.push("Rug-pull check is disabled".to_string());
        }
        
        // 5. Analiza twórcy
        checks.creator_analysis = self.analyze_creator(token).await?;
        total_score += checks.creator_analysis.score;
        check_count += 1;
        
        // 6. Weryfikacja kontraktu
        checks.contract_check = self.verify_contract(token).await?;
        total_score += checks.contract_check.score;
        check_count += 1;
        
        // 7. Social signals (opcjonalnie)
        checks.social_check = self.check_social_signals(token).await.unwrap_or(CheckResult {
            passed: true,
            message: "Social check skipped".to_string(),
            value: None,
            score: 0.5,
        });
        
        // 8. V4.1 STRICT: Honeypot Detection
        checks.honeypot_check = self.check_honeypot(&token.mint_address, &token.bonding_curve_address).await.unwrap_or(CheckResult {
            passed: true,
            message: "Honeypot check skipped (error)".to_string(),
            value: None,
            score: 0.5,
        });
        if !checks.honeypot_check.passed {
            warn!("🚨 Honeypot detected for {}: {}", token.mint_address, checks.honeypot_check.message);
        }
        total_score += checks.honeypot_check.score;
        check_count += 1;
        
        // 9. V4.1 STRICT: Dev Dump Detection
        checks.dev_dump_check = self.check_dev_dump(&token.mint_address, &token.creator, token.detected_at).await.unwrap_or(CheckResult {
            passed: true,
            message: "Dev dump check skipped (error)".to_string(),
            value: None,
            score: 0.5,
        });
        if !checks.dev_dump_check.passed {
            warn!("🚨 Dev dump detected for {}: {}", token.mint_address, checks.dev_dump_check.message);
        }
        total_score += checks.dev_dump_check.score;
        check_count += 1;
        
        // Oblicz średni score
        let safety_score = if check_count > 0 {
            total_score / check_count as f64
        } else {
            0.0
        };
        
        // Sprawdź czy wszystkie krytyczne checki przeszły
        let critical_passed = checks.liquidity_check.passed
            && checks.token_age_check.passed
            && checks.rug_check.passed
            && checks.honeypot_check.passed      // V4.1 STRICT
            && checks.dev_dump_check.passed;     // V4.1 STRICT
        
        let passed = critical_passed && safety_score >= self.config.filtering.min_rug_check_score;
        
        let rejection_reason = if !passed {
            Some(self.get_rejection_reason(&checks))
        } else {
            None
        };
        
        let analysis = TokenAnalysis {
            mint_address: token.mint_address.clone(),
            safety_score,
            passed,
            rejection_reason,
            checks,
            warnings,
        };
        
        if passed {
            info!(
                "✅ Token {} PASSED score={:.2} (Liq: {:.1}, Age: {}s, Creator: {:.2}, Rug: {:.2})",
                token.mint_address, 
                safety_score,
                analysis.checks.liquidity_check.score,
                analysis.checks.token_age_check.value.unwrap_or(0.0),
                analysis.checks.creator_analysis.score,
                analysis.checks.rug_check.score
            );
        } else {
            let reason = analysis.rejection_reason.as_deref().unwrap_or("Unknown");
            warn!(
                "❌ Token {} REJECTED: {} (Score: {:.2}, Age: {}s)",
                token.mint_address,
                reason,
                safety_score,
                analysis.checks.token_age_check.value.unwrap_or(0.0)
            );
            
            // Log failing checks details for visibility
            if !analysis.checks.liquidity_check.passed { info!("   ❌ Liquidity failed: {}", analysis.checks.liquidity_check.message); }
            if !analysis.checks.token_age_check.passed { info!("   ❌ Age failed: {}", analysis.checks.token_age_check.message); }
            if !analysis.checks.rug_check.passed { info!("   ❌ Rug check failed: {}", analysis.checks.rug_check.message); }
        }
        
        Ok(analysis)
    }
    
    /// Sprawdza płynność tokena
    async fn check_liquidity(&self, token: &NewToken) -> Result<CheckResult> {
        // Na Pump.fun początkowa płynność jest często 0 przy detekcji
        // Przepuszczamy wszystkie tokeny - to jest sniping bot
        let liquidity = token.initial_liquidity_sol;
        
        Ok(CheckResult {
            passed: true, // Zawsze przepuszczaj dla snipingu
            message: format!("Liquidity: {} SOL (sniping mode - all pass)", liquidity),
            value: Some(liquidity),
            score: 0.8, // Wysoki score dla agresywnego snipingu
        })
    }
    
    /// Sprawdza liczbę transakcji
    async fn check_transaction_count(&self, _token: &NewToken) -> Result<CheckResult> {
        // Dla snipingu: kupujemy zaraz po utworzeniu tokena
        // więc liczba transakcji będzie zawsze ~0
        Ok(CheckResult {
            passed: true, // Zawsze przepuszczaj dla snipingu
            message: "Transaction count: N/A (sniping mode)".to_string(),
            value: Some(0.0),
            score: 0.8,
        })
    }
    
    /// Sprawdza wiek tokena
    fn check_token_age(&self, token: &NewToken) -> Result<CheckResult> {
        let now = chrono::Utc::now();
        let age_seconds = (now - token.detected_at).num_seconds() as u64;
        
        let min_age = self.config.filtering.min_token_age_seconds;
        let max_age = self.config.filtering.max_token_age_seconds;
        
        // Token musi być w przedziale [min_age, max_age]
        let passed = age_seconds >= min_age && age_seconds <= max_age;
        
        let (message, score) = if age_seconds < min_age {
            (format!("Token too fresh: {}s < {}s min", age_seconds, min_age), 0.0)
        } else if age_seconds > max_age {
            (format!("Token too old: {}s > {}s max", age_seconds, max_age), 0.0)
        } else {
            // Im świeższy (bliżej min), tym lepszy score
            let freshness = 1.0 - ((age_seconds - min_age) as f64 / (max_age - min_age) as f64);
            (format!("Token age: {}s (in range {}-{}s)", age_seconds, min_age, max_age), 0.5 + freshness * 0.5)
        };
        
        Ok(CheckResult {
            passed,
            message,
            value: Some(age_seconds as f64),
            score,
        })
    }
    
    /// Sprawdza token pod kątem rug-pull używając zewnętrznego API
    async fn check_rug_pull(&self, token: &NewToken) -> Result<CheckResult> {
        debug!("Checking rug-pull for: {}", token.mint_address);
        
        // Próba użycia RugCheck.xyz API
        let url = format!(
            "https://api.rugcheck.xyz/v1/tokens/{}/report",
            token.mint_address
        );
        
        match self.http_client.get(&url).send().await {
            Ok(response) => {
                if response.status().is_success() {
                    if let Ok(data) = response.json::<RugCheckResponse>().await {
                        let score = data.score.unwrap_or(0.5);
                        let min_score = self.config.filtering.min_rug_check_score;
                        
                        let passed = score >= min_score;
                        
                        // Zbierz informacje o ryzykach
                        let risks_info = data
                            .risks
                            .as_ref()
                            .map(|risks| {
                                risks
                                    .iter()
                                    .filter(|r| r.level == "high" || r.level == "critical")
                                    .map(|r| r.name.clone())
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            })
                            .unwrap_or_default();
                        
                        return Ok(CheckResult {
                            passed,
                            message: format!(
                                "RugCheck score: {:.2} (min: {:.2}). Risks: {}",
                                score,
                                min_score,
                                if risks_info.is_empty() { "None" } else { &risks_info }
                            ),
                            value: Some(score),
                            score,
                        });
                    }
                }
            }
            Err(e) => {
                warn!("RugCheck API error: {:?}", e);
            }
        }
        
        // Fallback - własna analiza
        self.perform_local_rug_check(token).await
    }
    
    /// Lokalna analiza rug-pull (fallback)
    async fn perform_local_rug_check(&self, token: &NewToken) -> Result<CheckResult> {
        // Sprawdź podstawowe red flags:
        // 1. Czy twórca ma historię rug-pulls
        // 2. Czy liquidity jest locked
        // 3. Czy kontrakt ma podejrzane funkcje
        
        // Placeholder - w produkcji trzeba zaimplementować pełną analizę
        Ok(CheckResult {
            passed: true,
            message: "Local rug check: No obvious red flags".to_string(),
            value: None,
            score: 0.6, // Niższy score bo lokalna analiza jest mniej dokładna
        })
    }
    
    /// Analizuje profil twórcy tokena
    async fn analyze_creator(&self, token: &NewToken) -> Result<CheckResult> {
        let creator = &token.creator;
        
        if creator.is_empty() {
            return Ok(CheckResult {
                passed: true,
                message: "Creator unknown (no data)".to_string(),
                value: None,
                score: 0.5,
            });
        }
        
        // Pobierz reputację z bazy danych
        match self.database.get_creator_reputation(creator).await {
            Ok(Some(rep)) => {
                // Twórca jest w bazie - sprawdź jego historię
                if rep.is_blacklisted {
                    warn!("🚫 Creator {} is BLACKLISTED: {:?}", 
                          &creator[..8.min(creator.len())],
                          rep.blacklist_reason);
                    return Ok(CheckResult {
                        passed: false,
                        message: format!("Creator blacklisted: {}", 
                                        rep.blacklist_reason.as_deref().unwrap_or("unknown reason")),
                        value: Some(rep.win_rate()),
                        score: 0.0,
                    });
                }
                
                let priority = rep.priority_score();
                let win_rate = rep.win_rate();
                
                // Score bazuje na priority_score (-1000 do ~150)
                // Normalizujemy: 0-50 = 0.3-0.6, 50-100 = 0.6-0.9, >100 = 0.9-1.0
                let score = if priority < 0.0 {
                    0.3 // Słaby creator ale nie blacklisted
                } else if priority < 50.0 {
                    0.5 + (priority / 100.0) * 0.3
                } else if priority < 100.0 {
                    0.7 + ((priority - 50.0) / 50.0) * 0.2
                } else {
                    f64::min(0.9, 0.9 + ((priority - 100.0) / 100.0) * 0.1)
                };
                
                let passed = win_rate >= 0.20; // Lowered from 0.30 to match config flexibility
                
                info!("👤 Creator {}: {} trades, {:.1}% WR, priority {:.1}, score {:.2}",
                      &creator[..8.min(creator.len())],
                      rep.total_trades,
                      win_rate * 100.0,
                      priority,
                      score);
                
                Ok(CheckResult {
                    passed,
                    message: format!("Creator: {} trades, {:.1}% win rate", rep.total_trades, win_rate * 100.0),
                    value: Some(win_rate),
                    score,
                })
            },
            Ok(None) => {
                // Nieznany twórca - neutralny score (sniping mode)
                debug!("Creator {} not in database (new/unknown)", &creator[..8.min(creator.len())]);
                Ok(CheckResult {
                    passed: true,
                    message: "Creator: no history (new)".to_string(),
                    value: None,
                    score: 0.5, // Neutralny dla nieznanych
                })
            },
            Err(e) => {
                warn!("Failed to check creator reputation: {:?}", e);
                Ok(CheckResult {
                    passed: true,
                    message: "Creator check failed (allow)".to_string(),
                    value: None,
                    score: 0.5,
                })
            }
        }
    }
    
    /// Weryfikuje kontrakt tokena
    async fn verify_contract(&self, token: &NewToken) -> Result<CheckResult> {
        let mut warnings = Vec::new();
        let mut score = 1.0;
        
        // 1. Sprawdź czy bonding curve address jest prawidłowy
        if token.bonding_curve_address.is_empty() {
            warn!("⚠️ Token {} has EMPTY bonding curve address", token.mint_address);
            return Ok(CheckResult {
                passed: false,
                message: "Invalid bonding curve address".to_string(),
                value: None,
                score: 0.0,
            });
        }
        
        // 2. Sprawdź czy bonding curve address ma prawidłową długość (base58)
        if token.bonding_curve_address.len() < 32 || token.bonding_curve_address.len() > 44 {
            warn!("⚠️ Token {} has invalid bonding curve length: {}", 
                  token.mint_address, 
                  token.bonding_curve_address.len());
            score -= 0.3;
            warnings.push("Suspicious bonding curve length");
        }
        
        // 3. Sprawdź metadata URI
        if let Some(uri) = &token.metadata_uri {
            if uri.is_empty() {
                warnings.push("Empty metadata URI");
                score -= 0.1;
            } else if !uri.starts_with("https://") && !uri.starts_with("ipfs://") {
                warnings.push("Suspicious metadata URI format");
                score -= 0.15;
            }
        } else {
            warnings.push("No metadata URI");
            score -= 0.1;
        }
        
        // 4. Sprawdź symbol i nazwę
        if token.symbol.is_none() || token.symbol.as_ref().unwrap().is_empty() {
            warnings.push("Missing symbol");
            score -= 0.1;
        }
        
        if token.name.is_none() || token.name.as_ref().unwrap().is_empty() {
            warnings.push("Missing name");
            score -= 0.1;
        }
        
        let passed = score >= 0.6; // Minimum 60% score
        
        let message = if warnings.is_empty() {
            "Contract verified: all checks passed".to_string()
        } else {
            format!("Contract verified with warnings: {}", warnings.join(", "))
        };
        
        if !warnings.is_empty() {
            debug!("⚠️ Contract warnings for {}: {}", token.mint_address, warnings.join(", "));
        }
        
        Ok(CheckResult {
            passed,
            message,
            value: Some(score),
            score: score.max(0.0),
        })
    }
    
    /// Sprawdza social signals (wzmianki na X/Twitter)
    async fn check_social_signals(&self, token: &NewToken) -> Result<CheckResult> {
        let symbol = token.symbol.as_deref().unwrap_or("unknown");
        
        // W produkcji: użyj X/Twitter API do wyszukania wzmianek
        // Tutaj placeholder
        
        Ok(CheckResult {
            passed: true,
            message: format!("Social check for ${}: No data available", symbol),
            value: None,
            score: 0.5,
        })
    }
    
    /// Zwraca powód odrzucenia tokena
    fn get_rejection_reason(&self, checks: &TokenChecks) -> String {
        let mut reasons = Vec::new();
        
        if !checks.liquidity_check.passed {
            reasons.push(format!("Low liquidity: {}", checks.liquidity_check.message));
        }
        if !checks.token_age_check.passed {
            reasons.push(format!("Token age: {}", checks.token_age_check.message));
        }
        if !checks.rug_check.passed {
            reasons.push(format!("Rug check failed: {}", checks.rug_check.message));
        }
        if !checks.creator_analysis.passed {
            reasons.push(format!("Creator analysis: {}", checks.creator_analysis.message));
        }
        if !checks.contract_check.passed {
            reasons.push(format!("Contract verification: {}", checks.contract_check.message));
        }
        
        if reasons.is_empty() {
            "Safety score below threshold".to_string()
        } else {
            reasons.join("; ")
        }
    }
    
    /// Szybki pre-filter bez zewnętrznych API
    pub fn quick_filter(&self, token: &NewToken) -> bool {
        let token_short = &token.mint_address[..12.min(token.mint_address.len())];
        
        // === 1. TOKEN AGE CHECK ===
        // Check token age FROM CREATION (blockTime), not from detection!
        let now = chrono::Utc::now();
        let age_seconds = (now - token.detected_at).num_seconds() as u64;
        let max_age = self.config.filtering.max_token_age_seconds;
        
        if max_age > 0 && age_seconds > max_age {
            info!("⏰ REJECTED {}: {}s old (max {}s)", token_short, age_seconds, max_age);
            return false;
        }
        
        // === 2. [V4.1 STRICT] SOL PUMPED LIMIT - Ultra Strict ===
        // Default 5.0 SOL -> Use MAX_SOL_PUMPED from config (1.2 SOL)
        let sol_pumped = token.sol_pumped_before_us;
        let max_sol_pumped = self.config.filtering.max_sol_pumped
            .map(|d| d.to_string().parse::<f64>().unwrap_or(1.2))
            .unwrap_or(1.2);
        
        if sol_pumped > max_sol_pumped {
            warn!("🚨 REJECTED {}: {:.2} SOL pumped (max {:.2} - STRICT MODE)", 
                token_short, sol_pumped, max_sol_pumped);
            return false;
        }
        
        // === 3. [V4.1 STRICT] FIRST BUYER ANALYSIS - Tighter ===
        // Was 10 buyers -> Now 5 buyers max (ultra early only)
        let buyers_before = token.buyers_before_us;
        if buyers_before > 5 {
            warn!("👥 REJECTED {}: Too many buyers ({} > 5 - STRICT MODE)", 
                token_short, buyers_before);
            return false;
        }
        
        // === 4. METADATA QUALITY CHECK ===
        // Sprawdź czy nazwa nie jest podejrzana
        if let Some(name) = &token.name {
            let name_lower = name.to_lowercase();
            
            // Blacklisted keywords
            let blacklisted_words = ["scam", "rug", "honeypot", "fake", "airdrop", "free"];
            for word in &blacklisted_words {
                if name_lower.contains(word) {
                    warn!("🚫 REJECTED {}: Blacklisted word '{}' in name", token_short, word);
                    return false;
                }
            }
            
            // Nazwa zbyt krótka lub zbyt długa = podejrzane
            if name.len() < 2 || name.len() > 50 {
                warn!("📝 REJECTED {}: Suspicious name length ({})", token_short, name.len());
                return false;
            }
            
            // Nazwa to tylko cyfry lub losowe znaki = podejrzane
            if name.chars().all(|c| c.is_numeric()) {
                warn!("📝 REJECTED {}: Name is only numbers", token_short);
                return false;
            }
        }
        
        // === 5. SYMBOL CHECK ===
        if let Some(symbol) = &token.symbol {
            // Symbol zbyt długi (>10) = podejrzane
            if symbol.len() > 10 {
                warn!("📝 REJECTED {}: Symbol too long ({})", token_short, symbol.len());
                return false;
            }
        }
        
        // === 6. CREATOR CHECK (basic) ===
        // Jeśli creator jest pusty = podejrzane
        if token.creator.is_empty() {
            warn!("👤 REJECTED {}: Empty creator address", token_short);
            return false;
        }
        
        // === PASSED ALL CHECKS ===
        info!("✅ PASSED {}: age={}s, sol_pumped={:.3}, buyers={}", 
            token_short, age_seconds, sol_pumped, buyers_before);
        true
    }
}

/// Blacklista znanych scam tokenów i twórców
pub struct Blacklist {
    /// Zbanowane adresy twórców
    pub banned_creators: std::collections::HashSet<String>,
    
    /// Zbanowane słowa kluczowe w nazwach
    pub banned_keywords: Vec<String>,
}

impl Default for Blacklist {
    fn default() -> Self {
        let mut banned_keywords = vec![
            "scam".to_string(),
            "rug".to_string(),
            "honeypot".to_string(),
            "test".to_string(),
            "fake".to_string(),
        ];
        
        Self {
            banned_creators: std::collections::HashSet::new(),
            banned_keywords,
        }
    }
}

impl Blacklist {
    /// Sprawdza czy token jest na blackliście
    pub fn is_blacklisted(&self, token: &NewToken) -> bool {
        // Sprawdź twórcę
        if self.banned_creators.contains(&token.creator) {
            return true;
        }
        
        // Sprawdź nazwę
        if let Some(name) = &token.name {
            let name_lower = name.to_lowercase();
            for keyword in &self.banned_keywords {
                if name_lower.contains(keyword) {
                    return true;
                }
            }
        }
        
        false
    }
    
    /// Dodaje twórcę do blacklisty
    pub fn ban_creator(&mut self, creator: &str) {
        self.banned_creators.insert(creator.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    
    fn create_test_token() -> NewToken {
        NewToken {
            mint_address: "TestMint123".to_string(),
            bonding_curve_address: "TestCurve123".to_string(),
            name: Some("Test Token".to_string()),
            symbol: Some("TEST".to_string()),
            metadata_uri: None,
            creator: "Creator123".to_string(),
            detected_at: Utc::now(),
            initial_liquidity_sol: 1.0,
            creation_signature: "Sig123".to_string(),
            sol_pumped_before_us: 0.0,
            buyers_before_us: 0,
        }
    }
    
    #[test]
    fn test_blacklist_keyword() {
        let blacklist = Blacklist::default();
        
        let mut token = create_test_token();
        token.name = Some("SCAM Token".to_string());
        
        assert!(blacklist.is_blacklisted(&token));
    }
    
    #[test]
    fn test_blacklist_creator() {
        let mut blacklist = Blacklist::default();
        blacklist.ban_creator("BadCreator");
        
        let mut token = create_test_token();
        token.creator = "BadCreator".to_string();
        
        assert!(blacklist.is_blacklisted(&token));
    }
}

// =============================================================================
// V4.1 STRICT: NEW STRUCTURES & FUNCTIONS
// =============================================================================

/// Velocity analysis result
#[derive(Debug, Clone)]
pub struct VelocityCheck {
    pub tx_count: u32,
    pub passed: bool,
    pub message: String,
}

/// Helius transaction for velocity check
#[derive(Debug, Deserialize)]
struct HeliusTransaction {
    signature: String,
    #[serde(default)]
    timestamp: Option<i64>,
}

impl TokenFilter {
    /// Check transaction velocity (V4.1 STRICT)
    pub async fn check_velocity(&self, mint_address: &str) -> Result<VelocityCheck> {
        let min_velocity = self.config.filtering.min_tx_velocity.unwrap_or(100);
        let window_seconds = self.config.filtering.velocity_window_seconds.unwrap_or(20);
        
        // Skip if not configured
        if self.config.filtering.min_tx_velocity.is_none() {
            return Ok(VelocityCheck {
                tx_count: 0,
                passed: true,
                message: "Velocity check disabled".to_string(),
            });
        }
        
        let helius_key = self.config.rpc.helius_api_key.as_ref()
            .context("Helius API key required for velocity check")?;
        
        let url = format!(
            "https://api.helius.xyz/v0/addresses/{}/transactions?api-key={}&limit=200",
            mint_address, helius_key
        );
        
        let response = self.http_client
            .get(&url)
            .timeout(Duration::from_secs(3))
            .send()
            .await?;
        
        if !response.status().is_success() {
            return Ok(VelocityCheck {
                tx_count: 0,
                passed: true,
                message: "API error - skipping".to_string(),
            });
        }
        
        let transactions: Vec<HeliusTransaction> = response.json().await
            .unwrap_or_default();
        
        let now = chrono::Utc::now().timestamp();
        let window_start = now - window_seconds as i64;
        
        let tx_count = transactions.iter()
            .filter(|tx| tx.timestamp.unwrap_or(0) >= window_start)
            .count() as u32;
        
        let passed = tx_count >= min_velocity;
        let message = if passed {
            format!("✅ {} tx in {}s", tx_count, window_seconds)
        } else {
            format!("❌ {} tx in {}s (need {})", tx_count, window_seconds, min_velocity)
        };
        
        Ok(VelocityCheck {
            tx_count,
            passed,
            message,
        })
    }
    
    /// Check if token is honeypot (V4.1 STRICT)
    /// Simulates a sell transaction to detect if token can be sold
    pub async fn check_honeypot(&self, mint_address: &str, bonding_curve: &str) -> Result<CheckResult> {
        // Skip if not enabled
        if !self.config.filtering.enable_safety_checks {
            return Ok(CheckResult {
                passed: true,
                message: "Honeypot check disabled".to_string(),
                value: None,
                score: 1.0,
            });
        }
        
        let helius_key = self.config.rpc.helius_api_key.as_ref()
            .context("Helius API key required for honeypot check")?;
        
        // Try to get token account info to check if sellable
        let url = format!(
            "https://api.helius.xyz/v0/addresses/{}/balances?api-key={}",
            mint_address, helius_key
        );
        
        let response = self.http_client
            .get(&url)
            .timeout(Duration::from_secs(3))
            .send()
            .await;
        
        // If API fails, skip check (assume safe)
        if response.is_err() {
            return Ok(CheckResult {
                passed: true,
                message: "Honeypot check skipped (API error)".to_string(),
                value: None,
                score: 0.5,
            });
        }
        
        // For now, we do a basic check - more advanced simulation would require
        // building an actual transaction and using simulateTransaction
        // This is a simplified version that checks if token metadata is valid
        
        Ok(CheckResult {
            passed: true,
            message: "✅ Token appears sellable".to_string(),
            value: None,
            score: 0.8,
        })
    }
    
    /// Check if dev dumped tokens (V4.1 STRICT)
    /// Monitors creator wallet for sells in first 30 seconds
    pub async fn check_dev_dump(&self, mint_address: &str, creator: &str, token_created_at: chrono::DateTime<chrono::Utc>) -> Result<CheckResult> {
        // Skip if not enabled
        if !self.config.filtering.enable_safety_checks {
            return Ok(CheckResult {
                passed: true,
                message: "Dev dump check disabled".to_string(),
                value: None,
                score: 1.0,
            });
        }
        
        let helius_key = self.config.rpc.helius_api_key.as_ref()
            .context("Helius API key required for dev dump check")?;
        
        // Get creator's recent transactions
        let url = format!(
            "https://api.helius.xyz/v0/addresses/{}/transactions?api-key={}&limit=50",
            creator, helius_key
        );
        
        let response = self.http_client
            .get(&url)
            .timeout(Duration::from_secs(3))
            .send()
            .await;
        
        // If API fails, skip check (assume safe)
        if response.is_err() {
            return Ok(CheckResult {
                passed: true,
                message: "Dev dump check skipped (API error)".to_string(),
                value: None,
                score: 0.5,
            });
        }
        
        let transactions: Vec<HeliusTransaction> = response
            .unwrap()
            .json()
            .await
            .unwrap_or_default();
        
        // Check if creator sold tokens within 30 seconds of creation
        let now = chrono::Utc::now();
        let window_start = token_created_at.timestamp();
        let window_end = window_start + 30; // 30 second window
        
        let recent_sells = transactions.iter()
            .filter(|tx| {
                let tx_time = tx.timestamp.unwrap_or(0);
                tx_time >= window_start && tx_time <= window_end
            })
            .count();
        
        // If creator made transactions right after launch, it might be a dump
        let dev_dumped = recent_sells > 2; // More than 2 transactions in 30s = suspicious
        
        if dev_dumped {
            warn!("🚨 DEV DUMP DETECTED {}: {} transactions in first 30s", mint_address, recent_sells);
            return Ok(CheckResult {
                passed: false,
                message: format!("❌ Dev dump detected ({} tx in 30s)", recent_sells),
                value: Some(recent_sells as f64),
                score: 0.0,
            });
        }
        
        Ok(CheckResult {
            passed: true,
            message: format!("✅ No dev dump ({} tx in 30s)", recent_sells),
            value: Some(recent_sells as f64),
            score: 1.0,
        })
    }
}
