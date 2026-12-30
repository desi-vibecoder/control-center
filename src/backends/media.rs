use super::{run_cmd, run_cmd_stdout};
use crate::state::MediaInfo;

pub fn get_media_info() -> Option<MediaInfo> {
    let status = run_cmd_stdout("playerctl", &["status"])?;
    let playing = status.eq_ignore_ascii_case("playing");
    let raw = run_cmd_stdout(
        "playerctl",
        &[
            "metadata",
            "--format",
            "{{title}}\t{{artist}}\t{{album}}\t{{mpris:length}}\t{{position}}\t{{mpris:artUrl}}",
        ],
    )?;
    let mut parts = raw.split('\t');
    let title = parts.next().unwrap_or("").trim().to_string();
    let artist = parts.next().unwrap_or("").trim().to_string();
    let album = parts.next().unwrap_or("").trim().to_string();
    let len_us = parts.next().unwrap_or("0").trim().parse::<f32>().unwrap_or(0.0);
    let pos_us = parts.next().unwrap_or("0").trim().parse::<f32>().unwrap_or(0.0);
    let art_url = parts.next().unwrap_or("").trim();
    let art_path = art_url
        .strip_prefix("file://")
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty());

    Some(MediaInfo {
        title: if title.is_empty() {
            "Not Playing".into()
        } else {
            title
        },
        artist: if artist.is_empty() {
            "Music".into()
        } else {
            artist
        },
        album,
        playing,
        position_secs: (pos_us / 1_000_000.0).max(0.0),
        duration_secs: (len_us / 1_000_000.0).max(0.0),
        has_player: true,
        art_path,
        output_name: "Audio Output".into(),
    })
}

pub fn play_pause() {
    let _ = run_cmd("playerctl", &["play-pause"]);
}

pub fn next() {
    let _ = run_cmd("playerctl", &["next"]);
}

pub fn previous() {
    let _ = run_cmd("playerctl", &["previous"]);
}

pub fn seek(position_secs: f32) {
    let s = format!("{:.1}", position_secs.max(0.0));
    let _ = run_cmd("playerctl", &["position", &s]);
}
