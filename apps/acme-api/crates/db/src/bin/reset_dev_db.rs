#[tokio::main]
async fn main() {
    if let Err(err) = reset().await {
        eprintln!("Failed to reset schemas: {err}");
        std::process::exit(1);
    }

    println!("Dev database schema dropped. Replay with `effigy acme-api/migration:reset`.");
}

async fn reset() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let pool = underlay_devtools::connect(&acme_db::dev_database_url()?).await?;
    underlay_devtools::reset_schemas(&pool, acme_db::DEV_RESET_SCHEMAS, true, true).await?;
    Ok(())
}
