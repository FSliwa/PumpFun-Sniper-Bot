//! # Notifier Module
//! 
//! Moduł odpowiedzialny za wysyłanie powiadomień email przez Resend API.
//! Wysyła email przy każdym zarobionym $1000.

use crate::config::Config;
use crate::monitor::MonitorEvent;
use crate::trader::{DailyStats, Position};
use anyhow::{Context, Result};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;
use tracing::{debug, error, info, warn};

/// Próg zysku do wysłania emaila (w USD)
const PROFIT_THRESHOLD_USD: f64 = 1000.0;

/// Przybliżona cena SOL w USD (można zaktualizować dynamicznie)
const SOL_PRICE_USD: f64 = 150.0;

/// Typ powiadomienia
#[derive(Debug, Clone)]
pub enum NotificationType {
    /// Informacja
    Info,
    /// Sukces (profit)
    Success,
    /// Ostrzeżenie
    Warning,
    /// Błąd
    Error,
    /// Krytyczny
    Critical,
    /// Milestone - osiągnięto próg zysku
    Milestone,
}

/// Powiadomienie do wysłania
#[derive(Debug, Clone)]
pub struct Notification {
    /// Typ powiadomienia
    pub notification_type: NotificationType,
    
    /// Tytuł
    pub title: String,
    
    /// Treść
    pub message: String,
    
    /// Dodatkowe dane (np. link do transakcji)
    pub extra_data: Option<String>,
}

/// Notifier - obsługuje wysyłanie powiadomień email przez Resend
pub struct Notifier {
    /// Konfiguracja
    config: Arc<Config>,
    
    /// HTTP client
    http_client: reqwest::Client,
    
    /// Kanał odbiorczy eventów
    event_receiver: Option<mpsc::Receiver<MonitorEvent>>,
    
    /// Skumulowany zysk w lamportach (atomowy dla thread-safety)
    cumulative_profit_lamports: Arc<AtomicU64>,
    
    /// Ostatni próg za który wysłano email (w tysiącach USD)
    last_milestone_thousands: Arc<AtomicU64>,
}

impl Notifier {
    /// Tworzy nowy notifier
    pub fn new(config: Arc<Config>) -> Self {
        let http_client = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .expect("Failed to create HTTP client");
        
        Self {
            config,
            http_client,
            event_receiver: None,
            cumulative_profit_lamports: Arc::new(AtomicU64::new(0)),
            last_milestone_thousands: Arc::new(AtomicU64::new(0)),
        }
    }
    
    /// Ustawia kanał odbiorczy eventów
    pub fn with_event_receiver(mut self, receiver: mpsc::Receiver<MonitorEvent>) -> Self {
        self.event_receiver = Some(receiver);
        self
    }
    
    /// Uruchamia notifier (nasłuchuje na eventy)
    pub async fn start(&mut self) -> Result<()> {
        if !self.config.email.enabled {
            info!("📧 Email notifications disabled");
            return Ok(());
        }
        
        info!("📧 Starting email notifier (Resend API)...");
        info!("📧 Will send email at every ${} profit milestone", PROFIT_THRESHOLD_USD as u64);
        
        // Wyślij powiadomienie startowe
        self.send_startup_email().await?;
        
        // Nasłuchuj na eventy
        if let Some(mut receiver) = self.event_receiver.take() {
            while let Some(event) = receiver.recv().await {
                if let Err(e) = self.handle_event(event).await {
                    error!("Failed to handle notification event: {:?}", e);
                }
            }
        }
        
        Ok(())
    }
    
    /// Wysyła email powitalny przy starcie bota
    async fn send_startup_email(&self) -> Result<()> {
        let html_content = r#"
        <div style="font-family: Arial, sans-serif; max-width: 600px; margin: 0 auto;">
            <h1 style="color: #10b981;">🚀 Pump.fun Sniper Bot Started!</h1>
            <p>Your trading bot is now running and monitoring for new tokens.</p>
            <hr style="border: 1px solid #e5e7eb;">
            <h3>Configuration:</h3>
            <ul>
                <li>Take Profit: +300%</li>
                <li>Stop Loss: -50%</li>
                <li>Email notifications: Every $1,000 profit</li>
            </ul>
            <p style="color: #6b7280; font-size: 12px;">
                This is an automated message from your Pump.fun Sniper Bot.
            </p>
        </div>
        "#;
        
        self.send_email(
            "🚀 Pump.fun Sniper Bot Started!",
            html_content,
        ).await
    }
    
