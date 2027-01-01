//! Video rendering through an external encoder (FFmpeg) using high-level,
//! declarative scene descriptions — no per-pixel frame synthesis.
//!
//! The pipeline:
//!   1. Render each scene to a short silent video clip (color + drawtext for
//!      cards/text/slides; image + zoompan for stills).
//!   2. Synthesize narration audio per scene (plugged TTS backend).
//!   3. Concatenate clips, mix narration, mux to MP4.

use std::path::{Path, PathBuf};
use std::process::Command;
use thiserror::Error;
use ytgen_scene::{Scene, SceneTimeline};

pub use tts::*;

mod tts;

/// Errors raised during rendering.
#[derive(Error, Debug)]
pub enum RenderError {
    #[error("FFmpeg not found on PATH")]
    FfmpegNotFound,
    #[error("FFmpeg command failed: {0}")]
    FfmpegFailed(String),
    #[error("FFprobe not found on PATH")]
    FfprobeNotFound,
    #[error("I/O error: {0}")]
    Io(#[source] std::io::Error),
    #[error("TTS error: {0}")]
    Tts(String),
    #[error("serialization error: {0}")]
    Serde(#[source] serde_json::Error),
}

/// The render trait: turn a timeline into a finished MP4.
pub trait Renderer: Send + Sync {
    fn render(&self, timeline: &SceneTimeline, output: &Path) -> Result<(), RenderError>;
}

/// FFmpeg-backed renderer.
///
/// Scene clips are produced with FFmpeg sources/filters (`color`, `drawtext`,
/// `zoompan`) — FFmpeg does the compositing, not per-pixel Rust code.
pub struct FfmpegRenderer {
    pub ffmpeg: PathBuf,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub crf: u32,
    pub preset: String,
}

impl FfmpegRenderer {
    pub fn new(ffmpeg: PathBuf) -> Self {
        Self {
            ffmpeg,
            width: 1280,
            height: 720,
            fps: 30,
            crf: 20,
            preset: "veryfast".into(),
        }
    }

    fn ensure_ffmpeg(&self) -> Result<(), RenderError> {
        // Check if the binary exists as a path or is resolvable via PATH.
        if std::path::Path::new(&self.ffmpeg).exists() {
            return Ok(());
        }
        // Fall back to probing PATH by attempting to spawn it.
        if std::process::Command::new(&self.ffmpeg)
            .arg("-version")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
        {
            return Ok(());
        }
        Err(RenderError::FfmpegNotFound)
    }

    /// Render the full timeline to a single MP4 file.
    pub fn render_inner(&self, timeline: &SceneTimeline, output: &Path) -> Result<(), RenderError> {
        self.ensure_ffmpeg()?;
        let tmp = output.with_extension("render_tmp");
        std::fs::create_dir_all(tmp.parent().unwrap_or(output)).map_err(RenderError::Io)?;

        let work_dir = tmp.with_extension("work");
        std::fs::create_dir_all(&work_dir).map_err(RenderError::Io)?;

        // 1. Render a silent clip per scene.
        let n_scenes = timeline.scenes.len();
        let mut clip_list = Vec::with_capacity(n_scenes);
        let mut audio_segments: Vec<(f64, PathBuf)> = Vec::with_capacity(n_scenes);

        for (i, entry) in timeline.scenes.iter().enumerate() {
            let clip = work_dir.join(format!("clip-{:04}.mp4", i));
            self.render_scene_clip(&entry.scene, entry.duration_sec, &clip)?;
            clip_list.push(clip.clone());

            if let Scene::Narration { text, voice, .. } = &entry.scene {
                let wav = work_dir.join(format!("narration-{:04}.wav", i));
                let tts = MockTts;
                let actual_dur = tts
                    .synthesize(text, voice.as_deref(), &wav)
                    .map_err(|e| RenderError::Tts(e.to_string()))?;
                audio_segments.push((entry.start_sec, wav));
                let _ = actual_dur;
            }
        }

        // 2. Concatenate silent video clips.
        let silent_video = work_dir.join("silent.mp4");
        self.concat_clips(&clip_list, &silent_video)?;

        // 3. Build full narration track: concatenate WAVs with silence padding
        //    so timing matches the timeline.
        let narration_track = work_dir.join("narration.wav");
        self.mix_narration(&audio_segments, timeline.total_duration_sec, &narration_track)?;

        // 4. Mux video + narration audio into final MP4.
        self.mux(&silent_video, &narration_track, output)?;

        // Cleanup work dir (keep final output).
        let _ = std::fs::remove_dir_all(&work_dir);

        Ok(())
    }

    /// Render one scene to a silent MP4 clip of `duration_sec` seconds.
    fn render_scene_clip(
        &self,
        scene: &Scene,
        duration_sec: f64,
        output: &Path,
    ) -> Result<(), RenderError> {
        let mut cmd = Command::new(&self.ffmpeg);
        cmd.arg("-y")
            .arg("-v")
            .arg("error")
            .arg("-f")
            .arg("lavfi")
            .arg("-i")
            .arg(format!(
                "color=c={}:size={}x{}:rate={}",
                self.background_for(scene), self.width, self.height, self.fps
            ))
            .arg("-t")
            .arg(duration_sec.to_string());

        // Optional still-image overlay.
        match scene {
            Scene::StillImage { path, ken_burns: _, .. } => {
                cmd.arg("-i").arg(path);
            }
            _ => {}
        }

        // Video filter chain.
        let vf = self.build_vf(scene)?;
        if !vf.is_empty() {
            cmd.arg("-vf").arg(&vf);
        }

        cmd.arg("-c:v")
            .arg("libx264")
            .arg("-preset")
            .arg(&self.preset)
            .arg("-crf")
            .arg(self.crf.to_string())
            .arg("-pix_fmt")
            .arg("yuv420p")
            .arg("-an") // silent clip; audio added later
            .arg(output);

        let status = cmd.status().map_err(|e| RenderError::Io(e.into()))?;
        if !status.success() {
            return Err(RenderError::FfmpegFailed(format!(
                "scene clip render failed (exit {})",
                status
            )));
        }
        Ok(())
    }

    fn background_for<'a>(&self, scene: &'a Scene) -> &'a str {
        match scene {
            Scene::TitleCard { background, .. } => background,
            _ => Self::default_bg_color(),
        }
    }

