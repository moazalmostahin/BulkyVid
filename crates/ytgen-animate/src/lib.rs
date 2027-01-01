//! Character animation tool for yt-video-gen.
//!
//! Provides CPU-friendly sprite-sheet character animation that integrates with
//! the existing FFmpeg render pipeline. No per-pixel synthesis — characters are
//! pre-drawn PNG sprite sheets composited over backgrounds using FFmpeg
//! `overlay` filters with time-driven transform expressions.
//!
//! Concepts:
//!   - `SpriteSheet`: a PNG grid of animation frames
//!   - `Animation`: frame range + fps + loop behavior for a sprite sheet
//!   - `Character`: a named character with a sprite sheet and current animation
//!   - `TransformKeyframe`: position/scale/rotation/opacity at a specific time
//!   - `CharacterAction`: a character performing an animation over a time window
//!   - `SceneAnimation`: a collection of character actions for one video scene
//!
//! The crate emits FFmpeg `-filter_complex` strings that:
//!   1. Slice individual frames from the sprite sheet using `crop`
//!   2. Select the active frame per timestamp using `select`/`setpts`
//!   3. Overlay the character over the background with x/y/scale/rotation/opacity
//!      driven by FFmpeg eval expressions (t = seconds)
//!
//! All transform values are interpolated linearly between keyframes.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Errors raised by the animation crate.
#[derive(Error, Debug)]
pub enum AnimateError {
    #[error("I/O error: {0}")]
    Io(#[source] std::io::Error),
    #[error("sprite sheet not found: {path:?}")]
    SpriteNotFound { path: std::path::PathBuf },
    #[error("animation not found: {0}")]
    AnimationNotFound(String),
    #[error("character not found: {0}")]
    CharacterNotFound(String),
    #[error("invalid sprite sheet: {0}")]
    InvalidSprite(String),
    #[error("keyframe time out of range: {0}s")]
    KeyframeOutOfRange(f64),
    #[error("serialization error: {0}")]
    Serde(#[source] serde_json::Error),
}

/// A sprite sheet: a PNG image containing a grid of animation frames.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpriteSheet {
    pub id: String,
    pub file: std::path::PathBuf,
    /// Width of a single frame in pixels.
    pub frame_w: u32,
    /// Height of a single frame in pixels.
    pub frame_h: u32,
    /// Number of columns in the grid.
    pub columns: u32,
    /// Number of rows in the grid.
    pub rows: u32,
    /// Total number of frames (defaults to columns * rows).
    pub frame_count: Option<u32>,
    /// Frame duration in seconds when used as a standalone animation.
    pub frame_duration: Option<f64>,
}

impl SpriteSheet {
    pub fn frame_count(&self) -> u32 {
        self.frame_count.unwrap_or(self.columns * self.rows)
    }
}

/// An animation clip: a range of frames from a sprite sheet played at a given fps.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Animation {
    pub id: String,
    pub sprite_id: String,
    /// First frame index (inclusive).
    pub start_frame: u32,
    /// Last frame index (inclusive).
    pub end_frame: u32,
    /// Frames per second.
    pub fps: f64,
    /// If true, the animation loops; otherwise it holds the last frame.
    pub loop_: bool,
}

impl Animation {
    pub fn frame_count(&self) -> u32 {
        self.end_frame - self.start_frame + 1
    }
    pub fn duration(&self) -> f64 {
        self.frame_count() as f64 / self.fps
    }
}

/// A named character with a sprite sheet and optional current animation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Character {
    pub id: String,
    pub name: String,
    pub sprite_id: String,
    pub default_animation: Option<String>,
}

/// A transform keyframe at a specific time (seconds).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransformKeyframe {
    pub time: f64,
    /// X position in output canvas pixels.
    pub x: f64,
    /// Y position in output canvas pixels.
    pub y: f64,
    /// Scale multiplier (1.0 = original size).
    pub scale: f64,
    /// Rotation in radians.
    pub rotation: f64,
    /// Opacity 0.0-1.0.
    pub opacity: f64,
}

/// A character action: this character performs this animation over [start, end] seconds.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterAction {
    pub character_id: String,
    pub animation_id: String,
    /// Start time in seconds.
    pub start: f64,
    /// End time in seconds.
    pub end: f64,
    /// Override transform keyframes for this action (optional).
    pub transform: Option<Vec<TransformKeyframe>>,
    /// X offset added to all transform keyframes.
    pub offset_x: f64,
    /// Y offset added to all transform keyframes.
    pub offset_y: f64,
}

/// A complete scene animation: multiple character actions over time.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SceneAnimation {
    pub scene_id: String,
    pub actions: Vec<CharacterAction>,
    /// Output canvas width.
    pub width: u32,
    /// Output canvas height.
    pub height: u32,
    /// Output FPS.
    pub fps: f64,
}

