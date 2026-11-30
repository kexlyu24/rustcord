//! Manual check that extraction still works.
//!   extract <youtube-url>          video info + best audio URL
//!   extract search <words...>      top 5 results
//!   extract playlist <url>         count + first 5

use extractor::{Extractor, VideoInfo};
use std::process::ExitCode;

fn line(v: &VideoInfo) -> String {
    let d = v.duration_secs.unwrap_or(0);
    format!("{}  {:>2}:{:02}  {}", v.id, d / 60, d % 60, v.title)
}

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let ex = Extractor::new();
    let result = match args.first().map(String::as_str) {
        None => {
            Err("usage: extract <youtube-url> | search <words...> | playlist <url>".to_string())
        }
        Some("search") => ex
            .search(&args[1..].join(" "), 5)
            .await
            .map(|r| r.iter().map(line).collect::<Vec<_>>().join("\n"))
            .map_err(|e| e.to_string()),
        Some("playlist") => match args.get(1) {
            None => Err("usage: extract playlist <url>".into()),
            Some(url) => ex.playlist(url).await.map_err(|e| e.to_string()).map(|r| {
                let first: Vec<_> = r.iter().take(5).map(line).collect();
                format!("{} videos\n{}", r.len(), first.join("\n"))
            }),
        },
        Some(url) => ex
            .video(url)
            .await
            .map_err(|e| e.to_string())
            .and_then(|v| {
                let a = v.best_audio().ok_or("no audio format")?;
                Ok(format!(
                    "{}\nchannel: {}\naudio:   {} {} {} kbps\nurl:     {}",
                    line(&v),
                    v.channel,
                    a.mime,
                    a.codec,
                    a.bitrate.unwrap_or(0) / 1000,
                    a.url
                ))
            }),
    };
    match result {
        Ok(out) => {
            println!("{out}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