    /// Obsługuje event monitora
    async fn handle_event(&self, event: MonitorEvent) -> Result<()> {
        match event {
            MonitorEvent::TakeProfitReached { position } => {
                self.record_profit(&position).await?;
            }
            MonitorEvent::StopLossReached { position } => {
                self.record_loss(&position).await?;
            }
            MonitorEvent::TrailingStopTriggered { position, highest_price: _ } => {
                self.record_profit(&position).await?;
            }
            MonitorEvent::TimeoutReached { position, minutes_held } => {
                info!("⏰ Position {} timed out after {} minutes", position.mint_address, minutes_held);
                // Timeout - record as loss or profit based on P&L
                let pnl = position.unrealized_pnl_sol();
                if pnl >= 0.0 {
                    self.record_profit(&position).await?;
                } else {
                    self.record_loss(&position).await?;
                }
            }
            MonitorEvent::PartialTakeProfitExecuted { position, sold_percent, pnl_percent } => {
                info!("🎯 Partial TP: {}% of {} sold at +{:.2}%", sold_percent, position.mint_address, pnl_percent);
                // Record proportional profit
                let partial_position = Position {
                    amount_sol_lamports: (position.amount_sol_lamports as f64 * sold_percent / 100.0) as u64,
                    ..position
                };
                self.record_profit(&partial_position).await?;
            }
            MonitorEvent::StagnationExit { position, seconds_stagnant } => {
                info!("⏳ Stagnation exit: {} after {}s", position.mint_address, seconds_stagnant);
                // Record based on P&L
                let pnl = position.unrealized_pnl_sol();
                if pnl >= 0.0 {
                    self.record_profit(&position).await?;
                } else {
                    self.record_loss(&position).await?;
                }
            }
            MonitorEvent::MigrationDetected { mint_address } => {
                info!("Migration detected for {}", mint_address);
            }
            MonitorEvent::Error { mint_address, message } => {
                warn!("Error for {}: {}", mint_address, message);
            }
            MonitorEvent::PriceUpdated { .. } => {
                // Nie reaguj na aktualizacje ceny
            }
        }
        
        Ok(())
    }
    
    /// Rejestruje zysk i sprawdza czy osiągnięto milestone
    async fn record_profit(&self, position: &Position) -> Result<()> {
        let pnl_sol = position.unrealized_pnl_sol();
        
        if pnl_sol > 0.0 {
            // Konwertuj na lamporty (1 SOL = 1_000_000_000 lamportów)
            let profit_lamports = (pnl_sol * 1_000_000_000.0) as u64;
            
            // Dodaj do skumulowanego zysku
            let total_lamports = self.cumulative_profit_lamports
                .fetch_add(profit_lamports, Ordering::SeqCst) + profit_lamports;
            
            // Oblicz całkowity zysk w USD
            let total_sol = total_lamports as f64 / 1_000_000_000.0;
            let total_usd = total_sol * SOL_PRICE_USD;
            
            // Sprawdź czy osiągnięto nowy milestone
            let current_thousands = (total_usd / PROFIT_THRESHOLD_USD) as u64;
            let last_thousands = self.last_milestone_thousands.load(Ordering::SeqCst);
            
            if current_thousands > last_thousands {
                // Nowy milestone!
                self.last_milestone_thousands.store(current_thousands, Ordering::SeqCst);
                
                let milestone_usd = current_thousands as f64 * PROFIT_THRESHOLD_USD;
                self.send_milestone_email(milestone_usd, total_sol, position).await?;
            }
        }
        
        Ok(())
    }
    
    /// Rejestruje stratę
    async fn record_loss(&self, position: &Position) -> Result<()> {
        let pnl_sol = position.unrealized_pnl_sol();
        info!(
            "📉 Loss recorded: {:.4} SOL on {}",
            pnl_sol,
            position.symbol.as_deref().unwrap_or(&position.mint_address)
        );
        Ok(())
    }
    
