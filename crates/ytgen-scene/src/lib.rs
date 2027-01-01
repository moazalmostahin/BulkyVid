//! Declarative scene descriptions and timeline mapping.
//!
//! Scenes are high-level (title cards, text overlays, slides, still images,
//! narration) — never raw pixels. The renderer turns each scene into FFmpeg
//! filter/command operations.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// A single declarative scene.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Scene {
    /// A full-screen title card, rendered with FFmpeg `color` + `drawtext`.
    TitleCard {
        text: String,
        #[serde(default)]
        subtext: Option<String>,
        #[serde(default = "default_duration")]
        duration: f64,
        #[serde(default = "default_bg_color")]
        background: String,
    },
    /// A text overlay over the current background.
    TextOverlay {
        text: String,
        #[serde(default = "default_duration")]
        duration: f64,
    },
    /// A slide with a title and bullet points.
    Slide {
        title: String,
        bullets: Vec<String>,
        #[serde(default = "default_duration")]
        duration: f64,
    },
    /// A still image, optionally with a slow Ken Burns zoom/pan.
    StillImage {
        path: String,
        #[serde(default = "default_duration")]
        duration: f64,
        #[serde(default)]
        ken_burns: bool,
    },
    /// Narration: text to synthesize to audio for this segment.
    Narration {
        text: String,
        #[serde(default)]
        voice: Option<String>,
        #[serde(default = "default_duration")]
        duration: f64,
    },
}

fn default_duration() -> f64 {
    5.0
}
fn default_bg_color() -> String {
    "0x1a1a2e".to_string()
}

/// A planned scene with a concrete duration, produced by the language model.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScenePlan {
    pub kind: String,
    pub content: String,
    #[serde(default = "default_duration")]
    pub duration_sec: f64,
    #[serde(default)]
    pub metadata: serde_json::Value,
}

/// The full script produced by the language model.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Script {
    pub title: String,
    #[serde(default)]
    pub scenes: Vec<ScenePlan>,
    #[serde(default)]
    pub voice: Option<String>,
    #[serde(default)]
    pub metadata: serde_json::Value,
}

/// One entry on the render timeline.
#[derive(Debug, Clone)]
pub struct SceneEntry {
    pub scene: Scene,
    pub start_sec: f64,
    pub duration_sec: f64,
}

/// The complete timeline: ordered scenes mapped to start times.
#[derive(Debug, Clone)]
pub struct SceneTimeline {
    pub scenes: Vec<SceneEntry>,
    pub total_duration_sec: f64,
}

#[derive(Error, Debug)]
pub enum SceneError {
    #[error("empty script: no scenes to render")]
    EmptyScript,
    #[error("unknown scene kind: {0}")]
    UnknownKind(String),
    #[error("invalid duration {0} for scene '{1}'")]
    InvalidDuration(f64, String),
}

/// Map a `Script` (produced by the LLM) into a sequential `SceneTimeline`.
///
/// Scenes are laid out back-to-back; narration scenes contribute their
/// declared duration to the timeline so audio and video stay aligned.
pub fn map_script_to_timeline(script: &Script) -> Result<SceneTimeline, SceneError> {
    if script.scenes.is_empty() {
        return Err(SceneError::EmptyScript);
    }

    let mut entries = Vec::with_capacity(script.scenes.len());
    let mut cursor = 0.0;

    for plan in &script.scenes {
        if plan.duration_sec <= 0.0 {
            return Err(SceneError::InvalidDuration(plan.duration_sec, plan.kind.clone()));
        }
        let scene = plan_to_scene(plan, &script.voice)?;
        entries.push(SceneEntry {
            scene,
            start_sec: cursor,
            duration_sec: plan.duration_sec,
        });
        cursor += plan.duration_sec;
    }

    Ok(SceneTimeline {
        scenes: entries,
        total_duration_sec: cursor,
    })
}

