//! Integration test: renders a short sample video end to end using only FFmpeg.
//!
//! Requires `ffmpeg` on PATH. Ignored by default; run with
//! `cargo test --test render_sample -- --ignored`.

use std::path::PathBuf;
use ytgen_render::{FfmpegRenderer, MockTts, Renderer};
use ytgen_scene::{map_script_to_timeline, Script, ScenePlan};

fn ffmpeg_available() -> bool {
    std::process::Command::new("ffmpeg")
        .arg("-version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn sample_script() -> Script {
    Script {
        title: "Sample".into(),
        voice: None,
        scenes: vec![
            ScenePlan {
                kind: "title_card".into(),
                content: "Hello, world".into(),
                duration_sec: 3.0,
                metadata: serde_json::json!({"subtext": "An end-to-end test"}),
            },
            ScenePlan {
                kind: "narration".into(),
                content: "This is a short generated narration for testing.".into(),
                duration_sec: 4.0,
                metadata: serde_json::json!({}),
            },
            ScenePlan {
                kind: "title_card".into(),
                content: "Done".into(),
                duration_sec: 3.0,
                metadata: serde_json::json!({}),
            },
        ],
        metadata: serde_json::json!({}),
    }
}

#[test]
#[ignore]
fn renders_short_sample_video() {
    if !ffmpeg_available() {
        eprintln!("ffmpeg not found on PATH; skipping render integration test");
        return;
    }

    let script = sample_script();
    let timeline = map_script_to_timeline(&script).expect("timeline mapping");
    assert!(timeline.total_duration_sec > 0.0);
    assert_eq!(timeline.scenes.len(), 3);

    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("render_sample_output.mp4");
    let _ = std::fs::create_dir_all(out.parent().unwrap());

    let renderer = FfmpegRenderer::new(PathBuf::from("ffmpeg"));
    let tts = MockTts;

    // Pre-synthesize narration WAVs so the renderer has audio segments.
    // (The renderer itself calls TtsBackend internally; here we just exercise
    // the full render path.)
    let work = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("render_sample_work");
    let _ = std::fs::create_dir_all(&work);

    renderer
        .render(&timeline, &out)
        .expect("render should succeed with ffmpeg");

    assert!(out.exists(), "output MP4 should exist");
    let metadata = std::fs::metadata(&out).expect("metadata readable");
    assert!(metadata.len() > 1000, "output MP4 should be non-trivial");

    // Probe duration via ffprobe if available.
    if std::process::Command::new("ffprobe")
        .arg("-version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
    {
        let probe = std::process::Command::new("ffprobe")
            .arg("-v")
            .arg("error")
            .arg("-show_entries")
            .arg("format=duration")
            .arg("-of")
            .arg("default=noprint_wrappers=1:nokey=1")
            .arg(&out)
            .output()
            .expect("ffprobe ran");
        let dur: f64 = String::from_utf8_lossy(&probe.stdout)
            .trim()
            .parse()
            .unwrap_or(0.0);
        assert!(dur > 0.0, "ffprobe should report a positive duration, got {dur}");
    }

    let _ = tts;
    let _ = work;
}