    /// Wysyła email o osiągnięciu milestone'a
    async fn send_milestone_email(
        &self,
        milestone_usd: f64,
        total_sol: f64,
        last_position: &Position,
    ) -> Result<()> {
        let html_content = format!(
            r#"
            <div style="font-family: Arial, sans-serif; max-width: 600px; margin: 0 auto;">
                <div style="background: linear-gradient(135deg, #10b981 0%, #059669 100%); padding: 30px; border-radius: 10px; text-align: center;">
                    <h1 style="color: white; margin: 0; font-size: 48px;">💰 ${:.0}</h1>
                    <p style="color: rgba(255,255,255,0.9); margin: 10px 0 0 0; font-size: 18px;">
                        Profit Milestone Reached!
                    </p>
                </div>
                
                <div style="padding: 20px;">
                    <h2 style="color: #1f2937;">🎉 Congratulations!</h2>
                    <p>Your Pump.fun Sniper Bot has reached a new profit milestone!</p>
                    
                    <div style="background: #f3f4f6; padding: 20px; border-radius: 8px; margin: 20px 0;">
                        <h3 style="margin-top: 0; color: #374151;">📊 Statistics</h3>
                        <table style="width: 100%; border-collapse: collapse;">
                            <tr>
                                <td style="padding: 8px 0; color: #6b7280;">Total Profit (USD)</td>
                                <td style="padding: 8px 0; text-align: right; font-weight: bold; color: #10b981;">
                                    ${:.2}
                                </td>
                            </tr>
                            <tr>
                                <td style="padding: 8px 0; color: #6b7280;">Total Profit (SOL)</td>
                                <td style="padding: 8px 0; text-align: right; font-weight: bold;">
                                    {:.4} SOL
                                </td>
                            </tr>
                            <tr>
                                <td style="padding: 8px 0; color: #6b7280;">Last Winning Trade</td>
                                <td style="padding: 8px 0; text-align: right;">
                                    {}
                                </td>
                            </tr>
                        </table>
                    </div>
                    
                    <div style="background: #fef3c7; padding: 15px; border-radius: 8px; border-left: 4px solid #f59e0b;">
                        <p style="margin: 0; color: #92400e;">
                            <strong>💡 Tip:</strong> Consider taking some profits off the table!
                        </p>
                    </div>
                    
                    <p style="margin-top: 20px;">
                        <a href="https://solscan.io/token/{}" 
                           style="display: inline-block; background: #3b82f6; color: white; padding: 12px 24px; 
                                  text-decoration: none; border-radius: 6px;">
                            View Last Trade on Solscan →
                        </a>
                    </p>
                </div>
                
                <hr style="border: 1px solid #e5e7eb; margin: 20px 0;">
                
                <p style="color: #9ca3af; font-size: 12px; text-align: center;">
                    Pump.fun Sniper Bot | Automated Trading System<br>
                    Next notification at ${:.0} profit
                </p>
            </div>
            "#,
            milestone_usd,
            milestone_usd,
            total_sol,
            last_position.symbol.as_deref().unwrap_or("Unknown"),
            last_position.mint_address,
            milestone_usd + PROFIT_THRESHOLD_USD
        );
        
        let subject = format!("💰 ${:.0} Profit Milestone Reached!", milestone_usd);
        
        info!("📧 Sending milestone email: ${:.0} profit!", milestone_usd);
        
        self.send_email(&subject, &html_content).await
    }
    
    /// Wysyła powiadomienie o nowym trade (tylko loguje, nie wysyła maila)
    pub async fn notify_new_trade(&self, position: &Position) -> Result<()> {
        info!(
            "📈 New position opened: {} ({:.4} SOL)",
            position.symbol.as_deref().unwrap_or(&position.mint_address),
            position.amount_sol_lamports as f64 / 1_000_000_000.0
        );
        Ok(())
    }
    
    /// Wysyła dzienny raport emailem
    pub async fn send_daily_report(&self, stats: &DailyStats) -> Result<()> {
        let total_usd = stats.total_pnl_sol * SOL_PRICE_USD;
        
        let profit_color = if stats.total_pnl_sol >= 0.0 { "#10b981" } else { "#ef4444" };
        let profit_sign = if stats.total_pnl_sol >= 0.0 { "+" } else { "" };
        
        let html_content = format!(
            r#"
            <div style="font-family: Arial, sans-serif; max-width: 600px; margin: 0 auto;">
                <h1 style="color: #1f2937;">📊 Daily Trading Report</h1>
                
                <div style="background: #f3f4f6; padding: 20px; border-radius: 8px; margin: 20px 0;">
                    <div style="text-align: center; margin-bottom: 20px;">
                        <p style="color: #6b7280; margin: 0;">Today's P&L</p>
                        <h2 style="color: {}; margin: 10px 0; font-size: 36px;">
                            {}{:.4} SOL
                        </h2>
                        <p style="color: #6b7280; margin: 0;">≈ ${:.2}</p>
                    </div>
                    
                    <table style="width: 100%; border-collapse: collapse;">
                        <tr>
                            <td style="padding: 8px 0; color: #6b7280;">Total Trades</td>
                            <td style="padding: 8px 0; text-align: right; font-weight: bold;">{}</td>
                        </tr>
                        <tr>
                            <td style="padding: 8px 0; color: #6b7280;">Wins</td>
                            <td style="padding: 8px 0; text-align: right; color: #10b981;">{}</td>
                        </tr>
                        <tr>
                            <td style="padding: 8px 0; color: #6b7280;">Losses</td>
                            <td style="padding: 8px 0; text-align: right; color: #ef4444;">{}</td>
                        </tr>
                        <tr>
                            <td style="padding: 8px 0; color: #6b7280;">Win Rate</td>
                            <td style="padding: 8px 0; text-align: right; font-weight: bold;">{:.1}%</td>
                        </tr>
                        <tr>
                            <td style="padding: 8px 0; color: #6b7280;">Total Spent</td>
                            <td style="padding: 8px 0; text-align: right;">{:.4} SOL</td>
                        </tr>
                    </table>
                </div>
                
                <p style="color: #9ca3af; font-size: 12px; text-align: center;">
                    Pump.fun Sniper Bot | Daily Report
                </p>
            </div>
            "#,
            profit_color,
            profit_sign,
            stats.total_pnl_sol,
            total_usd.abs(),
            stats.trade_count,
            stats.wins,
            stats.losses,
            stats.win_rate(),
            stats.spent_sol
        );
        
        let subject = format!(
            "📊 Daily Report: {}{:.4} SOL ({:.1}% win rate)",
            profit_sign,
            stats.total_pnl_sol,
            stats.win_rate()
        );
        
        self.send_email(&subject, &html_content).await
    }
    
