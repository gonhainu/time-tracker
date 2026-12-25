//! The database connection.

use toasty::Db;
use topcoat::context::{Cx, context};

/// Opens the PostgreSQL database named by the `DATABASE_URL` environment variable, with
/// every model in the application.
///
/// The tables come from migrations. After changing a model, generate a migration with
/// `cargo run -- toasty migration generate` and apply it with
/// `cargo run -- toasty migration apply`.
///
/// # Panics
///
/// Panics if `DATABASE_URL` is not set.
pub async fn connect() -> toasty::Result<Db> {
    let url = std::env::var("DATABASE_URL")
        .expect("DATABASE_URL must be set; copy .env.example to .env and run through mise");

    Db::builder()
        .models(toasty::models!(crate::*))
        .connect(&url)
        .await
}

/// Clones the database handle stored in the context. The clone uses the same
/// connection pool, so it is cheap to create.
pub fn db(cx: &Cx) -> Db {
    context::<Db>(cx).clone()
}