    fn default_bg_color() -> &'static str {
        "0x1a1a2e"
    }

    /// Build the FFmpeg `-vf` filter string for a scene.
    fn build_vf(&self, scene: &Scene) -> Result<String, RenderError> {
        let cx = format!("(w-text_w)/2");
        let cy = format!("(h-text_h)/2");
        let base_font = "fontcolor=white:fontsize=48";

        match scene {
            Scene::TitleCard { text, subtext, .. } => {
                let mut f = format!(
                    "drawtext=text='{}':{}:x={}:y={}",
                    escape_drawtext(text),
                    base_font,
                    cx,
                    cy
                );
                if let Some(sub) = subtext {
                    f.push_str(&format!(
                        ",drawtext=text='{}':fontcolor=white:fontsize=24:x={}:y=(h-text_h)/2+60",
                        escape_drawtext(sub), cx
                    ));
                }
                Ok(f)
            }
            Scene::TextOverlay { text, .. } => {
                Ok(format!(
                    "drawtext=text='{}':{}:x={}:y=(h-text_h)/2",
                    escape_drawtext(text), base_font, cx
                ))
            }
            Scene::Slide { title, bullets, .. } => {
                let mut f = format!(
                    "drawtext=text='{}':{}:x={}:y=80",
                    escape_drawtext(title),
                    "fontcolor=white:fontsize=56",
                    cx
                );
                let mut y = 160;
                for b in bullets {
                    f.push_str(&format!(
                        ",drawtext=text='• {}':fontcolor=white:fontsize=32:x={}:y={}",
                        escape_drawtext(b), cx, y
                    ));
                    y += 50;
                }
                Ok(f)
            }
            Scene::StillImage { ken_burns, .. } => {
                if *ken_burns {
                    // Slow zoom + pan (Ken Burns) over the still image.
                    Ok(format!(
                        "zoompan=z='min(zoom+0.0015,1.4)':x='iw/2-(iw/zoom/2)':y='ih/2-(ih/zoom/2)':d={}",
                        self.fps * 60
                    ))
                } else {
                    Ok(format!("scale={}:{}:force_original_aspect_ratio=increase,crop={}:{}", self.width, self.height, self.width, self.height))
                }
            }
            Scene::Narration { .. } => {
                // Narration scenes show nothing on screen; keep background.
                Ok(String::new())
            }
        }
    }

    /// Concatenate silent clips using the FFmpeg concat demuxer.
    ///
    /// All clips live in the same directory as the list file, so we write
    /// file names only (relative to the list file). FFmpeg resolves these
    /// relative to the list file's directory, avoiding Windows path-separator
    /// and absolute-path issues.
    fn concat_clips(&self, clips: &[PathBuf], output: &Path) -> Result<(), RenderError> {
        let list = output.with_extension("txt");
        let mut lines = String::with_capacity(clips.len() * 64);
        for c in clips {
            let name = c.file_name().unwrap().to_string_lossy();
            lines.push_str(&format!("file '{}'\n", name));
        }
        std::fs::write(&list, lines).map_err(RenderError::Io)?;

        let mut cmd = Command::new(&self.ffmpeg);
        cmd.arg("-y").arg("-v").arg("error")
            .arg("-f").arg("concat")
            .arg("-safe").arg("0")
            .arg("-i").arg(&list)
            .arg("-c").arg("copy")
            .arg(output);
        let status = cmd.status().map_err(|e| RenderError::Io(e.into()))?;
        if !status.success() {
            return Err(RenderError::FfmpegFailed("concat failed".into()));
        }
        Ok(())
    }

    /// Build a narration track: lay each WAV at its start time, pad gaps with
    /// silence, trim to total duration.
    fn mix_narration(
        &self,
        segments: &[(f64, PathBuf)],
        total_duration: f64,
        output: &Path,
    ) -> Result<(), RenderError> {
        if segments.is_empty() {
            // Generate silence for the whole duration.
            return self.silence_wav(total_duration, output);
        }

        // Build a complex filter: each input is delayed to its start, then all mixed.
        let mut inputs = String::new();
        let mut filter = String::new();
        let mut last_end = 0.0;

        for (i, (start, wav)) in segments.iter().enumerate() {
            let label = format!("a{}", i);
            inputs.push_str(&format!("-i {} ", wav.display()));
            // Silence pad before this segment if needed.
            if *start > last_end {
                let pad_dur = start - last_end;
                filter.push_str(&format!(
                    "anullsrc=channel_layout=mono:sample_rate=44100:d={}[pad{}]; ",
                    pad_dur, i
                ));
                filter.push_str(&format!(
                    "[pad{}][{}]concat=n=2:v=0:a=1[mix{}]; ",
                    i, label, i
                ));
            } else {
                filter.push_str(&format!("[{}]copy[mix{}]; ", label, i));
            }
            last_end = *start + 1.0; // approximate segment length; refine below
        }

        // Simpler robust approach: generate a silent full-length track, then
        // overlay each narration at its start using the `overlay`-equivalent
        // for audio: `amerge`/`aintegrate`. We use `amix` with inputs delayed
        // via `adelay`.
        // Rebuild cleanly:
        let mut filter2 = String::new();
        let mut input_args = Vec::new();
        for (i, (start, wav)) in segments.iter().enumerate() {
            input_args.push(format!("-i {}", wav.display()));
            let delay_ms = (start * 1000.0) as i64;
            filter2.push_str(&format!(
                "[{}]adelay={}|{},apad[aud{}]; ",
                i, delay_ms, delay_ms, i
            ));
        }
        let mut amix_inputs: Vec<String> = (0..segments.len()).map(|i| format!("[aud{}]", i)).collect();
        // Add a base silence track so total duration is covered.
        filter2.push_str(&format!(
            "anullsrc=channel_layout=mono:sample_rate=44100:d={}[base]; ",
            total_duration
        ));
        amix_inputs.insert(0, "[base]".to_string());
        filter2.push_str(&format!(
            "{}amix=inputs={}:duration=longest[aout]",
            amix_inputs.join(""),
            amix_inputs.len()
        ));

        let mut cmd = Command::new(&self.ffmpeg);
        cmd.arg("-y").arg("-v").arg("error");
        for a in &input_args {
            let parts: Vec<&str> = a.splitn(2, ' ').collect();
            cmd.arg(parts[0]).arg(parts[1]);
        }
        cmd.arg("-filter_complex").arg(&filter2)
            .arg("-map").arg("[aout]")
            .arg("-t").arg(total_duration.to_string())
            .arg("-ar").arg("44100")
            .arg("-ac").arg("1")
            .arg("-c:a").arg("pcm_s16le")
            .arg(output);

        let status = cmd.status().map_err(|e| RenderError::Io(e.into()))?;
        if !status.success() {
            return Err(RenderError::FfmpegFailed("narration mix failed".into()));
        }
        Ok(())
    }

    /// Generate a silent WAV of `duration` seconds.
    fn silence_wav(&self, duration: f64, output: &Path) -> Result<(), RenderError> {
        let mut cmd = Command::new(&self.ffmpeg);
        cmd.arg("-y").arg("-v").arg("error")
            .arg("-f").arg("lavfi")
            .arg("-i").arg("anullsrc=channel_layout=mono:sample_rate=44100")
            .arg("-t").arg(duration.to_string())
            .arg("-ar").arg("44100")
            .arg("-ac").arg("1")
            .arg("-c:a").arg("pcm_s16le")
            .arg(output);
        let status = cmd.status().map_err(|e| RenderError::Io(e.into()))?;
        if !status.success() {
            return Err(RenderError::FfmpegFailed("silence generation failed".into()));
        }
        Ok(())
    }

    /// Mux silent video + narration audio into final MP4.
    fn mux(&self, video: &Path, audio: &Path, output: &Path) -> Result<(), RenderError> {
        let mut cmd = Command::new(&self.ffmpeg);
        cmd.arg("-y").arg("-v").arg("error")
            .arg("-i").arg(video)
            .arg("-i").arg(audio)
            .arg("-c:v").arg("copy")
            .arg("-c:a").arg("aac")
            .arg("-b:a").arg("128k")
            .arg("-shortest")
            .arg("-movflags").arg("+faststart")
            .arg(output);
        let status = cmd.status().map_err(|e| RenderError::Io(e.into()))?;
        if !status.success() {
            return Err(RenderError::FfmpegFailed("final mux failed".into()));
        }
        Ok(())
    }

}

impl Renderer for FfmpegRenderer {
    fn render(&self, timeline: &SceneTimeline, output: &Path) -> Result<(), RenderError> {
        self.render_inner(timeline, output)
    }
}

/// Escape single quotes and backslashes for FFmpeg drawtext.
fn escape_drawtext(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\'', "\\'")
}

impl Default for FfmpegRenderer {
    fn default() -> Self {
        Self::new(PathBuf::from("ffmpeg"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_drawtext_handles_quotes() {
        assert_eq!(escape_drawtext("it's fine"), r#"it\'s fine"#);
        assert_eq!(escape_drawtext("a\\b"), r#"a\\b"#);
    }
}
