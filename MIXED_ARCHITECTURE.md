# Mixed Video Generation Architecture

**JSON is source code.** A single manifest file describes the entire video — text, images, audio, character animation, transitions — and a compiler turns it into an MP4 using FFmpeg + Rust animation + Python/Node orchestration.

## Architecture Diagram

```
┌─────────────────────────────────────────────────────────────────┐
│                    JSON MANIFEST (source code)                  │
│  video-manifest.json  ──►  scenes, elements, assets, audio     │
└─────────────────────────────────────────────────────────────────┘
                              │
                              ▼
┌─────────────────────────────────────────────────────────────────┐
│           YTGEN COMPILER (Python/Node/Rust hybrid)              │
│  ┌─────────────┐  ┌─────────────┐  ┌─────────────────────┐   │
│  │ Scene Parser│  │ Asset Loader│  │ Animation Compiler  │   │
│  │  (JSON)     │  │ (images/audio)│  │ (Rust ytgen-animate)│   │
│  └─────────────┘  └─────────────┘  └─────────────────────┘   │
│                              │                                  │
│                              ▼                                  │
│              FFmpeg filter_complex chains                       │
│              (color, drawtext, crop, overlay, zoompan)          │
│                              │                                  │
│                              ▼                                  │
│                    FFmpeg  →  MP4 (YouTube-ready)               │
└─────────────────────────────────────────────────────────────────┘
```

## Component Responsibilities

| Layer | Technology | Responsibility |
|---|---|---|
| Manifest | JSON (any language) | Declare scenes, elements, assets, timing |
| Compiler | Python orchestrator | Parse JSON, generate FFmpeg commands |
| Animation | Rust `ytgen-animate` | Sprite sheet character animation |
| Rendering | FFmpeg | Compose, encode, mux to MP4 |
| GUI | Node.js `yt-bulk-studio` | Browse, queue, preview, upload |
| Inference | llama.cpp GGUF | Generate scripts from topics |

---

## Unified JSON Manifest Schema

