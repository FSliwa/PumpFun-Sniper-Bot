//! # Database Module
//! 
//! Moduł odpowiedzialny za przechowywanie historii trade'ów w SQLite.
//! Służy do celów podatkowych, analityki i backtestingu.

use crate::trader::{DailyStats, Position, PositionStatus};
use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;
use std::sync::Arc;
use tokio::sync::Mutex;
use tracing::{debug, error, info};
use uuid::Uuid;

/// Zarządca bazy danych
pub struct Database {
    conn: Arc<Mutex<Connection>>,
}

impl Database {
    /// Tworzy lub otwiera bazę danych
    pub async fn new(path: &Path) -> Result<Self> {
        // Utwórz katalog jeśli nie istnieje
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .context("Failed to create database directory")?;
        }
        
        let conn = Connection::open(path)
            .context("Failed to open database")?;
        
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        
        db.initialize().await?;
        
        info!("📁 Database initialized: {:?}", path);
        Ok(db)
    }
    
    /// Inicjalizuje schemat bazy danych
    async fn initialize(&self) -> Result<()> {
        let conn = self.conn.lock().await;
        
        // Tabela pozycji/trade'ów
        conn.execute(
            r#"
            CREATE TABLE IF NOT EXISTS trades (
                id TEXT PRIMARY KEY,
                mint_address TEXT NOT NULL,
                symbol TEXT,
                creator TEXT,
                amount_tokens INTEGER NOT NULL,
                amount_sol_lamports INTEGER NOT NULL,
                entry_price REAL NOT NULL,
                exit_price REAL,
                opened_at TEXT NOT NULL,
                closed_at TEXT,
                status TEXT NOT NULL,
                buy_signature TEXT NOT NULL,
                sell_signature TEXT,
                realized_pnl_sol REAL,
                take_profit_percent REAL NOT NULL,
                stop_loss_percent REAL NOT NULL,
                created_at TEXT NOT NULL DEFAULT (datetime('now'))
            )
            "#,
            [],
        )?;
        
        // Tabela dziennych statystyk
        conn.execute(
            r#"
            CREATE TABLE IF NOT EXISTS daily_stats (
                date TEXT PRIMARY KEY,
                trade_count INTEGER NOT NULL DEFAULT 0,
                wins INTEGER NOT NULL DEFAULT 0,
                losses INTEGER NOT NULL DEFAULT 0,
                total_pnl_sol REAL NOT NULL DEFAULT 0,
                spent_sol REAL NOT NULL DEFAULT 0,
                consecutive_losses INTEGER NOT NULL DEFAULT 0,
                updated_at TEXT NOT NULL DEFAULT (datetime('now'))
            )
            "#,
            [],
        )?;
        
        // Tabela blacklisty
        conn.execute(
            r#"
            CREATE TABLE IF NOT EXISTS blacklist (
                address TEXT PRIMARY KEY,
                type TEXT NOT NULL, -- 'creator' or 'token'
                reason TEXT,
                added_at TEXT NOT NULL DEFAULT (datetime('now'))
            )
            "#,
            [],
        )?;
        
        // Tabela logów
        conn.execute(
            r#"
            CREATE TABLE IF NOT EXISTS logs (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                level TEXT NOT NULL,
                message TEXT NOT NULL,
                context TEXT,
                created_at TEXT NOT NULL DEFAULT (datetime('now'))
            )
            "#,
            [],
        )?;
        
        // === NEW: Creator Reputation Table ===
        conn.execute(
            r#"
            CREATE TABLE IF NOT EXISTS creator_reputation (
                creator_address TEXT PRIMARY KEY,
                total_trades INTEGER NOT NULL DEFAULT 0,
                profitable_trades INTEGER NOT NULL DEFAULT 0,
                losing_trades INTEGER NOT NULL DEFAULT 0,
                total_pnl_sol REAL NOT NULL DEFAULT 0,
                avg_pnl_percent REAL NOT NULL DEFAULT 0,
                is_blacklisted INTEGER NOT NULL DEFAULT 0,
                blacklist_reason TEXT,
                first_seen_at TEXT NOT NULL DEFAULT (datetime('now')),
                last_seen_at TEXT NOT NULL DEFAULT (datetime('now')),
                updated_at TEXT NOT NULL DEFAULT (datetime('now'))
            )
            "#,
            [],
        )?;
        
        // Indeksy
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_trades_mint ON trades(mint_address)",
            [],
        )?;
        
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_trades_opened ON trades(opened_at)",
            [],
        )?;
        
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_trades_status ON trades(status)",
            [],
        )?;
        
        // Indeks dla creator reputation (szybkie wyszukiwanie blacklisted)
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_creator_blacklisted ON creator_reputation(is_blacklisted)",
            [],
        )?;
        
        Ok(())
    }
    
    /// Zapisuje pozycję do bazy (Non-blocking)
    pub async fn save_trade(&self, position: &Position) -> Result<()> {
        let position = position.clone();
        let conn_arc = self.conn.clone();
        
        tokio::task::spawn_blocking(move || {
            let conn = conn_arc.blocking_lock();
            
            conn.execute(
                r#"
                INSERT OR REPLACE INTO trades (
                    id, mint_address, symbol, creator, amount_tokens, amount_sol_lamports,
                    entry_price, exit_price, opened_at, closed_at, status,
                    buy_signature, sell_signature, realized_pnl_sol,
                    take_profit_percent, stop_loss_percent
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
                "#,
                params![
                    position.id.to_string(),
                    position.mint_address,
                    position.symbol,
                    position.creator,
                    position.amount_tokens as i64,
                    position.amount_sol_lamports as i64,
                    position.entry_price,
                    position.current_price,
                    position.opened_at.to_rfc3339(),
                    position.closed_at.map(|t| t.to_rfc3339()),
                    format!("{:?}", position.status),
                    position.buy_signature,
                    position.sell_signature,
                    position.realized_pnl_sol,
                    position.take_profit_percent.to_string().parse::<f64>().unwrap_or(300.0),
                    position.stop_loss_percent.to_string().parse::<f64>().unwrap_or(50.0),
                ],
            ).context("Failed to execute save_trade query")
        }).await??;
        
        debug!("Saved trade {} to database", position.id);
        Ok(())
    }
    
    /// Pobiera trade po ID
    pub async fn get_trade(&self, id: &Uuid) -> Result<Option<TradeRecord>> {
        let conn = self.conn.lock().await;
        
        let mut stmt = conn.prepare(
            "SELECT * FROM trades WHERE id = ?1"
        )?;
        
        let result = stmt.query_row(params![id.to_string()], |row| {
            Ok(TradeRecord {
                id: row.get(0)?,
                mint_address: row.get(1)?,
                symbol: row.get(2)?,
                creator: row.get(3)?,
                amount_tokens: row.get(4)?,
                amount_sol_lamports: row.get(5)?,
                entry_price: row.get(6)?,
                exit_price: row.get(7)?,
                opened_at: row.get(8)?,
                closed_at: row.get(9)?,
                status: row.get(10)?,
                buy_signature: row.get(11)?,
                sell_signature: row.get(12)?,
                realized_pnl_sol: row.get(13)?,
                take_profit_percent: row.get(14)?,
                stop_loss_percent: row.get(15)?,
            })
        }).optional()?;
        
        Ok(result)
    }
    
    /// Pobiera wszystkie otwarte pozycje
    pub async fn get_open_trades(&self) -> Result<Vec<TradeRecord>> {
        let conn = self.conn.lock().await;
        
        let mut stmt = conn.prepare(
            "SELECT * FROM trades WHERE status = 'Open' ORDER BY opened_at DESC"
        )?;
        
        let trades = stmt.query_map([], |row| {
            Ok(TradeRecord {
                id: row.get(0)?,
                mint_address: row.get(1)?,
                symbol: row.get(2)?,
                creator: row.get(3)?,
                amount_tokens: row.get(4)?,
                amount_sol_lamports: row.get(5)?,
                entry_price: row.get(6)?,
                exit_price: row.get(7)?,
                opened_at: row.get(8)?,
                closed_at: row.get(9)?,
                status: row.get(10)?,
                buy_signature: row.get(11)?,
                sell_signature: row.get(12)?,
                realized_pnl_sol: row.get(13)?,
                take_profit_percent: row.get(14)?,
                stop_loss_percent: row.get(15)?,
            })
        })?;
        
        trades.collect::<Result<Vec<_>, _>>()
            .context("Failed to collect open trades")
    }
    
    /// Pobiera wszystkie trades w danym zakresie dat
    pub async fn get_trades_in_range(
        &self,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Vec<TradeRecord>> {
        let conn = self.conn.lock().await;
        
        let mut stmt = conn.prepare(
            "SELECT * FROM trades WHERE opened_at >= ?1 AND opened_at <= ?2 ORDER BY opened_at DESC"
        )?;
        
        let trades = stmt.query_map(
            params![from.to_rfc3339(), to.to_rfc3339()],
            |row| {
                Ok(TradeRecord {
                    id: row.get(0)?,
                    mint_address: row.get(1)?,
                    symbol: row.get(2)?,
                    creator: row.get(3)?,
                    amount_tokens: row.get(4)?,
                    amount_sol_lamports: row.get(5)?,
                    entry_price: row.get(6)?,
                    exit_price: row.get(7)?,
                    opened_at: row.get(8)?,
                    closed_at: row.get(9)?,
                    status: row.get(10)?,
                    buy_signature: row.get(11)?,
                    sell_signature: row.get(12)?,
                    realized_pnl_sol: row.get(13)?,
                    take_profit_percent: row.get(14)?,
                    stop_loss_percent: row.get(15)?,
                })
            },
        )?;
        
        trades.collect::<Result<Vec<_>, _>>()
            .context("Failed to collect trades")
    }
    
    /// Pobiera dzisiejsze statystyki
    pub async fn get_today_stats(&self) -> Result<Option<DailyStatsRecord>> {
        let conn = self.conn.lock().await;
        let today = Utc::now().format("%Y-%m-%d").to_string();
        
        let mut stmt = conn.prepare(
            "SELECT * FROM daily_stats WHERE date = ?1"
        )?;
        
        let result = stmt.query_row(params![today], |row| {
            Ok(DailyStatsRecord {
                date: row.get(0)?,
                trade_count: row.get(1)?,
                wins: row.get(2)?,
                losses: row.get(3)?,
                total_pnl_sol: row.get(4)?,
                spent_sol: row.get(5)?,
                consecutive_losses: row.get(6)?,
            })
        }).optional()?;
        
        Ok(result)
    }
    
    /// Aktualizuje dzienne statystyki
    pub async fn update_daily_stats(&self, stats: &DailyStats) -> Result<()> {
        let conn = self.conn.lock().await;
        let today = Utc::now().format("%Y-%m-%d").to_string();
        
        conn.execute(
            r#"
            INSERT OR REPLACE INTO daily_stats (
                date, trade_count, wins, losses, total_pnl_sol,
                spent_sol, consecutive_losses, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, datetime('now'))
            "#,
            params![
                today,
                stats.trade_count,
                stats.wins,
                stats.losses,
                stats.total_pnl_sol,
                stats.spent_sol,
                stats.consecutive_losses,
            ],
        )?;
        
        Ok(())
    }
    
    /// Dodaje adres do blacklisty
    pub async fn add_to_blacklist(&self, address: &str, blacklist_type: &str, reason: &str) -> Result<()> {
        let conn = self.conn.lock().await;
        
        conn.execute(
            "INSERT OR REPLACE INTO blacklist (address, type, reason) VALUES (?1, ?2, ?3)",
            params![address, blacklist_type, reason],
        )?;
        
        info!("Added {} to blacklist: {} ({})", blacklist_type, address, reason);
        Ok(())
    }
    
    /// Sprawdza czy adres jest na blackliście
    pub async fn is_blacklisted(&self, address: &str) -> Result<bool> {
        let conn = self.conn.lock().await;
        
        let count: i32 = conn.query_row(
            "SELECT COUNT(*) FROM blacklist WHERE address = ?1",
            params![address],
            |row| row.get(0),
        )?;
        
        Ok(count > 0)
    }
    
    /// Dodaje log do bazy
    pub async fn log(&self, level: &str, message: &str, context: Option<&str>) -> Result<()> {
        let conn = self.conn.lock().await;
        
        conn.execute(
            "INSERT INTO logs (level, message, context) VALUES (?1, ?2, ?3)",
            params![level, message, context],
        )?;
        
        Ok(())
    }
    
    /// Pobiera statystyki ogólne
    pub async fn get_overall_stats(&self) -> Result<OverallStats> {
        let conn = self.conn.lock().await;
        
        let total_trades: i32 = conn.query_row(
            "SELECT COUNT(*) FROM trades",
            [],
            |row| row.get(0),
        )?;
        
        let total_pnl: f64 = conn.query_row(
            "SELECT COALESCE(SUM(realized_pnl_sol), 0) FROM trades WHERE status != 'Open'",
            [],
            |row| row.get(0),
        )?;
        
        let wins: i32 = conn.query_row(
            "SELECT COUNT(*) FROM trades WHERE status = 'ClosedProfit'",
            [],
            |row| row.get(0),
        )?;
        
        let losses: i32 = conn.query_row(
            "SELECT COUNT(*) FROM trades WHERE status = 'ClosedLoss'",
            [],
            |row| row.get(0),
        )?;
        
        let best_trade: f64 = conn.query_row(
            "SELECT COALESCE(MAX(realized_pnl_sol), 0) FROM trades",
            [],
            |row| row.get(0),
        )?;
        
        let worst_trade: f64 = conn.query_row(
            "SELECT COALESCE(MIN(realized_pnl_sol), 0) FROM trades",
            [],
            |row| row.get(0),
        )?;
        
        Ok(OverallStats {
            total_trades,
            total_pnl_sol: total_pnl,
            wins,
            losses,
            win_rate: if total_trades > 0 {
                (wins as f64 / total_trades as f64) * 100.0
            } else {
                0.0
            },
            best_trade_pnl: best_trade,
            worst_trade_pnl: worst_trade,
        })
    }
    
    /// Eksportuje trades do CSV (dla celów podatkowych)
    pub async fn export_to_csv(&self, path: &Path) -> Result<()> {
        let conn = self.conn.lock().await;
        
        let mut stmt = conn.prepare(
            "SELECT * FROM trades ORDER BY opened_at"
        )?;
        
        let trades = stmt.query_map([], |row| {
            Ok(TradeRecord {
                id: row.get(0)?,
                mint_address: row.get(1)?,
                symbol: row.get(2)?,
                creator: row.get(3)?,
                amount_tokens: row.get(4)?,
                amount_sol_lamports: row.get(5)?,
                entry_price: row.get(6)?,
                exit_price: row.get(7)?,
                opened_at: row.get(8)?,
                closed_at: row.get(9)?,
                status: row.get(10)?,
                buy_signature: row.get(11)?,
                sell_signature: row.get(12)?,
                realized_pnl_sol: row.get(13)?,
                take_profit_percent: row.get(14)?,
                stop_loss_percent: row.get(15)?,
            })
        })?;
        
        let mut csv_content = String::from(
            "ID,Mint Address,Symbol,Amount Tokens,Amount SOL,Entry Price,Exit Price,\
             Opened At,Closed At,Status,Buy TX,Sell TX,Realized PnL SOL,TP%,SL%\n"
        );
        
        for trade in trades {
            let t = trade?;
            csv_content.push_str(&format!(
                "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}\n",
                t.id,
                t.mint_address,
                t.symbol.unwrap_or_default(),
                t.amount_tokens,
                t.amount_sol_lamports as f64 / 1_000_000_000.0,
                t.entry_price,
                t.exit_price.unwrap_or(0.0),
                t.opened_at,
                t.closed_at.unwrap_or_default(),
                t.status,
                t.buy_signature,
                t.sell_signature.unwrap_or_default(),
                t.realized_pnl_sol.unwrap_or(0.0),
                t.take_profit_percent,
                t.stop_loss_percent,
            ));
        }
        
        std::fs::write(path, csv_content)
            .context("Failed to write CSV file")?;
        
        info!("Exported trades to {:?}", path);
        Ok(())
    }
}

/// Rekord trade'a z bazy
#[derive(Debug, Clone)]
pub struct TradeRecord {
    pub id: String,
    pub mint_address: String,
    pub symbol: Option<String>,
    pub creator: Option<String>,
    pub amount_tokens: i64,
    pub amount_sol_lamports: i64,
    pub entry_price: f64,
    pub exit_price: Option<f64>,
    pub opened_at: String,
    pub closed_at: Option<String>,
    pub status: String,
    pub buy_signature: String,
    pub sell_signature: Option<String>,
    pub realized_pnl_sol: Option<f64>,
    pub take_profit_percent: f64,
    pub stop_loss_percent: f64,
}

/// Rekord dziennych statystyk
#[derive(Debug, Clone)]
pub struct DailyStatsRecord {
    pub date: String,
    pub trade_count: i32,
    pub wins: i32,
    pub losses: i32,
    pub total_pnl_sol: f64,
    pub spent_sol: f64,
    pub consecutive_losses: i32,
}

/// Statystyki ogólne
#[derive(Debug, Clone)]
pub struct OverallStats {
    pub total_trades: i32,
    pub total_pnl_sol: f64,
    pub wins: i32,
    pub losses: i32,
    pub win_rate: f64,
    pub best_trade_pnl: f64,
    pub worst_trade_pnl: f64,
}

impl std::fmt::Display for OverallStats {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "📊 Overall Stats:\n\
             Total Trades: {}\n\
             Total P&L: {:.6} SOL\n\
             Win Rate: {:.1}% ({}/{})\n\
             Best Trade: +{:.6} SOL\n\
             Worst Trade: {:.6} SOL",
            self.total_trades,
            self.total_pnl_sol,
            self.win_rate,
            self.wins,
            self.losses,
            self.best_trade_pnl,
            self.worst_trade_pnl
        )
    }
}

