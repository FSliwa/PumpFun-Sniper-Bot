//! # Social Signals Module (X/Twitter Integration)
//! 
//! Moduł do sprawdzania social hype przed zakupem tokena.
//! Używa Twitter API do wyszukiwania wzmianek o tokenie/symbolu.
//! Tokeny z wysokim engagement mają znacznie wyższy win rate.

use anyhow::{anyhow, Context, Result};
use chrono::{DateTime, Utc, Duration as ChronoDuration};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::RwLock;
use tracing::{debug, error, info, warn};

/// Twitter API Configuration
const TWITTER_API_BASE: &str = "https://api.twitterapi.io";

/// Social Signal Result
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SocialSignal {
    /// Token symbol searched
    pub symbol: String,
    
    /// Token name searched
    pub name: Option<String>,
    
    /// Total mentions found
    pub mention_count: u32,
    
    /// Total engagement (likes + retweets + replies)
    pub total_engagement: u64,
    
    /// Number of unique authors
    pub unique_authors: u32,
    
    /// Mentions from KOLs (Key Opinion Leaders with >10k followers)
    pub kol_mentions: u32,
    
    /// Average follower count of mentioners
    pub avg_follower_count: u64,
    
    /// Calculated hype score (0.0 - 1.0)
    pub hype_score: f64,
    
    /// Time of analysis
    pub analyzed_at: DateTime<Utc>,
    
    /// Search window (minutes)
    pub window_minutes: u32,
    
    /// Trending keywords found
    pub keywords: Vec<String>,
    
    /// Is viral (>1000 engagement in <5 min)
    pub is_viral: bool,
}

impl SocialSignal {
    /// Creates an empty signal (no social data)
    pub fn empty(symbol: &str) -> Self {
        Self {
            symbol: symbol.to_string(),
            name: None,
            mention_count: 0,
            total_engagement: 0,
            unique_authors: 0,
            kol_mentions: 0,
            avg_follower_count: 0,
            hype_score: 0.0,
            analyzed_at: Utc::now(),
            window_minutes: 5,
            keywords: vec![],
            is_viral: false,
        }
    }
    
    /// Calculate hype score based on metrics
    pub fn calculate_hype_score(&mut self) {
        let mut score = 0.0;
        
        // Mention count contribution (max 0.3)
        let mention_score = (self.mention_count as f64 / 50.0).min(1.0) * 0.3;
        score += mention_score;
        
        // Engagement contribution (max 0.3)
        let engagement_score = (self.total_engagement as f64 / 500.0).min(1.0) * 0.3;
        score += engagement_score;
        
        // KOL mentions contribution (max 0.25)
        let kol_score = (self.kol_mentions as f64 / 5.0).min(1.0) * 0.25;
        score += kol_score;
        
        // Unique authors contribution (max 0.15)
        let author_score = (self.unique_authors as f64 / 30.0).min(1.0) * 0.15;
        score += author_score;
        
        // Viral bonus
        if self.is_viral {
            score = (score * 1.5).min(1.0);
        }
        
        self.hype_score = score;
    }
    
    /// Check if signal passes minimum threshold
    pub fn passes_threshold(&self, min_mentions: u32, min_engagement: u64) -> bool {
        self.mention_count >= min_mentions || self.total_engagement >= min_engagement
    }
}

/// Tweet data from API
#[derive(Debug, Deserialize)]
struct TweetSearchResponse {
    data: Option<Vec<Tweet>>,
    meta: Option<SearchMeta>,
}