```json
{
  "$schema": "ytgen-video-v1.json",
  "metadata": {
    "title": "Baby Shark Nursery Rhyme",
    "description": "Kids educational content with animated characters",
    "duration": 45,
    "format": "short",
    "resolution": [1080, 1920],
    "fps": 30,
    "theme": "aurora",
    "voice": "en_US-joe-medium",
    "background_music": "assets/kids_music.mp3",
    "music_volume": 0.08
  },
  "assets": {
    "images": ["assets/shark.png", "assets/ocean.png"],
    "audio": ["assets/narration.wav", "assets/music.mp3"],
    "fonts": ["assets/comic.ttf"],
    "sprites": [
      {
        "id": "shark",
        "file": "assets/shark_sprite.png",
        "frame_w": 100,
        "frame_h": 100,
        "columns": 4,
        "rows": 2,
        "frame_count": 8
      },
      {
        "id": "fish",
        "file": "assets/fish_sprite.png",
        "frame_w": 80,
        "frame_h": 80,
        "columns": 3,
        "rows": 3,
        "frame_count": 9
      }
    ]
  },
  "scenes": [
    {
      "id": "scene-1",
      "kind": "title_card",
      "duration": 5,
      "start": 0,
      "narration": "Baby shark, doo doo doo doo doo doo",
      "narration_duration": 5,
      "elements": [
        {
          "type": "background",
          "kind": "gradient",
          "colors": ["0x041512", "0x063b35", "0x0f766e", "0x155e75"],
          "animate": "slow_pan"
        },
        {
          "type": "text",
          "content": "Baby Shark",
          "font_size": 72,
          "font": "comic.ttf",
          "color": "white",
          "position": ["center", "center"],
          "animate": "bounce",
          "duration": 3
        },
        {
          "type": "character",
          "sprite": "shark",
          "animation": "swim",
          "position": [200, 400],
          "scale": 1.5,
          "loop": true,
          "transform": [
            { "time": 0.0, "x": 200, "y": 400, "scale": 1.0, "rotation": 0, "opacity": 1.0 },
            { "time": 2.5, "x": 600, "y": 400, "scale": 1.2, "rotation": 0, "opacity": 1.0 }
          ]
        }
      ]
    },
    {
      "id": "scene-2",
      "kind": "narration",
      "duration": 10,
      "start": 5,
      "narration": "Doo doo doo doo doo doo, baby shark",
      "narration_duration": 10,
      "elements": [
        {
          "type": "background",
          "kind": "still_image",
          "file": "assets/ocean.png",
          "ken_burns": true
        },
        {
          "type": "text",
          "content": "Doo doo doo doo doo doo",
          "font_size": 48,
          "font": "comic.ttf",
          "color": "#38bdf8",
          "position": ["center", 0.8],
          "animate": "kinetic_text",
          "words_per_second": 3
        },
        {
          "type": "character",
          "sprite": "shark",
          "animation": "swim",
          "position": [400, 500],
          "scale": 1.2,
          "loop": true
        },
        {
          "type": "character",
          "sprite": "fish",
          "animation": "swim",
          "position": [800, 300],
          "scale": 0.8,
          "loop": true
        }
      ]
    },
    {
      "id": "scene-3",
      "kind": "slide",
      "duration": 10,
      "start": 15,
      "narration": "Mama shark, doo doo doo doo doo doo",
      "narration_duration": 10,
      "elements": [
        {
          "type": "background",
          "kind": "color",
          "value": "0x1a1a2e"
        },
        {
          "type": "text",
          "content": "Mama Shark",
          "font_size": 64,
          "font": "comic.ttf",
          "color": "white",
          "position": ["center", 0.3]
        },
        {
          "type": "bullet_list",
          "items": ["Big and strong", "Swims along", "Protects the baby"],
          "position": ["center", 0.5],
          "animate": "fade_in_sequence",
          "item_duration": 2
        },
        {
          "type": "character",
          "sprite": "shark",
          "animation": "swim",
          "position": [100, 600],
          "scale": 1.0,
          "loop": true
        }
      ]
    },
    {
      "id": "scene-4",
      "kind": "title_card",
      "duration": 5,
      "start": 25,
      "narration": "Thanks for watching, subscribe for more",
      "narration_duration": 5,
      "elements": [
        {
          "type": "background",
          "kind": "gradient",
          "colors": ["0x0a0a0a", "0x1a1a2e"]
        },
        {
          "type": "text",
          "content": "Thanks for watching",
          "font_size": 56,
          "font": "comic.ttf",
          "color": "white",
          "position": ["center", "center"],
          "animate": "fade_out"
        },
        {
          "type": "text",
          "content": "SUBSCRIBE",
          "font_size": 48,
          "font": "comic.ttf",
          "color": "#38bdf8",
          "position": ["center", 0.7],
          "animate": "bounce"
        }
      ]
    }
  ],
  "output": {
    "format": "mp4",
    "codec": "h264",
    "crf": 20,
    "preset": "veryfast",
    "pix_fmt": "yuv420p",
    "faststart": true
  }
}
```

---

## Element Type Reference

| Element | FFmpeg Pipeline | Description |
|---|---|---|
| `background` (color) | `color` source | Solid fill |
| `background` (gradient) | `gradients` source | Animated theme gradient |
| `background` (still_image) | `image` + `scale` + `zoompan` | Stock photo with Ken Burns |
| `text` | `drawtext` with `fontfile` | Titles, captions, lyrics |
| `character` | sprite `crop` + `overlay` + `rotate` | Animated character |
| `bullet_list` | Multiple `drawtext` with timing | Educational lists |
| `narration` | TTS audio track (Edge/Piper/SAPI) | Voice-over |

## Animation Types