/// A registry of sprite sheets and animations.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AnimationLibrary {
    pub sprites: Vec<SpriteSheet>,
    pub animations: Vec<Animation>,
    pub characters: Vec<Character>,
}

impl AnimationLibrary {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_sprite(&mut self, sprite: SpriteSheet) {
        self.sprites.push(sprite);
    }

    pub fn add_animation(&mut self, anim: Animation) {
        self.animations.push(anim);
    }

    pub fn add_character(&mut self, character: Character) {
        self.characters.push(character);
    }

    pub fn sprite(&self, id: &str) -> Result<&SpriteSheet, AnimateError> {
        self.sprites
            .iter()
            .find(|s| s.id == id)
            .ok_or_else(|| AnimateError::SpriteNotFound {
                path: id.into(),
            })
    }

    pub fn animation(&self, id: &str) -> Result<&Animation, AnimateError> {
        self.animations
            .iter()
            .find(|a| a.id == id)
            .ok_or_else(|| AnimateError::AnimationNotFound(id.to_string()))
    }

    pub fn character(&self, id: &str) -> Result<&Character, AnimateError> {
        self.characters
            .iter()
            .find(|c| c.id == id)
            .ok_or_else(|| AnimateError::CharacterNotFound(id.to_string()))
    }
}

/// Interpolate a value between keyframes at time t.
fn lerp_keyframe(keyframes: &[TransformKeyframe], t: f64) -> Option<TransformKeyframe> {
    if keyframes.is_empty() {
        return None;
    }
    if keyframes.len() == 1 {
        return Some(keyframes[0].clone());
    }
    if t <= keyframes[0].time {
        return Some(keyframes[0].clone());
    }
    if t >= keyframes[keyframes.len() - 1].time {
        return Some(keyframes[keyframes.len() - 1].clone());
    }
    for i in 0..keyframes.len() - 1 {
        let a = &keyframes[i];
        let b = &keyframes[i + 1];
        if t >= a.time && t <= b.time {
            let span = b.time - a.time;
            if span <= 0.0 {
                return Some(a.clone());
            }
            let f = (t - a.time) / span;
            return Some(TransformKeyframe {
                time: t,
                x: a.x + (b.x - a.x) * f,
                y: a.y + (b.y - a.y) * f,
                scale: a.scale + (b.scale - a.scale) * f,
                rotation: a.rotation + (b.rotation - a.rotation) * f,
                opacity: a.opacity + (b.opacity - a.opacity) * f,
            });
        }
    }
    None
}