#[derive(Debug, Deserialize)]
struct Tweet {
    id: String,
    text: String,
    created_at: Option<String>,
    public_metrics: Option<TweetMetrics>,
    author_id: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TweetMetrics {
    like_count: u64,
    retweet_count: u64,
    reply_count: u64,
    quote_count: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct SearchMeta {
    result_count: u32,
    next_token: Option<String>,
}

/// User data for KOL detection
#[derive(Debug, Deserialize)]
struct UserData {
    id: String,
    username: String,
    public_metrics: Option<UserMetrics>,
}

#[derive(Debug, Deserialize)]
struct UserMetrics {
    followers_count: u64,
    following_count: u64,
    tweet_count: u64,
}

/// TwitterAPI.io response format
#[derive(Debug, Deserialize)]
struct TwitterApiResponse {
    tweets: Option<Vec<TwitterApiTweet>>,
    has_next_page: Option<bool>,
    next_cursor: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TwitterApiTweet {
    id: Option<String>,
    text: Option<String>,
    created_at: Option<String>,
    likes: Option<u64>,
    retweets: Option<u64>,
    replies: Option<u64>,
    author: Option<TwitterApiAuthor>,
}

#[derive(Debug, Deserialize)]
struct TwitterApiAuthor {
    id: Option<String>,
    username: Option<String>,
    followers: Option<u64>,
    verified: Option<bool>,
}

/// Social Signal Checker
pub struct SocialChecker {
    /// HTTP client
    client: Client,
    
    /// Twitter API key
    api_key: String,
    
    /// Cache for recent searches (to avoid rate limits)
    cache: Arc<RwLock<std::collections::HashMap<String, (SocialSignal, std::time::Instant)>>>,
    
    /// Cache TTL (seconds)
    cache_ttl: u64,
    
    /// Minimum mentions threshold
    pub min_mentions: u32,
    
    /// Minimum engagement threshold
    pub min_engagement: u64,
    
    /// KOL follower threshold (10k by default)
    pub kol_threshold: u64,
}

impl SocialChecker {
    /// Creates a new Social Checker
    pub fn new(api_key: String) -> Self {
        let client = Client::builder()
            .timeout(Duration::from_secs(5)) // Fast timeout for sniping
            .build()
            .expect("Failed to create HTTP client");
        
        Self {
            client,
            api_key,
            cache: Arc::new(RwLock::new(std::collections::HashMap::new())),
            cache_ttl: 60, // 1 minute cache
            min_mentions: 3,
            min_engagement: 50,
            kol_threshold: 10_000,
        }
    }
    
    /// Set thresholds
    pub fn with_thresholds(mut self, min_mentions: u32, min_engagement: u64) -> Self {
        self.min_mentions = min_mentions;
        self.min_engagement = min_engagement;
        self
    }
    
    /// Check social signals for a token (with caching)
    pub async fn check_token(&self, symbol: &str, name: Option<&str>) -> Result<SocialSignal> {
        let cache_key = format!("{}:{}", symbol, name.unwrap_or(""));
        
        // Check cache first
        {
            let cache = self.cache.read().await;
            if let Some((signal, timestamp)) = cache.get(&cache_key) {
                if timestamp.elapsed().as_secs() < self.cache_ttl {
                    debug!("📱 Social signal cache hit for {}", symbol);
                    return Ok(signal.clone());
                }
            }
        }
        
        // Fetch fresh data
        let signal = self.fetch_social_signal(symbol, name).await?;
        
        // Update cache
        {
            let mut cache = self.cache.write().await;
            cache.insert(cache_key, (signal.clone(), std::time::Instant::now()));
        }
        
        Ok(signal)
    }
    
    /// Fetch social signal from Twitter API
    async fn fetch_social_signal(&self, symbol: &str, name: Option<&str>) -> Result<SocialSignal> {
        let mut signal = SocialSignal::empty(symbol);
        signal.name = name.map(|s| s.to_string());
        
        // Build search query
        // Search for: $SYMBOL OR "token name" -filter:retweets
        let query = if let Some(token_name) = name {
            format!("${} OR \"{}\" -filter:retweets", symbol, token_name)
        } else {
            format!("${} -filter:retweets", symbol)
        };
        
        // Use TwitterAPI.io endpoint
        let url = format!(
            "{}/twitter/tweet/advanced_search?query={}&queryType=Latest",
            TWITTER_API_BASE,
            urlencoding::encode(&query)
        );
        
        debug!("🔍 Searching Twitter for: {}", query);
        
        let response = self.client
            .get(&url)
            .header("X-API-Key", &self.api_key)
            .send()
            .await;
        
        match response {
            Ok(resp) => {
                if !resp.status().is_success() {
                    let status = resp.status();
                    let body = resp.text().await.unwrap_or_default();
                    warn!("Twitter API error: {} - {}", status, body);
                    return Ok(signal); // Return empty signal, don't fail the trade
                }
                
                let body = resp.text().await?;
                
                match serde_json::from_str::<TwitterApiResponse>(&body) {
                    Ok(data) => {
                        if let Some(tweets) = data.tweets {
                            let mut unique_authors = std::collections::HashSet::new();
                            let mut total_followers = 0u64;
                            
                            for tweet in &tweets {
                                // Count engagement
                                let likes = tweet.likes.unwrap_or(0);
                                let retweets = tweet.retweets.unwrap_or(0);
                                let replies = tweet.replies.unwrap_or(0);
                                signal.total_engagement += likes + retweets + replies;
                                
                                // Track unique authors
                                if let Some(author) = &tweet.author {
                                    if let Some(id) = &author.id {
                                        unique_authors.insert(id.clone());
                                    }
                                    
                                    // Check if KOL
                                    if let Some(followers) = author.followers {
                                        total_followers += followers;
                                        if followers >= self.kol_threshold {
                                            signal.kol_mentions += 1;
                                        }
                                    }
                                }
                            }
                            
                            signal.mention_count = tweets.len() as u32;
                            signal.unique_authors = unique_authors.len() as u32;
                            
                            if signal.mention_count > 0 {
                                signal.avg_follower_count = total_followers / signal.mention_count as u64;
                            }
                            
                            // Check viral status
                            signal.is_viral = signal.total_engagement >= 1000 && signal.window_minutes <= 5;
                            
                            // Calculate hype score
                            signal.calculate_hype_score();
                            
                            info!(
                                "📱 Social signal for ${}: {} mentions, {} engagement, {} KOLs, score={:.2}",
                                symbol, signal.mention_count, signal.total_engagement, 
                                signal.kol_mentions, signal.hype_score
                            );
                        }
                    }
                    Err(e) => {
                        debug!("Failed to parse Twitter response: {} - Body: {}", e, body);
                    }
                }
            }
            Err(e) => {
                warn!("Twitter API request failed: {}", e);
                // Return empty signal, don't block the trade
            }
        }
        
        Ok(signal)
    }
    
    /// Quick check - returns hype score only (for fast filtering)
    pub async fn quick_check(&self, symbol: &str) -> f64 {
        match self.check_token(symbol, None).await {
            Ok(signal) => signal.hype_score,
            Err(_) => 0.0, // Default to no hype on error
        }
    }
    
    /// Check if token is trending (used for entry decisions)
    pub async fn is_trending(&self, symbol: &str, name: Option<&str>) -> bool {
        match self.check_token(symbol, name).await {
            Ok(signal) => signal.passes_threshold(self.min_mentions, self.min_engagement),
            Err(_) => false,
        }
    }
    
    /// Get confidence multiplier based on social signals (for Kelly sizing)
    pub async fn get_confidence_multiplier(&self, symbol: &str, name: Option<&str>) -> f64 {
        match self.check_token(symbol, name).await {
            Ok(signal) => {
                // Map hype score to confidence multiplier
                // 0.0 hype -> 0.5x Kelly (reduce bet)
                // 0.5 hype -> 1.0x Kelly (normal)
                // 1.0 hype -> 1.5x Kelly (increase bet)
                0.5 + signal.hype_score
            }
            Err(_) => 1.0, // Default to normal
        }
    }
}

/// Token scoring based on multiple signals
#[derive(Debug, Clone)]
pub struct TokenScore {
    /// Base score from filters (0.0 - 1.0)
    pub filter_score: f64,
    
    /// Social hype score (0.0 - 1.0)
    pub social_score: f64,
    
    /// Creator reputation score (-1.0 to 1.0)
    pub creator_score: f64,
    
    /// Volume/velocity score (0.0 - 1.0)
    pub velocity_score: f64,
    
    /// Final combined score (0.0 - 1.0)
    pub final_score: f64,
    
    /// Confidence level (how reliable is this score)
    pub confidence: f64,
}

impl TokenScore {
    /// Create a new token score
    pub fn new(filter_score: f64, social_score: f64, creator_score: f64, velocity_score: f64) -> Self {
        let mut score = Self {
            filter_score,
            social_score,
            creator_score: creator_score.clamp(-1.0, 1.0),
            velocity_score,
            final_score: 0.0,
            confidence: 0.5, // Default confidence
        };
        score.calculate_final_score();
        score
    }
    
    /// Calculate weighted final score
    pub fn calculate_final_score(&mut self) {
        // Weights for different signals
        const FILTER_WEIGHT: f64 = 0.20;
        const SOCIAL_WEIGHT: f64 = 0.35;  // Social is most predictive
        const CREATOR_WEIGHT: f64 = 0.25;
        const VELOCITY_WEIGHT: f64 = 0.20;
        
        // Normalize creator score to 0-1 range
        let normalized_creator = (self.creator_score + 1.0) / 2.0;
        
        self.final_score = 
            self.filter_score * FILTER_WEIGHT +
            self.social_score * SOCIAL_WEIGHT +
            normalized_creator * CREATOR_WEIGHT +
            self.velocity_score * VELOCITY_WEIGHT;
        
        // Calculate confidence based on data availability
        let mut data_points = 0.0;
        if self.filter_score > 0.0 { data_points += 1.0; }
        if self.social_score > 0.0 { data_points += 1.0; }
        if self.creator_score != 0.0 { data_points += 1.0; }
        if self.velocity_score > 0.0 { data_points += 1.0; }
        
        self.confidence = data_points / 4.0;
    }
    
    /// Get Kelly multiplier based on score
    pub fn get_kelly_multiplier(&self) -> f64 {
        // Score 0.0-0.3: 0.5x Kelly (reduce risk)
        // Score 0.3-0.7: 1.0x Kelly (normal)
        // Score 0.7-1.0: 1.5x Kelly (increase bet)
        
        if self.final_score >= 0.7 && self.confidence >= 0.75 {
            1.5
        } else if self.final_score >= 0.5 && self.confidence >= 0.5 {
            1.0 + (self.final_score - 0.5) * 0.5 // 1.0-1.25x
        } else if self.final_score >= 0.3 {
            1.0
        } else {
            0.5 + self.final_score // 0.5-0.8x
        }
    }
    
    /// Should we skip this token entirely?
    pub fn should_skip(&self) -> bool {
        // Skip if:
        // 1. Very low score with high confidence
        // 2. Negative creator score (known bad actor)
        self.final_score < 0.2 && self.confidence >= 0.75 || self.creator_score <= -0.5
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_social_signal_scoring() {
        let mut signal = SocialSignal::empty("TEST");
        signal.mention_count = 25;
        signal.total_engagement = 250;
        signal.kol_mentions = 2;
        signal.unique_authors = 15;
        signal.calculate_hype_score();
        
        assert!(signal.hype_score > 0.3);
        assert!(signal.hype_score < 0.8);
    }
    
    #[test]
    fn test_viral_detection() {
        let mut signal = SocialSignal::empty("VIRAL");
        signal.mention_count = 100;
        signal.total_engagement = 1500;
        signal.window_minutes = 5;
        signal.is_viral = signal.total_engagement >= 1000;
        signal.calculate_hype_score();
        
        assert!(signal.is_viral);
        assert!(signal.hype_score > 0.5);
    }
    
    #[test]
    fn test_token_score() {
        let score = TokenScore::new(0.8, 0.7, 0.5, 0.6);
        assert!(score.final_score > 0.5);
        assert!(score.get_kelly_multiplier() >= 1.0);
    }
}