| Type | Effect | Best For |
|---|---|---|
| `slide_in_left/right/up` | Element slides from edge | Title reveals |
| `kinetic_text` | Words fly in one-by-one | Lyrics, emphasis |
| `fade_in/out` | Opacity transition | Gentle changes |
| `zoompan` | Camera movement on image | Still photos |
| `rotate` | Sprite rotation | Character turning |
| `bounce` | Scale oscillation | Playful emphasis |
| `fade_in_sequence` | Items appear one-by-one | Bullet lists |

---

## Compiler Pipeline (Python)

```python
#!/usr/bin/env python3
"""
ytgen-compile — Compile JSON manifest to MP4 using FFmpeg + Rust animation.
"""

import json
import subprocess
from pathlib import Path
from typing import Dict, List, Any

class VideoCompiler:
    def __init__(self, manifest_path: str, ffmpeg: str = "ffmpeg"):
        with open(manifest_path) as f:
            self.manifest = json.load(f)
        self.ffmpeg = ffmpeg
        self.meta = self.manifest["metadata"]
        self.assets = self.manifest.get("assets", {})
        self.scenes = self.manifest["scenes"]
        self.width, self.height = self.meta["resolution"]
        self.fps = self.meta["fps"]

    def compile(self, output_path: str):
        """Compile the entire manifest to a single MP4."""
        scene_clips = []
        audio_segments = []
        cursor = 0.0

        for scene in self.scenes:
            start = scene.get("start", cursor)
            duration = scene["duration"]
            
            # 1. Render scene video (silent)
            scene_clip = self.render_scene(scene, start, duration)
            scene_clips.append(scene_clip)
            
            # 2. Narration audio (if present)
            if scene.get("narration"):
                narration_audio = self.render_narration(scene, start, duration)
                audio_segments.append((start, narration_audio))
            
            cursor = start + duration

        # 3. Concatenate all scene clips
        silent_video = self.concat_clips(scene_clips, "silent.mp4")
        
        # 4. Mix narration + music
        final_audio = self.mix_audio(audio_segments, cursor)
        
        # 5. Final mux
        self.final_mux(silent_video, final_audio, output_path)

    def render_scene(self, scene: Dict, start: float, duration: float) -> str:
        """Render a single scene to MP4 using FFmpeg filter_complex."""
        output = f"scene_{scene['id']}.mp4"
        
        # Build filter chain from scene elements
        filter_parts = ["[0:v]format=yuv420p[b0]"]
        current = "b0"
        input_count = 1  # background is input 0
        
        for elem in scene.get("elements", []):
            if elem["type"] == "background":
                # Background handled by input 0 (color/gradient/image source)
                continue
            
            elif elem["type"] == "text":
                # drawtext overlay
                filter_parts.append(self.build_drawtext(elem, current, duration))
                current = f"v{input_count}"
                input_count += 1
            
            elif elem["type"] == "character":
                # Character animation via Rust-generated filter
                char_filter = self.build_character_animation(elem, input_count, duration)
                filter_parts.append(char_filter["filter"])
                current = char_filter["output"]
                input_count += 1
            
            elif elem["type"] == "bullet_list":
                filter_parts.extend(self.build_bullet_list(elem, current, duration))
                current = f"v{input_count}"
                input_count += 1
        
        # Add noise + output label
        filter_parts.append(f"[{current}]noise=alls=2:allf=t+u[final]")
        filter_complex = ",".join(filter_parts)
        
        # Build FFmpeg command
        bg_filter = self.build_background(scene, duration)
        cmd = [
            self.ffmpeg, "-y", "-hide_banner", "-loglevel", "error",
            "-f", "lavfi", "-i", bg_filter,
            "-i", scene.get("image", ""),  # optional image input
            "-filter_complex", filter_complex,
            "-map", "[final]",
            "-frames:v", str(int(duration * self.fps)),
            "-an",
            "-c:v", "libx264", "-preset", "veryfast", "-crf", "20",
            "-pix_fmt", "yuv420p", "-r", str(self.fps),
            output
        ]
        subprocess.run(cmd, check=True)
        return output

    def build_drawtext(self, elem: Dict, current_label: str, duration: float) -> str:
        """Build drawtext filter for text elements."""
        x = self.resolve_position(elem["position"][0], self.width)
        y = self.resolve_position(elem["position"][1], self.height)
        
        escape = lambda s: s.replace("'", "\\'").replace(":", "\\:").replace("[", "\\[").replace("]", "\\]")
        
        return (
            f"[{current_label}]drawtext=text='{escape(elem['content'])}':"
            f"fontcolor={elem['color']}:fontsize={elem['font_size']}:"
            f"fontfile='{elem.get('font', 'Arial.ttf')}':"
            f"x='{x}':y='{y}':"
            f"enable='between(t,0,{duration})'"
            f"[v{len(self.scenes)}]"
        )

    def build_character_animation(self, elem: Dict, input_idx: int, duration: float) -> Dict:
        """Build character animation filter (delegates to Rust ytgen-animate)."""
        # This calls the Rust ytgen-animate filter builder
        # For now, generates a sprite crop + overlay chain
        sprite = self.find_sprite(elem["sprite"])
        frame_count = sprite["frame_count"]
        cols = sprite["columns"]
        
        frame_expr = f"floor(t*{elem.get('fps', 10)})%{frame_count}"
        col_expr = f"({frame_expr})%{cols}"
        row_expr = f"floor({frame_expr}/{cols})"
        
        crop_filter = (
            f"[{input_idx}]crop={sprite['frame_w']}:{sprite['frame_h']}:"
            f"{col_expr}*{sprite['frame_w']}:{row_expr}*{sprite['frame_h']}"
            f"[char{input_idx}_frame]"
        )
        
        scale_filter = (
            f"[char{input_idx}_frame]scale=iw*{elem.get('scale', 1.0)}:"
            f"ih*{elem.get('scale', 1.0)}[char{input_idx}_scaled]"
        )
        
        overlay_filter = (
            f"[current][char{input_idx}_scaled]overlay="
            f"x={elem['position'][0]}:y={elem['position'][1]}:"
            f"enable='between(t,0,{duration})'"
            f"[v{input_idx + 1}]"
        )
        
        return {
            "filter": f"{crop_filter},{scale_filter},{overlay_filter}",
            "output": f"v{input_idx + 1}"
        }

    def build_background(self, scene: Dict, duration: float) -> str:
        """Build FFmpeg lavfi background source."""
        bg = scene.get("elements", [{}])[0] if scene.get("elements") else {}
        if bg.get("kind") == "gradient":
            colors = ":".join(bg.get("colors", ["0x0a0a0a", "0x1a1a2e"]))
            return f"gradients=s={self.width}x{self.height}:rate={self.fps}:c0={colors}:nb_colors=4:duration={duration}"
        elif bg.get("kind") == "color":
            return f"color=c={bg.get('value', '0x1a1a2e')}:s={self.width}x{self.height}:r={self.fps}:d={duration}"
        else:
            return f"color=c=0x1a1a2e:s={self.width}x{self.height}:r={self.fps}:d={duration}"

    def resolve_position(self, pos, dimension: int) -> str:
        """Resolve position string to pixel value."""
        if pos == "center":
            return f"({dimension}-text_w)/2"
        elif pos.endswith("%"):
            pct = float(pos.rstrip("%")) / 100
            return f"({dimension}*{pct})"
        else:
            return pos  # Assume pixel value

    def find_sprite(self, sprite_id: str) -> Dict:
        for s in self.assets.get("sprites", []):
            if s["id"] == sprite_id:
                return s
        raise ValueError(f"Sprite not found: {sprite_id}")

    def concat_clips(self, clips: List[str], output: str) -> str:
        """Concatenate video clips using FFmpeg concat demuxer."""
        list_file = "concat.txt"
        with open(list_file, "w") as f:
            for c in clips:
                f.write(f"file '{c}'\n")
        cmd = [
            self.ffmpeg, "-y", "-hide_banner", "-loglevel", "error",
            "-f", "concat", "-safe", "0", "-i", list_file,
            "-c", "copy", output
        ]
        subprocess.run(cmd, check=True)
        return output

    def render_narration(self, scene: Dict, start: float, duration: float) -> str:
        """Render narration audio (calls TTS backend)."""
        # Placeholder: calls Edge TTS, Piper, or SAPI
        output = f"narration_{scene['id']}.wav"
        # Implementation depends on TTS backend
        return output

    def mix_audio(self, segments: List[tuple], total_duration: float) -> str:
        """Mix narration + background music."""
        # Implementation mixes WAV files with FFmpeg amix
        output = "narration_track.wav"
        return output

    def final_mux(self, video: str, audio: str, output: str):
        """Mux video + audio into final MP4."""
        cmd = [
            self.ffmpeg, "-y", "-hide_banner", "-loglevel", "error",
            "-i", video, "-i", audio,
            "-c:v", "copy", "-c:a", "aac", "-b:a", "128k",
            "-shortest", "-movflags", "+faststart", output
        ]
        subprocess.run(cmd, check=True)
```

