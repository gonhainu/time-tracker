mod app;
mod components;
mod db;
mod features;
mod telemetry;

#[tokio::main]
async fn main() {
    // `cargo run -- toasty migration <command>` manages the database schema.
    let mut args = std::env::args().skip(1).peekable();
    let migrating = args.peek().is_some_and(|arg| arg == "toasty");

    // The migration commands report their own progress, which log lines would break up.
    if !migrating {
        telemetry::init();
    }

    let db = db::connect().await.unwrap();

    if migrating {
        if let Err(error) = toasty_cli::ToastyCli::new(db).parse_from(args).await {
            eprintln!("{error:#}");
            std::process::exit(1);
        }
        return;
    }

    topcoat::start(app::router().with(db).build())
        .await
        .unwrap();
}