// ==========================================
// === CREATOR REPUTATION SYSTEM (NEW) ===
// ==========================================

/// Reputacja twórcy tokenów - przechowywana w pamięci i SQLite
#[derive(Debug, Clone)]
pub struct CreatorReputation {
    pub creator_address: String,
    pub total_trades: u32,
    pub profitable_trades: u32,
    pub losing_trades: u32,
    pub total_pnl_sol: f64,
    pub avg_pnl_percent: f64,
    pub is_blacklisted: bool,
    pub blacklist_reason: Option<String>,
    pub first_seen_at: DateTime<Utc>,
    pub last_seen_at: DateTime<Utc>,
}

impl CreatorReputation {
    /// Tworzy nową reputację dla nieznanego twórcy
    pub fn new(creator_address: String) -> Self {
        Self {
            creator_address,
            total_trades: 0,
            profitable_trades: 0,
            losing_trades: 0,
            total_pnl_sol: 0.0,
            avg_pnl_percent: 0.0,
            is_blacklisted: false,
            blacklist_reason: None,
            first_seen_at: Utc::now(),
            last_seen_at: Utc::now(),
        }
    }
    
    /// Oblicza win rate (0.0 - 1.0)
    pub fn win_rate(&self) -> f64 {
        if self.total_trades == 0 {
            return 0.5; // Neutral dla nieznanych
        }
        self.profitable_trades as f64 / self.total_trades as f64
    }
    