/// Convert a `ScenePlan` into a `Scene`, filling in voice from the script when
/// the narration scene omits it.
fn plan_to_scene(plan: &ScenePlan, script_voice: &Option<String>) -> Result<Scene, SceneError> {
    let scene = match plan.kind.as_str() {
        "title_card" => Scene::TitleCard {
            text: plan.content.clone(),
            subtext: plan.metadata.get("subtext").and_then(|v| v.as_str()).map(|s| s.to_string()),
            duration: plan.duration_sec,
            background: plan.metadata.get("background").and_then(|v| v.as_str()).unwrap_or(&default_bg_color()).to_string(),
        },
        "text_overlay" => Scene::TextOverlay {
            text: plan.content.clone(),
            duration: plan.duration_sec,
        },
        "slide" => {
            let bullets: Vec<String> = plan
                .metadata
                .get("bullets")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default();
            if bullets.is_empty() {
                // Fallback: split content on newlines.
                let bullets: Vec<String> = plan.content.lines().map(|s| s.to_string()).collect();
                Scene::Slide {
                    title: plan.content.clone(),
                    bullets,
                    duration: plan.duration_sec,
                }
            } else {
                Scene::Slide {
                    title: plan.content.clone(),
                    bullets,
                    duration: plan.duration_sec,
                }
            }
        }
        "still_image" => Scene::StillImage {
            path: plan.content.clone(),
            duration: plan.duration_sec,
            ken_burns: plan.metadata.get("ken_burns").and_then(|v| v.as_bool()).unwrap_or(false),
        },
        "narration" => Scene::Narration {
            text: plan.content.clone(),
            voice: plan.metadata.get("voice").and_then(|v| v.as_str()).map(|s| s.to_string()).or_else(|| script_voice.clone()),
            duration: plan.duration_sec,
        },
        other => return Err(SceneError::UnknownKind(other.to_string())),
    };
    Ok(scene)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_script() -> Script {
        Script {
            title: "Test".into(),
            voice: Some("default-voice".into()),
            scenes: vec![
                ScenePlan {
                    kind: "title_card".into(),
                    content: "Hello World".into(),
                    duration_sec: 5.0,
                    metadata: serde_json::json!({"subtext": "A demo"}),
                },
                ScenePlan {
                    kind: "narration".into(),
                    content: "This is narration text.".into(),
                    duration_sec: 8.0,
                    metadata: serde_json::json!({}),
                },
                ScenePlan {
                    kind: "slide".into(),
                    content: "Key points".into(),
                    duration_sec: 6.0,
                    metadata: serde_json::json!({"bullets": ["one", "two"]}),
                },
            ],
            metadata: serde_json::json!({}),
        }
    }

    #[test]
    fn timeline_maps_scenes_sequentially() {
        let script = sample_script();
        let tl = map_script_to_timeline(&script).unwrap();
        assert_eq!(tl.scenes.len(), 3);
        assert_eq!(tl.scenes[0].start_sec, 0.0);
        assert_eq!(tl.scenes[0].duration_sec, 5.0);
        assert_eq!(tl.scenes[1].start_sec, 5.0);
        assert_eq!(tl.scenes[1].duration_sec, 8.0);
        assert_eq!(tl.scenes[2].start_sec, 13.0);
        assert_eq!(tl.total_duration_sec, 19.0);
    }

    #[test]
    fn narration_inherits_script_voice() {
        let script = sample_script();
        let tl = map_script_to_timeline(&script).unwrap();
        match &tl.scenes[1].scene {
            Scene::Narration { voice, .. } => assert_eq!(voice, &Some("default-voice".into())),
            other => panic!("expected narration, got {:?}", other),
        }
    }

    #[test]
    fn empty_script_errors() {
        let script = Script {
            title: "Empty".into(),
            scenes: vec![],
            voice: None,
            metadata: serde_json::json!({}),
        };
        assert!(matches!(
            map_script_to_timeline(&script),
            Err(SceneError::EmptyScript)
        ));
    }

    #[test]
    fn unknown_kind_errors() {
        let mut script = sample_script();
        script.scenes.push(ScenePlan {
            kind: "pixel_synth".into(),
            content: "nope".into(),
            duration_sec: 1.0,
            metadata: serde_json::json!({}),
        });
        assert!(matches!(
            map_script_to_timeline(&script),
            Err(SceneError::UnknownKind(_))
        ));
    }

    #[test]
    fn slide_bullets_from_content_fallback() {
        let script = Script {
            title: "T".into(),
            scenes: vec![ScenePlan {
                kind: "slide".into(),
                content: "alpha\nbeta\ngamma".into(),
                duration_sec: 4.0,
                metadata: serde_json::json!({}),
            }],
            voice: None,
            metadata: serde_json::json!({}),
        };
        let tl = map_script_to_timeline(&script).unwrap();
        match &tl.scenes[0].scene {
            Scene::Slide { bullets, .. } => {
                assert_eq!(bullets, &vec!["alpha".to_string(), "beta".to_string(), "gamma".to_string()]);
            }
            other => panic!("expected slide, got {:?}", other),
        }
    }
}
