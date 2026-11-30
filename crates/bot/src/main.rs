mod audio;
mod commands;
mod config;
mod db;
mod listen;
mod lyrics;
mod period;
mod player;
mod queue;
mod search;
mod spotify;
mod ui;
mod votes;

use commands::Error;
use player::Bot;
use poise::serenity_prelude as serenity;
use songbird::SerenityInit;
use std::sync::Arc;
use std::time::Duration;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt::init();
    if let Err(e) = run().await {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), Error> {
    let cfg = config::Config::from_env()?;
    let db = db::open(&cfg.database_path)
        .await
        .map_err(|e| format!("database {} tidak bisa dibuka: {e}", cfg.database_path))?;
    let http = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(60))
        .build()?;
    let songbird = songbird::Songbird::serenity();
    let token = cfg.discord_token.clone();
    let voice = songbird.clone();

    let framework = poise::Framework::builder()
        .options(poise::FrameworkOptions {
            commands: commands::all(),
            on_error: |e| Box::pin(commands::on_error(e)),
            event_handler: |fw, ev| Box::pin(on_event(fw, ev)),
            ..Default::default()
        })
        .setup(move |ctx, ready, fw| {
            Box::pin(async move {
                let guild = serenity::GuildId::new(cfg.guild_id);
                poise::builtins::register_in_guild(&ctx.http, &fw.options().commands, guild)
                    .await?;
                let spotify = cfg
                    .spotify
                    .clone()
                    .map(|(id, secret)| spotify::Client::new(http.clone(), id, secret));
                let bot = Arc::new(Bot {
                    cfg,
                    guild,
                    db,
                    ex: extractor::Extractor::new(),
                    http,
                    spotify,
                    songbird: voice,
                    discord: ctx.http.clone(),
                    cache: ctx.cache.clone(),
                    me: ready.user.id,
                    player: Default::default(),
                    advance_lock: Default::default(),
                });
                player::spawn_idle_watch(bot.clone());
                tracing::info!("logged in as {}", ready.user.name);
                Ok(bot)
            })
        })
        .build();

    let intents = serenity::GatewayIntents::GUILDS | serenity::GatewayIntents::GUILD_VOICE_STATES;
    let mut client = serenity::ClientBuilder::new(token, intents)
        .framework(framework)
        .register_songbird_with(songbird)
        .await?;
    client.start().await?;
    Ok(())
}

async fn on_event(
    fw: poise::FrameworkContext<'_, Arc<Bot>, Error>,
    event: &serenity::FullEvent,
) -> Result<(), Error> {
    let bot = fw.user_data;
    match event {
        serenity::FullEvent::VoiceStateUpdate { new, .. } => player::on_voice_state(bot, new).await,
        serenity::FullEvent::InteractionCreate { interaction } => {
            if let Some(mci) = interaction.as_message_component() {
                commands::on_button(fw.serenity_context, bot, mci).await?;
            }
        }
        _ => {}
    }
    Ok(())
}