---

## Integration with yt-bulk-studio (Node.js GUI)

The existing GUI at `http://127.0.0.1:8787` can be extended to:

1. **Accept JSON manifests** — Drag & drop a `.json` manifest file in Studio
2. **Generate JSON from LLM** — The GGUF model writes the JSON script directly
3. **Compile via Python compiler** — The Node server calls the Python compiler
4. **Preview in queue** — Rendered MP4 appears in the render queue

### Studio → Compiler Bridge (Node.js)

```javascript
// In yt-bulk-studio public/app.js, add to studio-submit:
async function submitStudio() {
  // ... existing code ...
  const manifest = await generateManifestFromLLM(topics, params);
  
  // Save manifest
  const manifestPath = `data/manifests/${Date.now()}.json`;
  fs.writeFileSync(manifestPath, JSON.stringify(manifest, null, 2));
  
  // Compile via Python compiler
  const { execSync } = require('child_process');
  execSync(`python ytgen-compile.py ${manifestPath} output/${topic}.mp4`);
  
  // Add to render queue
  S.jobs.unshift({ id, topic, status: 'done', output_path: `output/${topic}.mp4` });
}
```

### Rust Animation Integration

The Rust `ytgen-animate` crate can be called from Python via subprocess:

```python
# In VideoCompiler.build_character_animation:
rust_filter = subprocess.run(
    ["rust-animate-filter", "--sprite", sprite_id, "--animation", anim_id, 
     "--start", str(start), "--end", str(end)],
    capture_output=True, text=True
).stdout.strip()
filter_parts.append(rust_filter)
```