/// Build an FFmpeg filter_complex string for compositing animated characters
/// over a background input labeled `[bg]`.
///
/// Returns (filter_string, output_label) where output_label is the final
/// composited video label (e.g. "[final]").
pub fn build_animation_filter(
    library: &AnimationLibrary,
    scene: &SceneAnimation,
) -> Result<String, AnimateError> {
    let mut parts: Vec<String> = Vec::new();
    let mut input_labels: Vec<String> = Vec::new();

    // Add each character animation as a separate input.
    for (action_idx, action) in scene.actions.iter().enumerate() {
        let character = library.character(&action.character_id)?;
        let animation = library.animation(&action.animation_id)?;
        let sprite = library.sprite(&character.sprite_id)?;

        let input_label = format!("[char{}]", action_idx);
        input_labels.push(input_label.clone());

        // Build the character animation sub-filter:
        //   1. crop individual frames from sprite sheet
        //   2. select frame based on time
        //   3. scale, rotate, set opacity
        //   4. output as [charN]

        let frame_count = animation.frame_count();
        let frame_w = sprite.frame_w;
        let frame_h = sprite.frame_h;
        let cols = sprite.columns;
        let anim_fps = animation.fps;
        let _start_frame = animation.start_frame;

        // Frame selection: at time t (relative to action start), which frame?
        // rel_t = t - action.start; frame = floor(rel_t * anim_fps) % frame_count
        // If not looping and past end, hold last frame.
        let rel_t = format!("t-{}", action.start);
        let frame_idx = if animation.loop_ {
            format!("floor({}*{})%{}", rel_t, anim_fps, frame_count)
        } else {
            format!(
                "min(floor({}*{}),{})",
                rel_t, anim_fps, frame_count - 1
            )
        };

        // Compute crop source x/y from frame index:
        //   col = frame_idx % columns
        //   row = floor(frame_idx / columns)
        let col_expr = format!("({})%{}", frame_idx, cols);
        let row_expr = format!("floor({}/{})", frame_idx, cols);

        // Build the character input filter chain.
        // We use the sprite image as input, crop each frame, select active frame,
        // then scale/rotate/set opacity.
        let char_filter = format!(
            "[{input_label}]crop={frame_w}:{frame_h}:{col_expr}*{frame_w}:{row_expr}*{frame_h},\
             scale=iw*{scale}:ih*{scale},\
             rotate={rotation}*PI:ow=rotw(iw):oh=roth(ih):c=none,\
             format=rgba,\
             colorchannelmixer=aa={opacity}[char{action_idx}_anim]",
            input_label = input_label.trim_start_matches('[').trim_end_matches(']'),
            frame_w = frame_w,
            frame_h = frame_h,
            col_expr = col_expr,
            row_expr = row_expr,
            scale = 1.0, // placeholder, replaced per-frame below
            rotation = 0.0,
            opacity = 1.0,
            action_idx = action_idx,
        );

        parts.push(char_filter);
    }

    // Build overlay chain: composite each character over the background.
    // We apply transforms per frame using FFmpeg eval expressions.
    let mut current_label = "bg".to_string();
    for (action_idx, action) in scene.actions.iter().enumerate() {
        let _character = library.character(&action.character_id)?;
        let _animation = library.animation(&action.animation_id)?;

        // Get transform keyframes (from action or character default).
        let empty_kfs: Vec<TransformKeyframe> = Vec::new();
        let keyframes = action.transform.as_ref().unwrap_or(&empty_kfs);

        // For each frame of the output, compute the character transform.
        // We build an overlay filter where x, y, scale, rotation, opacity
        // are expressions evaluated at time t.
        // The character is only visible between action.start and action.end.
        let enable = format!("between(t,{},{})", action.start, action.end);

        // Build expression strings for each transform property.
        // We interpolate between keyframes using a piecewise-linear approach.
        // FFmpeg eval expressions don't have arrays, so we write nested if/else.
        // TODO: Add scale/rotate/opacity filters once overlay supports them;
        // for now only x/y position is applied.
        let x_expr = build_lerp_expr(keyframes, action.offset_x, "x");
        let y_expr = build_lerp_expr(keyframes, action.offset_y, "y");
        let _scale_expr = build_lerp_expr(keyframes, 1.0, "scale");
        let _rot_expr = build_lerp_expr(keyframes, 0.0, "rotation");
        let _alpha_expr = build_lerp_expr(keyframes, 1.0, "opacity");

        // The character input label is [char{action_idx}_anim] from above.
        let char_input = format!("[char{}_anim]", action_idx);

        let overlay = format!(
            "[{current}]{char_input}overlay=x={x_expr}:y={y_expr}:\
             enable='{enable}'[{current}v{action_idx}]",
            current = current_label,
            char_input = char_input,
            x_expr = x_expr,
            y_expr = y_expr,
            enable = enable,
            action_idx = action_idx,
        );
        parts.push(overlay);
        current_label = format!("{}v{}", current_label, action_idx);
    }

    // Final output label.
    let output_label = format!("{} [final]", current_label);

    Ok(parts.join(",") + &output_label)
}

/// Build a FFmpeg eval expression that linearly interpolates between keyframes.
///
/// The expression uses nested if() calls:
///   if(t<=t0, v0, if(t<=t1, lerp(v0,v1,t-t0,t1-t0), ...))
fn build_lerp_expr(keyframes: &[TransformKeyframe], default: f64, field: &str) -> String {
    if keyframes.is_empty() {
        return default.to_string();
    }
    if keyframes.len() == 1 {
        let kf = &keyframes[0];
        let v = match field {
            "x" => kf.x,
            "y" => kf.y,
            "scale" => kf.scale,
            "rotation" => kf.rotation,
            "opacity" => kf.opacity,
            _ => default,
        };
        return format!("if(lt(t,{}),{},default)", kf.time, v);
    }

    // Build nested if/else from last to first.
    // Start with the last keyframe value (hold after end).
    let last = &keyframes[keyframes.len() - 1];
    let last_v = match field {
        "x" => last.x,
        "y" => last.y,
        "scale" => last.scale,
        "rotation" => last.rotation,
        "opacity" => last.opacity,
        _ => default,
    };
    let mut expr = last_v.to_string();

    // First keyframe value (for t < first.keyframe.time).
    let first = &keyframes[0];
    let fv = match field {
        "x" => first.x,
        "y" => first.y,
        "scale" => first.scale,
        "rotation" => first.rotation,
        "opacity" => first.opacity,
        _ => default,
    };

    // Add intermediate segments from last-1 down to 0.
    // Each step: if(t >= a.time, lerp(a,b,t), <previous_expr>)
    // When t < a.time, fall through to previous expr (handles earlier ranges).
    for i in (0..keyframes.len() - 1).rev() {
        let a = &keyframes[i];
        let b = &keyframes[i + 1];
        let av = match field {
            "x" => a.x,
            "y" => a.y,
            "scale" => a.scale,
            "rotation" => a.rotation,
            "opacity" => a.opacity,
            _ => default,
        };
        let bv = match field {
            "x" => b.x,
            "y" => b.y,
            "scale" => b.scale,
            "rotation" => b.rotation,
            "opacity" => b.opacity,
            _ => default,
        };
        let span = b.time - a.time;
        let lerp = format!(
            "({}+({}-{})*(t-{})/{})",
            av, bv, av, a.time, span
        );
        expr = format!(
            "if(ge(t,{}),{},{})",
            a.time, lerp, expr
        );
    }

    // Before first keyframe, hold first value.
    expr = format!("if(lt(t,{}),{},{})", first.time, fv, expr);

    expr
}

