//! Entry point for the Acme background job worker.

use std::sync::Arc;
use std::time::Duration;

use acme_db::{create_pool, run_migrations, DbConfig};
use acme_infra::{
    create_blob_adapter, init_tracing, load_config, log_effective_config, JOBS_SERVICES,
};
use acme_jobs::{
    scheduled_task_definitions, JobRepository, JobRunner, JobRunnerConfig, PgJobNotifier,
    PostgresJobRunnerExt, ScheduledTaskRepository, Scheduler,
};
use tracing::{error, info};
use underlay_storage::media::renditions::RenditionConfig;

#[tokio::main]
async fn main() {
    // Load config first. It reports every problem at once and the worker never
    // runs on a config that failed validation.
    let app_config = match load_config(JOBS_SERVICES) {
        Ok(config) => config,
        Err(err) => {
            eprintln!("failed to load configuration; job worker exiting: {err}");
            std::process::exit(1);
        }
    };
    init_tracing(&app_config);
    log_effective_config(&app_config);

    let db_config = match DbConfig::from_section(&app_config.shared.services.postgres) {
        Ok(config) => config,
        Err(err) => {
            error!(%err, "job worker cannot start");
            std::process::exit(1);
        }
    };

    let pool = match create_pool(&db_config).await {
        Ok(pool) => pool,
        Err(err) => {
            error!(%err, "failed to connect to database; job worker exiting");
            return;
        }
    };

    if let Err(err) = run_migrations(&pool).await {
        error!(%err, "failed to run DB migrations; job worker exiting");
        return;
    }

    info!("starting acme job worker");

    // Blob storage for media processing, shared with the API binary.
    let blob_adapter = match create_blob_adapter(&app_config).await {
        Ok(adapter) => adapter,
        Err(err) => {
            error!(%err, "failed to initialise blob storage; job worker exiting");
            std::process::exit(1);
        }
    };

    // Rendition config for generated media derivatives.
    let rendition_config = RenditionConfig::default().thumbnail_size(300);

    // Create registry with all job handlers
    let registry = acme_jobs::create_registry_with_media(
        Arc::new(pool.clone()),
        Some(blob_adapter),
        rendition_config,
    );

    // Create scheduler and job runner.
    let job_repo = JobRepository::new(pool.clone());
    let runner = JobRunner::new(job_repo, registry)
        .with_config(JobRunnerConfig::default().with_poll_interval(Duration::from_secs(30)));

    let scheduler_job_repo = JobRepository::new(pool.clone());
    let task_repo = ScheduledTaskRepository::new(pool.clone());
    let scheduler = Scheduler::new(scheduler_job_repo, task_repo);

    // Register scheduled task definitions on startup.
    // This upserts task definitions and disables any stale tasks.
    let task_definitions = scheduled_task_definitions();
    if let Err(err) = scheduler.register_tasks(&task_definitions).await {
        error!(%err, "failed to register scheduled tasks");
        return;
    }
    info!(count = task_definitions.len(), "registered scheduled tasks");

    let mut notifier = match PgJobNotifier::connect(&pool).await {
        Ok(n) => n,
        Err(err) => {
            error!(%err, "failed to create job notifier; job worker exiting");
            return;
        }
    };

    tokio::select! {
        result = runner.run_with_notifier(&mut notifier) => {
            if let Err(err) = result {
                error!(%err, "job runner failed");
            }
        }
        _ = run_scheduler(scheduler) => {
            info!("scheduler stopped");
        }
        _ = shutdown_signal() => {
            info!("shutdown signal received");
        }
    }

    info!("job worker shutting down");
}

async fn run_scheduler(scheduler: Scheduler) {
    loop {
        if let Err(err) = scheduler.tick().await {
            error!(%err, "scheduler tick failed");
        }
        tokio::time::sleep(Duration::from_secs(60)).await;
    }
}

async fn shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c()
            .await
            .expect("failed to install Ctrl+C handler");
    };

    #[cfg(unix)]
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("failed to install SIGTERM handler")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {}
        _ = terminate => {}
    }
}