    /// Sprawdza czy creator powinien być auto-blacklisted
    /// Warunki: >= 3 trade'y i win rate < 20%
    pub fn should_auto_blacklist(&self) -> bool {
        self.total_trades >= 3 && self.win_rate() < 0.20
    }
    
    /// Aktualizuje reputację po zamkniętej pozycji
    pub fn update_after_trade(&mut self, pnl_sol: f64, pnl_percent: f64) {
        self.total_trades += 1;
        self.total_pnl_sol += pnl_sol;
        
        if pnl_sol > 0.0 {
            self.profitable_trades += 1;
        } else {
            self.losing_trades += 1;
        }
        
        // Średni % zysk/strata (rolling average)
        let prev_total = (self.total_trades - 1) as f64;
        let new_total = self.total_trades as f64;
        self.avg_pnl_percent = (self.avg_pnl_percent * prev_total + pnl_percent) / new_total;
        
        self.last_seen_at = Utc::now();
        
        // Auto-blacklist jeśli spełnia warunki
        if self.should_auto_blacklist() && !self.is_blacklisted {
            self.is_blacklisted = true;
            self.blacklist_reason = Some(format!(
                "Auto-blacklisted: {} trades, {:.1}% win rate, {:.4} SOL total P&L",
                self.total_trades,
                self.win_rate() * 100.0,
                self.total_pnl_sol
            ));
        }
    }
    