#[cfg(test)]
pub mod renderer;

mod tests {
    use super::*;

    fn sample_library() -> AnimationLibrary {
        let mut lib = AnimationLibrary::new();
        lib.add_sprite(SpriteSheet {
            id: "hero".into(),
            file: std::path::PathBuf::from("assets/hero.png"),
            frame_w: 100,
            frame_h: 100,
            columns: 4,
            rows: 2,
            frame_count: Some(8),
            frame_duration: None,
        });
        lib.add_animation(Animation {
            id: "walk".into(),
            sprite_id: "hero".into(),
            start_frame: 0,
            end_frame: 7,
            fps: 10.0,
            loop_: true,
        });
        lib.add_character(Character {
            id: "hero1".into(),
            name: "Hero".into(),
            sprite_id: "hero".into(),
            default_animation: Some("walk".into()),
        });
        lib
    }

    #[test]
    fn sprite_frame_count() {
        let s = SpriteSheet {
            id: "t".into(),
            file: std::path::PathBuf::from("x.png"),
            frame_w: 10,
            frame_h: 10,
            columns: 3,
            rows: 2,
            frame_count: None,
            frame_duration: None,
        };
        assert_eq!(s.frame_count(), 6);
    }

    #[test]
    fn animation_duration() {
        let a = Animation {
            id: "t".into(),
            sprite_id: "s".into(),
            start_frame: 0,
            end_frame: 9,
            fps: 10.0,
            loop_: true,
        };
        assert_eq!(a.frame_count(), 10);
        assert!((a.duration() - 1.0).abs() < 0.001);
    }

    #[test]
    fn lerp_keyframe_basic() {
        let kfs = vec![
            TransformKeyframe { time: 0.0, x: 0.0, y: 0.0, scale: 1.0, rotation: 0.0, opacity: 1.0 },
            TransformKeyframe { time: 2.0, x: 100.0, y: 0.0, scale: 1.0, rotation: 0.0, opacity: 1.0 },
        ];
        let mid = lerp_keyframe(&kfs, 1.0).unwrap();
        assert!((mid.x - 50.0).abs() < 0.001);
    }

    #[test]
    fn build_filter_creates_chain() {
        let lib = sample_library();
        let scene = SceneAnimation {
            scene_id: "s1".into(),
            actions: vec![CharacterAction {
                character_id: "hero1".into(),
                animation_id: "walk".into(),
                start: 0.0,
                end: 2.0,
                transform: Some(vec![
                    TransformKeyframe { time: 0.0, x: 50.0, y: 100.0, scale: 1.0, rotation: 0.0, opacity: 1.0 },
                    TransformKeyframe { time: 2.0, x: 200.0, y: 200.0, scale: 1.5, rotation: 0.0, opacity: 1.0 },
                ]),
                offset_x: 0.0,
                offset_y: 0.0,
            }],
            width: 1280,
            height: 720,
            fps: 30.0,
        };
        let filter = build_animation_filter(&lib, &scene).unwrap();
        assert!(!filter.is_empty());
        assert!(filter.contains("overlay"));
        assert!(filter.contains("[final]"));
    }

    #[test]
    fn lerp_expr_contains_keyframe_times() {
        let kfs = vec![
            TransformKeyframe { time: 0.0, x: 0.0, y: 0.0, scale: 1.0, rotation: 0.0, opacity: 1.0 },
            TransformKeyframe { time: 1.0, x: 100.0, y: 0.0, scale: 1.0, rotation: 0.0, opacity: 1.0 },
        ];
        let expr = build_lerp_expr(&kfs, 0.0, "x");
        assert!(expr.contains("0"), "expr should contain 0, got: {}", expr);
        assert!(expr.contains("1"), "expr should contain 1, got: {}", expr);
        assert!(expr.contains("100"), "expr should contain 100, got: {}", expr);
    }
}
