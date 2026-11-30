//! Real network tests. Run manually: `cargo test -p extractor -- --ignored`

use extractor::Extractor;

#[tokio::test]
#[ignore]
async fn youtube_video_has_downloadable_audio() {
    let ex = Extractor::new();
    let v = ex.video("https://youtu.be/dQw4w9WgXcQ?si=x").await.unwrap();
    let audio = v.best_audio().unwrap();
    let resp = reqwest::Client::new()
        .get(&audio.url)
        .header("Range", "bytes=0-1023")
        .send()
        .await
        .unwrap();
    assert!(
        matches!(resp.status().as_u16(), 200 | 206),
        "{}",
        resp.status()
    );
}

#[tokio::test]
#[ignore]
async fn youtube_video_falls_back_for_bot_checked_video() {
    // visionos currently bot-checks this one; ios_producer should serve it
    let v = Extractor::new().video("kJQP7kiw5Fk").await.unwrap();
    assert!(v.best_audio().is_some());
}

#[tokio::test]
#[ignore]
async fn youtube_search_finds_videos() {
    let r = Extractor::new()
        .search("bernadya untungnya", 5)
        .await
        .unwrap();
    assert!(!r.is_empty() && r.len() <= 5);
    assert!(r.iter().all(|v| v.duration_secs.is_some()));
}

#[tokio::test]
#[ignore]
async fn youtube_playlist_reads_all_pages() {
    let url = "https://www.youtube.com/playlist?list=PLFgquLnL59alCl_2TQvOiD5Vgm1hCaGSI";
    let r = Extractor::new().playlist(url).await.unwrap();
    assert!(r.len() > 100, "got {}", r.len());
}
