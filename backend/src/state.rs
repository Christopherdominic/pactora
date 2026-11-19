use sqlx::PgPool;

/// Shared application state, cloned cheaply into every handler.
///
/// Note what is *not* here: no signing keys, no wallet secrets. The backend
/// never signs Stellar transactions on behalf of users.
#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
}

impl AppState {
    pub fn new(db: PgPool) -> Self {
        Self { db }
    }
}