    /// Ocena priorytetowa (wyższy = lepszy creator)
    /// Używana do sortowania/filtrowania tokenów
    pub fn priority_score(&self) -> f64 {
        if self.is_blacklisted {
            return -1000.0;
        }
        if self.total_trades == 0 {
            return 0.0; // Neutralny dla nieznanych
        }
        
        // Score = win_rate * 100 + avg_pnl_percent + log(total_trades)
        let wr_bonus = self.win_rate() * 100.0;
        let pnl_bonus = self.avg_pnl_percent.min(100.0).max(-50.0);
        let experience_bonus = (self.total_trades as f64).ln() * 5.0;
        
        wr_bonus + pnl_bonus + experience_bonus
    }
}

impl Database {
    // === CREATOR REPUTATION METHODS ===
    
    /// Pobiera reputację twórcy z bazy
    pub async fn get_creator_reputation(&self, creator_address: &str) -> Result<Option<CreatorReputation>> {
        let conn = self.conn.lock().await;
        
        let mut stmt = conn.prepare(
            r#"
            SELECT creator_address, total_trades, profitable_trades, losing_trades,
                   total_pnl_sol, avg_pnl_percent, is_blacklisted, blacklist_reason,
                   first_seen_at, last_seen_at
            FROM creator_reputation
            WHERE creator_address = ?1
            "#
        )?;
        
        let result = stmt.query_row(params![creator_address], |row| {
            Ok(CreatorReputation {
                creator_address: row.get(0)?,
                total_trades: row.get::<_, i32>(1)? as u32,
                profitable_trades: row.get::<_, i32>(2)? as u32,
                losing_trades: row.get::<_, i32>(3)? as u32,
                total_pnl_sol: row.get(4)?,
                avg_pnl_percent: row.get(5)?,
                is_blacklisted: row.get::<_, i32>(6)? == 1,
                blacklist_reason: row.get(7)?,
                first_seen_at: row.get::<_, String>(8)?
                    .parse::<DateTime<Utc>>()
                    .unwrap_or_else(|_| Utc::now()),
                last_seen_at: row.get::<_, String>(9)?
                    .parse::<DateTime<Utc>>()
                    .unwrap_or_else(|_| Utc::now()),
            })
        }).optional()?;
        
        Ok(result)
    }
    
