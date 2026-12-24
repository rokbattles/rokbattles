use std::sync::Arc;

use rokbattles_mail_reconstructor::MailReconstructor;

use crate::{error::ApiError, storage::Storage};

/// Shared application state for request handlers.
#[derive(Clone)]
pub struct AppState {
    pub relay_token: String,
    pub read_timeout: Option<std::time::Duration>,
    pub storage: Storage,
    pub mail_reconstructor: Arc<MailReconstructor>,
}

impl AppState {
    // Never cancel a Mongo operation to enforce a slow-body deadline.
    pub async fn read<T>(
        &self,
        input: impl Future<Output = Result<T, ApiError>>,
    ) -> Result<T, ApiError> {
        match self.read_timeout {
            Some(limit) => {
                tokio::time::timeout(limit, input).await.map_err(|_elapsed| ApiError::Timeout)?
            }
            None => input.await,
        }
    }
}
