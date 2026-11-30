mod config;

fn main() {
    tracing_subscriber::fmt::init();
    match config::Config::from_env() {
        Ok(cfg) => tracing::info!(?cfg, "config ok"),
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(1);
        }
    }
}