    /// Zapisuje/aktualizuje reputację twórcy w bazie
    pub async fn save_creator_reputation(&self, rep: &CreatorReputation) -> Result<()> {
        let conn = self.conn.lock().await;
        
        conn.execute(
            r#"
            INSERT INTO creator_reputation (
                creator_address, total_trades, profitable_trades, losing_trades,
                total_pnl_sol, avg_pnl_percent, is_blacklisted, blacklist_reason,
                first_seen_at, last_seen_at, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, datetime('now'))
            ON CONFLICT(creator_address) DO UPDATE SET
                total_trades = excluded.total_trades,
                profitable_trades = excluded.profitable_trades,
                losing_trades = excluded.losing_trades,
                total_pnl_sol = excluded.total_pnl_sol,
                avg_pnl_percent = excluded.avg_pnl_percent,
                is_blacklisted = excluded.is_blacklisted,
                blacklist_reason = excluded.blacklist_reason,
                last_seen_at = excluded.last_seen_at,
                updated_at = datetime('now')
            "#,
            params![
                rep.creator_address,
                rep.total_trades as i32,
                rep.profitable_trades as i32,
                rep.losing_trades as i32,
                rep.total_pnl_sol,
                rep.avg_pnl_percent,
                if rep.is_blacklisted { 1 } else { 0 },
                rep.blacklist_reason,
                rep.first_seen_at.to_rfc3339(),
                rep.last_seen_at.to_rfc3339(),
            ],
        )?;
        
        debug!("Saved creator reputation: {} (trades: {}, win: {:.1}%)",
            rep.creator_address,
            rep.total_trades,
            rep.win_rate() * 100.0
        );
        
        Ok(())
    }
    
