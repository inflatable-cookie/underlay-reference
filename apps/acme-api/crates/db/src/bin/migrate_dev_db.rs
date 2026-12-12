use tracing::{error, info};

use acme_db::{dev_database_url, reset_dev_schemas, run_dev_seeds, run_migrations, DbPool};

enum Mode {
    Schema,
    Overlay,
    Reset,
}

fn parse_mode() -> Mode {
    match std::env::args().nth(1).as_deref() {
        Some("schema") => Mode::Schema,
        Some("overlay") => Mode::Overlay,
        Some("reset") => Mode::Reset,
        Some(other) => {
            eprintln!("Usage: migrate_dev_db schema|overlay|reset (got {other})");
            std::process::exit(2);
        }
        None => {
            eprintln!("Usage: migrate_dev_db schema|overlay|reset");
            std::process::exit(2);
        }
    }
}

fn fail(err: impl std::fmt::Display, context: &str) -> ! {
    error!("{context}: {err}");
    eprintln!("{context}: {err}");
    std::process::exit(1);
}

#[tokio::main]
async fn main() {
    let mode = parse_mode();
    let database_url = match dev_database_url() {
        Ok(url) => url,
        Err(err) => fail(err, "failed to resolve the database URL"),
    };
    let pool = match underlay_devtools::connect(&database_url).await {
        Ok(pool) => pool,
        Err(err) => fail(err, "failed to connect to the database"),
    };
    match mode {
        Mode::Schema => apply_schema(&pool).await,
        Mode::Overlay => apply_overlay(&pool).await,
        Mode::Reset => {
            if let Err(err) = reset_dev_schemas(&pool).await {
                fail(err, "failed to reset schemas");
            }
            println!("Dev database schema dropped.");
            apply_schema(&pool).await;
            apply_overlay(&pool).await;
        }
    }
}

async fn apply_schema(pool: &DbPool) {
    if let Err(err) = run_migrations(pool).await {
        fail(err, "failed to run DB migrations");
    }
    info!("dev database schema migrations complete");
    println!("Dev database schema migrations complete.");
}

async fn apply_overlay(pool: &DbPool) {
    if let Err(err) = run_dev_seeds(pool).await {
        fail(err, "failed to run dev seeds");
    }
    info!("dev overlay complete");
    println!("Dev overlay complete.");
}