Or compile the Rust crate to a shared library and call via ctypes.

---

## Example Mixed Manifests

### Kids Nursery Rhyme (Baby Shark style)

See `examples/kids_rhyme.json` — bright colors, kinetic text, animated shark character.

### Action Animation (Animator vs. Animation style)

See `examples/animation_action.json` — dark theme, stick figure sprite, fast cuts.

### Educational Explainer

See `examples/explainer.json` — bullet lists, still images, calm narration.

---

## Build & Run

```bash
# Build Rust animation crate
cd yt-video-gen
cargo build -p ytgen-animate --release

# Install Python dependencies
pip install -r requirements.txt  # (just ffmpeg-python if needed)

# Compile a manifest
python ytgen-compile.py examples/kids_rhyme.json output/kids_rhyme.mp4

# Or use the GUI
cd yt-bulk-studio
npm start
# Open http://127.0.0.1:8787, upload JSON manifest, generate
```

---

## Benefits of Mixed JSON Approach

| Benefit | Explanation |
|---|---|
| **Language agnostic** | JSON can be generated by Python, Node, Rust, LLM, or hand-written |
| **Pixel-perfect control** | Every element, position, and timing is explicit |
| **Reusable templates** | Same JSON structure for kids, education, action |
| **AI-friendly** | LLMs can generate valid JSON scripts |
| **CPU-only** | All rendering via FFmpeg, no GPU VRAM needed |
| **Extensible** | Add new element types without changing core |