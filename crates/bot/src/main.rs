#![allow(dead_code)] // pieces are wired into the Discord client in Task 4; remove then
mod audio;
mod config;
mod listen;
mod lyrics;
mod period;
mod queue;
mod search;
mod votes;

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