    /// Pobiera wszystkich blacklisted twórców (do in-memory cache)
    pub async fn get_blacklisted_creators(&self) -> Result<Vec<CreatorReputation>> {
        let conn = self.conn.lock().await;
        
        let mut stmt = conn.prepare(
            r#"
            SELECT creator_address, total_trades, profitable_trades, losing_trades,
                   total_pnl_sol, avg_pnl_percent, is_blacklisted, blacklist_reason,
                   first_seen_at, last_seen_at
            FROM creator_reputation
            WHERE is_blacklisted = 1
            "#
        )?;
        
        let rows = stmt.query_map([], |row| {
            Ok(CreatorReputation {
                creator_address: row.get(0)?,
                total_trades: row.get::<_, i32>(1)? as u32,
                profitable_trades: row.get::<_, i32>(2)? as u32,
                losing_trades: row.get::<_, i32>(3)? as u32,
                total_pnl_sol: row.get(4)?,
                avg_pnl_percent: row.get(5)?,
                is_blacklisted: row.get::<_, i32>(6)? == 1,
                blacklist_reason: row.get(7)?,
                first_seen_at: row.get::<_, String>(8)?
                    .parse::<DateTime<Utc>>()
                    .unwrap_or_else(|_| Utc::now()),
                last_seen_at: row.get::<_, String>(9)?
                    .parse::<DateTime<Utc>>()
                    .unwrap_or_else(|_| Utc::now()),
            })
        })?;
        
        let mut creators = Vec::new();
        for row in rows {
            if let Ok(rep) = row {
                creators.push(rep);
            }
        }
        
        Ok(creators)
    }
    
