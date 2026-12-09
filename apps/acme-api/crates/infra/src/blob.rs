//! Blob storage for the API and job worker, built from `[services.s3]`.

use std::sync::Arc;

use underlay_aws::AwsConfig;
use underlay_blob::{BlobAdapter, NoopAdapter, S3Adapter, S3Config};

use crate::config::AppConfig;

/// Error type for blob storage initialization.
#[derive(Debug, thiserror::Error)]
pub enum BlobInitError {
    #[error(transparent)]
    Section(#[from] underlay_config::SectionError),
    #[error("S3 media bucket {bucket} is not usable: {detail}")]
    Unusable { bucket: String, detail: String },
}

/// Build the media store.
///
/// No bucket means a `NoopAdapter` that discards uploads. The loader refuses
/// that in a deployed environment unless `services.s3.allow_noop` is set. A
/// configured bucket that cannot be reached is fatal when deployed and a
/// warning in local-dev.
pub async fn create_blob_adapter(
    config: &AppConfig,
) -> Result<Arc<dyn BlobAdapter>, BlobInitError> {
    let section = &config.shared.services.s3;
    if section.bucket.is_none() {
        tracing::warn!("no services.s3.bucket: media uploads are discarded (NoopAdapter)");
        return Ok(Arc::new(NoopAdapter::new()));
    }

    let s3 = S3Config::from_section(section)?;
    let bucket = s3.bucket().to_owned();
    // `from_aws_config` rather than `S3Adapter::new`, so credentials from
    // config reach the client.
    let sdk = AwsConfig::from_section(section).load().await;
    let adapter = S3Adapter::from_aws_config(&sdk, s3);
    if let Err(err) = adapter.ensure_bucket_ready().await {
        if config.env.is_deployed() {
            return Err(BlobInitError::Unusable {
                bucket,
                detail: err.to_string(),
            });
        }
        tracing::warn!(%bucket, %err, "failed to reconcile media bucket");
    } else {
        tracing::info!(%bucket, "S3 blob adapter initialised");
    }
    Ok(Arc::new(adapter))
}