    /// Wysyła ogólne powiadomienie (tylko dla milestone'ów)
    pub async fn send_notification(&self, notification: Notification) -> Result<()> {
        if !self.config.email.enabled {
            debug!("Email disabled, skipping notification: {}", notification.title);
            return Ok(());
        }
        
        // Wysyłaj emaile tylko dla milestone'ów
        if matches!(notification.notification_type, NotificationType::Milestone) {
            self.send_email(&notification.title, &notification.message).await?;
        } else {
            debug!("Notification logged (not sent via email): {}", notification.title);
        }
        
        Ok(())
    }
    
    /// Wysyła email przez Resend API
    async fn send_email(&self, subject: &str, html_content: &str) -> Result<()> {
        let api_key = self.config.email.resend_api_key.as_ref()
            .context("Resend API key not configured")?;
        let to_email = self.config.email.to_email.as_ref()
            .context("Recipient email not configured")?;
        
        let payload = serde_json::json!({
            "from": "Pump.fun Sniper Bot <onboarding@resend.dev>",
            "to": [to_email],
            "subject": subject,
            "html": html_content
        });
        
        let response = self.http_client
            .post("https://api.resend.com/emails")
            .header("Authorization", format!("Bearer {}", api_key))
            .header("Content-Type", "application/json")
            .json(&payload)
            .send()
            .await
            .context("Failed to send email via Resend")?;
        
        if !response.status().is_success() {
            let error_text = response.text().await.unwrap_or_default();
            warn!("Resend API error: {}", error_text);
            return Err(anyhow::anyhow!("Resend API error: {}", error_text));
        }
        
        info!("📧 Email sent successfully: {}", subject);
        Ok(())
    }
}

/// Builder dla powiadomień
pub struct NotificationBuilder {
    notification_type: NotificationType,
    title: String,
    message: String,
    extra_data: Option<String>,
}

impl NotificationBuilder {
    pub fn new() -> Self {
        Self {
            notification_type: NotificationType::Info,
            title: String::new(),
            message: String::new(),
            extra_data: None,
        }
    }
    
    pub fn notification_type(mut self, t: NotificationType) -> Self {
        self.notification_type = t;
        self
    }
    
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }
    
    pub fn message(mut self, message: impl Into<String>) -> Self {
        self.message = message.into();
        self
    }
    
    pub fn extra_data(mut self, data: impl Into<String>) -> Self {
        self.extra_data = Some(data.into());
        self
    }
    
    pub fn build(self) -> Notification {
        Notification {
            notification_type: self.notification_type,
            title: self.title,
            message: self.message,
            extra_data: self.extra_data,
        }
    }
}

impl Default for NotificationBuilder {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_notification_builder() {
        let notification = NotificationBuilder::new()
            .notification_type(NotificationType::Success)
            .title("Test Title")
            .message("Test Message")
            .extra_data("https://example.com")
            .build();
        
        assert_eq!(notification.title, "Test Title");
        assert_eq!(notification.message, "Test Message");
        assert!(matches!(notification.notification_type, NotificationType::Success));
    }
    
    #[test]
    fn test_profit_threshold() {
        // 1000 USD przy cenie SOL = 150 USD = 6.67 SOL
        let sol_for_1000_usd = PROFIT_THRESHOLD_USD / SOL_PRICE_USD;
        assert!(sol_for_1000_usd > 6.0 && sol_for_1000_usd < 7.0);
    }
}