    /// Pobiera wszystkie reputacje (do pełnego in-memory cache)
    pub async fn get_all_creator_reputations(&self) -> Result<Vec<CreatorReputation>> {
        let conn = self.conn.lock().await;
        
        let mut stmt = conn.prepare(
            r#"
            SELECT creator_address, total_trades, profitable_trades, losing_trades,
                   total_pnl_sol, avg_pnl_percent, is_blacklisted, blacklist_reason,
                   first_seen_at, last_seen_at
            FROM creator_reputation
            "#
        )?;
        
        let rows = stmt.query_map([], |row| {
            Ok(CreatorReputation {
                creator_address: row.get(0)?,
                total_trades: row.get::<_, i32>(1)? as u32,
                profitable_trades: row.get::<_, i32>(2)? as u32,
                losing_trades: row.get::<_, i32>(3)? as u32,
                total_pnl_sol: row.get(4)?,
                avg_pnl_percent: row.get(5)?,
                is_blacklisted: row.get::<_, i32>(6)? == 1,
                blacklist_reason: row.get(7)?,
                first_seen_at: row.get::<_, String>(8)?
                    .parse::<DateTime<Utc>>()
                    .unwrap_or_else(|_| Utc::now()),
                last_seen_at: row.get::<_, String>(9)?
                    .parse::<DateTime<Utc>>()
                    .unwrap_or_else(|_| Utc::now()),
            })
        })?;
        
        let mut creators = Vec::new();
        for row in rows {
            if let Ok(rep) = row {
                creators.push(rep);
            }
        }
        
        info!("📋 Loaded {} creator reputations from database", creators.len());
        Ok(creators)
    }
    
    /// Sprawdza czy creator jest na blackliście (quick check)
    pub async fn is_creator_blacklisted(&self, creator_address: &str) -> Result<bool> {
        let conn = self.conn.lock().await;
        
        let count: i32 = conn.query_row(
            "SELECT COUNT(*) FROM creator_reputation WHERE creator_address = ?1 AND is_blacklisted = 1",
            params![creator_address],
            |row| row.get(0),
        )?;
        
        Ok(count > 0)
    }
    
    /// Statystyki reputacji (do logowania)
    pub async fn get_creator_reputation_stats(&self) -> Result<(i32, i32, i32)> {
        let conn = self.conn.lock().await;
        
        let total: i32 = conn.query_row(
            "SELECT COUNT(*) FROM creator_reputation",
            [],
            |row| row.get(0),
        )?;
        
        let blacklisted: i32 = conn.query_row(
            "SELECT COUNT(*) FROM creator_reputation WHERE is_blacklisted = 1",
            [],
            |row| row.get(0),
        )?;
        
        let good: i32 = conn.query_row(
            "SELECT COUNT(*) FROM creator_reputation WHERE total_trades >= 3 AND 
             CAST(profitable_trades AS REAL) / total_trades >= 0.6",
            [],
            |row| row.get(0),
        )?;
        
        Ok((total, blacklisted, good))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;
    
    #[tokio::test]
    async fn test_database_initialization() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("test.db");
        
        let db = Database::new(&db_path).await.unwrap();
        
        // Verify tables exist
        let conn = db.conn.lock().await;
        let count: i32 = conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table'",
            [],
            |row| row.get(0),
        ).unwrap();
        
        assert!(count >= 4); // trades, daily_stats, blacklist, logs
    }
    
    #[tokio::test]
    async fn test_blacklist() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("test.db");
        
        let db = Database::new(&db_path).await.unwrap();
        
        db.add_to_blacklist("bad_creator", "creator", "Known scammer")
            .await
            .unwrap();
        
        assert!(db.is_blacklisted("bad_creator").await.unwrap());
        assert!(!db.is_blacklisted("good_creator").await.unwrap());
    }
}
