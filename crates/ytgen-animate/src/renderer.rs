//! FFmpeg renderer for character animations.
//!
//! Takes an `AnimationLibrary` + `SceneAnimation` and renders a video with
//! animated characters composited over a background using FFmpeg filter_complex.

use crate::{AnimationLibrary, AnimateError, SceneAnimation, build_animation_filter};
use std::path::{Path};
use std::process::Command;

/// Render a scene animation to an MP4 video file.
///
/// Characters are composited over a solid-color or gradient background.
/// Each character animation is a sprite sheet played frame-by-frame with
/// Render a scene animation to an MP4 video file.
///
/// Characters are composited over a solid-color or gradient background.
/// Each character animation is a sprite sheet played frame-by-frame with
/// transform keyframes interpolated per output frame.
pub fn render_animation(
    library: &AnimationLibrary,
    scene: &SceneAnimation,
    ffmpeg_bin: &Path,
    output: &Path,
    background_color: Option<&str>,
) -> Result<(), AnimateError> {
    let ffmpeg = ffmpeg_bin.to_str().ok_or_else(|| {
        AnimateError::InvalidSprite("FFmpeg binary path is not valid UTF-8".into())
    })?;

    let bg_color = background_color.unwrap_or("0x071a2e");

    // Build the filter_complex string.
    let filter = super::build_animation_filter(library, scene)?;

    // Build FFmpeg arguments:
    //   1. Background: color source (or gradient)
    //   2. Each character sprite sheet as an input
    //   3. filter_complex to composite everything
    let mut args: Vec<String> = Vec::new();
    args.push("-y".to_string());
    args.push("-hide_banner".to_string());
    args.push("-loglevel".to_string());
    args.push("error".to_string());

    // Background input (lavfi color source)
    let bg_duration = scene
        .actions
        .iter()
        .map(|a| a.end)
        .fold(0.0f64, f64::max);
    args.push("-f".to_string());
    args.push("lavfi".to_string());
    args.push("-i".to_string());
    args.push(format!(
        "color=c={}:s={}x{}:r={}:d={}",
        bg_color, scene.width, scene.height, scene.fps, bg_duration
    ));

    // Character sprite inputs
    for action in &scene.actions {
        let character = library.character(&action.character_id)?;
        let sprite = library.sprite(&character.sprite_id)?;
        args.push("-i".to_string());
        args.push(sprite.file.to_string_lossy().to_string());
    }

    args.push("-filter_complex".to_string());
    args.push(filter);
    args.push("-map".to_string());
    args.push("[final]".to_string());
    args.push("-c:v".to_string());
    args.push("libx264".to_string());
    args.push("-preset".to_string());
    args.push("veryfast".to_string());
    args.push("-crf".to_string());
    args.push("20".to_string());
    args.push("-pix_fmt".to_string());
    args.push("yuv420p".to_string());
    args.push("-r".to_string());
    args.push(scene.fps.to_string());
    args.push("-movflags".to_string());
    args.push("+faststart".to_string());
    args.push(output.to_string_lossy().to_string());

    let status = Command::new(ffmpeg)
        .args(&args)
        .status()
        .map_err(|e| AnimateError::Io(e.into()))?;

    if !status.success() {
        return Err(AnimateError::InvalidSprite(format!(
            "FFmpeg animation render failed (exit {:?})",
            status.code()
        )));
    }

    Ok(())
}

/// Render a scene animation to a WAV-silent video (no audio) suitable for
/// later muxing with narration in the main render pipeline.
pub fn render_animation_silent(
    library: &AnimationLibrary,
    scene: &SceneAnimation,
    ffmpeg_bin: &Path,
    output: &Path,
) -> Result<(), AnimateError> {
    render_animation(library, scene, ffmpeg_bin, output, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn test_lib() -> AnimationLibrary {
        let mut lib = AnimationLibrary::new();
        lib.add_sprite(crate::SpriteSheet {
            id: "hero".into(),
            file: PathBuf::from("tests/fixtures/hero.png"),
            frame_w: 100,
            frame_h: 100,
            columns: 4,
            rows: 2,
            frame_count: Some(8),
            frame_duration: None,
        });
        lib.add_animation(crate::Animation {
            id: "walk".into(),
            sprite_id: "hero".into(),
            start_frame: 0,
            end_frame: 7,
            fps: 10.0,
            loop_: true,
        });
        lib.add_character(crate::Character {
            id: "hero1".into(),
            name: "Hero".into(),
            sprite_id: "hero".into(),
            default_animation: Some("walk".into()),
        });
        lib
    }

    #[test]
    fn render_builds_filter_without_ffmpeg() {
        // Just verify the filter string builds; actual FFmpeg may not be available.
        let lib = test_lib();
        let scene = crate::SceneAnimation {
            scene_id: "test".into(),
            actions: vec![crate::CharacterAction {
                character_id: "hero1".into(),
                animation_id: "walk".into(),
                start: 0.0,
                end: 1.0,
                transform: None,
                offset_x: 0.0,
                offset_y: 0.0,
            }],
            width: 1280,
            height: 720,
            fps: 30.0,
        };
        let filter = build_animation_filter(&lib, &scene).unwrap();
        assert!(filter.contains("[final]"));
        assert!(filter.contains("overlay"));
    }
}
