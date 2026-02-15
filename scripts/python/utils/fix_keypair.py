# Read trader.rs
with open("src/trader.rs", "r") as f:
    content = f.read()

# Fix: Move jito_manager creation BEFORE Ok(Self) and use keypair.insecure_clone() first
old_code = '''        Ok(Self {
            config,
            rpc_client,
            database: Arc::clone(&database),
            keypair: Arc::new(keypair),
            positions: Arc::new(RwLock::new(Vec::new())),
            daily_stats: Arc::new(RwLock::new(daily_stats)),
            cached_blockhash: Arc::new(RwLock::new((initial_blockhash, std::time::Instant::now()))),
            creator_cache: Arc::new(RwLock::new(HashMap::new())),
            in_flight_purchases: Arc::new(RwLock::new(HashSet::new())),
            cached_balance: Arc::new(RwLock::new(0.0)),
            last_balance_check: Arc::new(RwLock::new(chrono::Utc::now())),
            jito_manager: {
                let use_jito = std::env::var("USE_JITO_BUNDLES")
                    .map(|v| v.to_lowercase() == "true")
                    .unwrap_or(false);
                if use_jito {
                    let tip = std::env::var("JITO_TIP_LAMPORTS")
                        .ok()
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(100_000u64);
                    info!("🚀 Jito Bundles ENABLED with {} lamports tip", tip);
                    Some(Arc::new(JitoBundleManager::new(Arc::clone(&Arc::new(keypair.insecure_clone()))).with_tip_lamports(tip)))
                } else {
                    info!("📡 Using standard RPC (Jito disabled)");
                    None
                }
            },
            use_jito: std::env::var("USE_JITO_BUNDLES")
                .map(|v| v.to_lowercase() == "true")
                .unwrap_or(false),
        })
    }'''

new_code = '''        // Initialize Jito Bundle Manager BEFORE moving keypair
        let use_jito = std::env::var("USE_JITO_BUNDLES")
            .map(|v| v.to_lowercase() == "true")
            .unwrap_or(false);
        
        let jito_manager = if use_jito {
            let tip = std::env::var("JITO_TIP_LAMPORTS")
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(100_000u64);
            info!("🚀 Jito Bundles ENABLED with {} lamports tip", tip);
            // Clone keypair BEFORE wrapping in Arc
            Some(Arc::new(JitoBundleManager::new(Arc::new(keypair.insecure_clone())).with_tip_lamports(tip)))
        } else {
            info!("📡 Using standard RPC (Jito disabled)");
            None
        };
        
        Ok(Self {
            config,
            rpc_client,
            database: Arc::clone(&database),
            keypair: Arc::new(keypair),
            positions: Arc::new(RwLock::new(Vec::new())),
            daily_stats: Arc::new(RwLock::new(daily_stats)),
            cached_blockhash: Arc::new(RwLock::new((initial_blockhash, std::time::Instant::now()))),
            creator_cache: Arc::new(RwLock::new(HashMap::new())),
            in_flight_purchases: Arc::new(RwLock::new(HashSet::new())),
            cached_balance: Arc::new(RwLock::new(0.0)),
            last_balance_check: Arc::new(RwLock::new(chrono::Utc::now())),
            jito_manager,
            use_jito,
        })
    }'''

if old_code in content:
    content = content.replace(old_code, new_code)
    print("Fixed keypair borrow issue!")
else:
    print("ERROR: Could not find the code to replace!")
    print("Searching for similar patterns...")
    if "keypair.insecure_clone()" in content:
        print("Found insecure_clone - code was already patched but differently")

# Write back
with open("src/trader.rs", "w") as f:
    f.write(content)

print("Done!")
