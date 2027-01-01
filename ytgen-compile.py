#!/usr/bin/env python3
"""
ytgen-compile — Compile JSON manifest to MP4 using FFmpeg + Rust animation.

JSON is the source code for video. This compiler reads a declarative manifest
and produces a YouTube-ready MP4 using CPU-friendly FFmpeg filter chains.
No per-pixel synthesis — all compositing via FFmpeg filters (color, drawtext,
crop, overlay, zoompan, concat, amix).

Usage:
    python ytgen-compile.py examples/kids_rhyme.json output/kids_rhyme.mp4
    python ytgen-compile.py manifest.json output.mp4 --ffmpeg /path/to/ffmpeg
"""

#!/usr/bin/env python3
"""
ytgen-compile — Compile JSON manifest to MP4 using FFmpeg + Rust animation.

JSON is the source code for video. This compiler reads a declarative manifest
and produces a YouTube-ready MP4 using CPU-friendly FFmpeg filter chains.
No per-pixel synthesis — all compositing via FFmpeg filters (color, drawtext,
crop, overlay, zoompan, concat, amix).

Code2Video support: source code files can be converted to JSON manifests via
code_parser.py, and code_block elements render with syntax highlighting.

Usage:
    python ytgen-compile.py examples/kids_rhyme.json output/kids_rhyme.mp4
    python ytgen-compile.py manifest.json output.mp4 --ffmpeg /path/to/ffmpeg
"""

import argparse
import json
import subprocess
import sys
import tempfile
import os
import re
from pathlib import Path
from typing import Dict, List, Any, Optional


# ---------------------------------------------------------------------------
# Syntax highlighting color palette (hex, FFmpeg-compatible)
# ---------------------------------------------------------------------------
TOKEN_COLORS = {
    "keyword": "#ff79c6",      # pink
    "string": "#f1fa8c",       # yellow
    "comment": "#6272a4",      # purple-gray
    "number": "#bd93f9",       # purple
    "function": "#8be9fd",     # cyan
    "class": "#ff9e64",        # orange
    "operator": "#ff79c6",     # pink
    "builtin": "#8be9fd",      # cyan
    "default": "#f8f8f2",      # white
}

PYTHON_KEYWORDS = {
    'False', 'None', 'True', 'and', 'as', 'assert', 'async', 'await',
    'break', 'class', 'continue', 'def', 'del', 'elif', 'else', 'except',
    'finally', 'for', 'from', 'global', 'if', 'import', 'in', 'is',
    'lambda', 'nonlocal', 'not', 'or', 'pass', 'raise', 'return', 'try',
    'while', 'with', 'yield',
}

PYTHON_BUILTINS = {
    'abs', 'all', 'any', 'ascii', 'bin', 'bool', 'breakpoint', 'bytearray',
    'bytes', 'callable', 'chr', 'classmethod', 'compile', 'complex', 'delattr',
    'dict', 'dir', 'divmod', 'enumerate', 'eval', 'exec', 'filter', 'float',
    'format', 'frozenset', 'getattr', 'globals', 'hasattr', 'hash', 'help',
    'hex', 'id', 'input', 'int', 'isinstance', 'issubclass', 'iter', 'len',
    'list', 'locals', 'map', 'max', 'memoryview', 'min', 'next', 'object',
    'oct', 'open', 'ord', 'pow', 'print', 'range', 'repr', 'reversed',
    'round', 'set', 'setattr', 'slice', 'sorted', 'staticmethod', 'str', 'sum',
    'super', 'tuple', 'type', 'vars', 'zip',
}


def tokenize_python(code: str) -> List[Dict[str, Any]]:
    """Tokenize Python code into highlighted tokens for FFmpeg drawtext layers."""
    tokens = []
    lines = code.split('\n')

    patterns = [
        ('comment', r'#.*$'),
        ('string', r'(?:"(?:\\.|[^"\\])*"|\'(?:\\.|[^\'\\])*\')'),
        ('keyword', r'\b(False|None|True|and|as|assert|async|await|break|class|continue|def|del|elif|else|except|finally|for|from|global|if|import|in|is|lambda|nonlocal|not|or|pass|raise|return|try|while|with|yield)\b'),
        ('builtin', r'\b(abs|all|any|ascii|bin|bool|breakpoint|bytearray|bytes|callable|chr|classmethod|compile|complex|delattr|dict|dir|divmod|enumerate|eval|exec|filter|float|format|frozenset|getattr|globals|hasattr|hash|help|hex|id|input|int|isinstance|issubclass|iter|len|list|locals|map|max|memoryview|min|next|object|oct|open|ord|pow|print|range|repr|reversed|round|set|setattr|slice|sorted|staticmethod|str|sum|super|tuple|type|vars|zip)\b'),
        ('number', r'\b\d+(?:\.\d+)?\b'),
        ('operator', r'[+\-*/%=<>&|^~!@]'),
        ('identifier', r'[a-zA-Z_]\w*'),
        ('punctuation', r'[\(\)\[\]{},.:;]'),
        ('whitespace', r'\s+'),
    ]

    compiled = [(name, re.compile(pattern, re.MULTILINE)) for name, pattern in patterns]

    for line_idx, line in enumerate(lines):
        pos = 0
        while pos < len(line):
            matched = False
            for name, pattern in compiled:
                m = pattern.match(line, pos)
                if m:
                    value = m.group(0)
                    if name != 'whitespace':
                        tokens.append({
                            'type': name,
                            'content': value,
                            'line': line_idx,
                            'col': pos,
                            'end_col': m.end(),
                        })
                    pos = m.end()
                    matched = True
                    break
            if not matched:
                pos += 1

    return tokens


def extract_function_code(code: str, start_line: int, end_line: int) -> str:
    """Extract function source code from line numbers (1-indexed)."""
    lines = code.split('\n')
    start = max(0, start_line - 1)
    end = min(len(lines), end_line)
    return '\n'.join(lines[start:end])


class VideoCompiler:
    """Compile a JSON video manifest into an MP4 file."""


# ---------------------------------------------------------------------------
# Syntax highlighting color palette (hex, FFmpeg-compatible)
# ---------------------------------------------------------------------------
TOKEN_COLORS = {
    "keyword": "#ff79c6",      # pink
    "string": "#f1fa8c",       # yellow
    "comment": "#6272a4",      # purple-gray
    "number": "#bd93f9",       # purple
    "function": "#8be9fd",     # cyan
    "class": "#ff9e64",        # orange
    "operator": "#ff79c6",     # pink
    "builtin": "#8be9fd",      # cyan
    "default": "#f8f8f2",      # white
}

PYTHON_KEYWORDS = {
    'False', 'None', 'True', 'and', 'as', 'assert', 'async', 'await',
    'break', 'class', 'continue', 'def', 'del', 'elif', 'else', 'except',
    'finally', 'for', 'from', 'global', 'if', 'import', 'in', 'is',
    'lambda', 'nonlocal', 'not', 'or', 'pass', 'raise', 'return', 'try',
    'while', 'with', 'yield',
}

PYTHON_BUILTINS = {
    'abs', 'all', 'any', 'ascii', 'bin', 'bool', 'breakpoint', 'bytearray',
    'bytes', 'callable', 'chr', 'classmethod', 'compile', 'complex', 'delattr',
    'dict', 'dir', 'divmod', 'enumerate', 'eval', 'exec', 'filter', 'float',
    'format', 'frozenset', 'getattr', 'globals', 'hasattr', 'hash', 'help',
    'hex', 'id', 'input', 'int', 'isinstance', 'issubclass', 'iter', 'len',
    'list', 'locals', 'map', 'max', 'memoryview', 'min', 'next', 'object',
    'oct', 'open', 'ord', 'pow', 'print', 'range', 'repr', 'reversed',
    'round', 'set', 'setattr', 'slice', 'sorted', 'staticmethod', 'str', 'sum',
    'super', 'tuple', 'type', 'vars', 'zip',
}


def tokenize_python(code: str) -> List[Dict[str, Any]]:
    """Tokenize Python code into highlighted tokens for FFmpeg drawtext layers."""
    tokens = []
    lines = code.split('\n')

    patterns = [
        ('comment', r'#.*$'),
        ('string', r'(?:"(?:\\.|[^"\\])*"|\'(?:\\.|[^\'\\])*\')'),
        ('keyword', r'\b(False|None|True|and|as|assert|async|await|break|class|continue|def|del|elif|else|except|finally|for|from|global|if|import|in|is|lambda|nonlocal|not|or|pass|raise|return|try|while|with|yield)\b'),
        ('builtin', r'\b(abs|all|any|ascii|bin|bool|breakpoint|bytearray|bytes|callable|chr|classmethod|compile|complex|delattr|dict|dir|divmod|enumerate|eval|exec|filter|float|format|frozenset|getattr|globals|hasattr|hash|help|hex|id|input|int|isinstance|issubclass|iter|len|list|locals|map|max|memoryview|min|next|object|oct|open|ord|pow|print|range|repr|reversed|round|set|setattr|slice|sorted|staticmethod|str|sum|super|tuple|type|vars|zip)\b'),
        ('number', r'\b\d+(?:\.\d+)?\b'),
        ('operator', r'[+\-*/%=<>&|^~!@]'),
        ('identifier', r'[a-zA-Z_]\w*'),
        ('punctuation', r'[\(\)\[\]{},.:;]'),
        ('whitespace', r'\s+'),
    ]

    compiled = [(name, re.compile(pattern, re.MULTILINE)) for name, pattern in patterns]

    for line_idx, line in enumerate(lines):
        pos = 0
        while pos < len(line):
            matched = False
            for name, pattern in compiled:
                m = pattern.match(line, pos)
                if m:
                    value = m.group(0)
                    if name != 'whitespace':
                        tokens.append({
                            'type': name,
                            'content': value,
                            'line': line_idx,
                            'col': pos,
                            'end_col': m.end(),
                        })
                    pos = m.end()
                    matched = True
                    break
            if not matched:
                pos += 1

    return tokens


def extract_function_code(code: str, start_line: int, end_line: int) -> str:
    """Extract function source code from line numbers (1-indexed)."""
    lines = code.split('\n')
    start = max(0, start_line - 1)
    end = min(len(lines), end_line)
    return '\n'.join(lines[start:end])


class VideoCompiler:
    """Compile a JSON video manifest into an MP4 file."""

    def __init__(self, manifest_path: str, ffmpeg: str = "ffmpeg",
                 rust_animate: Optional[str] = None):
        with open(manifest_path, "r", encoding="utf-8") as f:
            self.manifest = json.load(f)

        self.ffmpeg = ffmpeg
        self.rust_animate = rust_animate  # path to rust-animate-filter binary (optional)
        self.meta = self.manifest["metadata"]
        self.assets = self.manifest.get("assets", {})
        self.scenes = self.manifest["scenes"]
        self.width, self.height = self.meta["resolution"]
        self.fps = self.meta["fps"]
        self.bg_color = self.manifest.get("render", {}).get("background_color", "0x1a1a2e")

        # Asset lookup
        self._sprite_index = {s["id"]: s for s in self.assets.get("sprites", [])}

    def compile(self, output_path: str):
        """Compile the entire manifest to a single MP4."""
        print(f"[ytgen-compile] Compiling {len(self.scenes)} scenes to {output_path}")

        scene_clips = []
        audio_segments = []
        cursor = 0.0

        for i, scene in enumerate(self.scenes):
            start = scene.get("start", cursor)
            duration = scene["duration"]

            print(f"  [{i+1}/{len(self.scenes)}] Rendering scene '{scene['id']}' "
                  f"({scene['kind']}, {duration}s)")

            # 1. Render scene video (silent)
            scene_clip = self.render_scene(scene, start, duration)
            scene_clips.append(scene_clip)

            # 2. Narration audio placeholder (if narration text present)
            if scene.get("narration"):
                narration_audio = self.render_narration(scene, start, duration)
                audio_segments.append((start, narration_audio))

            cursor = start + duration

        # 3. Concatenate all scene clips
        print("  [concat] Joining scene clips...")
        silent_video = self.concat_clips(scene_clips, "silent.mp4")

        # 4. Mix narration + background music
        final_audio = self.mix_audio(audio_segments, cursor)

        # 5. Final mux
        self.final_mux(silent_video, final_audio, output_path)
        print(f"  [done] Output: {output_path}")

    # --------------------------------------------------------------------- #
    # Scene rendering
    # --------------------------------------------------------------------- #

    def render_scene(self, scene: Dict[str, Any], start: float, duration: float) -> str:
        """Render a single scene to MP4 using FFmpeg filter_complex."""
        output = f"scene_{scene['id']}.mp4"

        # Build filter chain from scene elements
        parts: List[str] = []
        parts.append("[0:v]format=yuv420p[b0]")
        current = "b0"
        input_count = 1  # background is input 0

        for elem in scene.get("elements", []):
            if elem["type"] == "background":
                # Background handled by input 0 (lavfi source)
                continue

            elif elem["type"] == "text":
                filter_str, current = self.build_drawtext(
                    elem, current, duration, input_count
                )
                parts.append(filter_str)
                input_count += 1

            elif elem["type"] == "character":
                filter_str, current = self.build_character_animation(
                    elem, input_count, duration
                )
                parts.append(filter_str)
                input_count += 1

            elif elem["type"] == "bullet_list":
                filter_str, current = self.build_bullet_list(
                    elem, current, duration, input_count
                )
                parts.append(filter_str)
                input_count += 1

            elif elem["type"] == "still_image":
                filter_str, current = self.build_still_image(
                    elem, input_count, duration
                )
                parts.append(filter_str)
                input_count += 1

            elif elem["type"] == "code_block":
                filter_str, current = self.build_code_block(
                    elem, current, duration, input_count
                )
                parts.append(filter_str)
                input_count += 1

            elif elem["type"] == "code_execution":
                filter_str, current = self.build_code_execution(
                    elem, current, duration, input_count
                )
                parts.append(filter_str)
                input_count += 1

        # Final noise + output label
        parts.append(f"[{current}]noise=alls=2:allf=t+u[final]")
        filter_complex = ",".join(parts)

        # Build FFmpeg command
        bg_filter = self.build_background(scene, duration)
        cmd = [
            self.ffmpeg, "-y", "-hide_banner", "-loglevel", "error",
            "-f", "lavfi", "-i", bg_filter,
        ]

        # Add character sprite inputs (each character sprite is a separate input)
        sprite_inputs = []
        for elem in scene.get("elements", []):
            if elem["type"] == "character":
                sprite = self.find_sprite(elem["sprite"])
                sprite_inputs.append(sprite["file"])
                cmd.extend(["-i", sprite["file"]])

        cmd.extend([
            "-filter_complex", filter_complex,
            "-map", "[final]",
            "-frames:v", str(int(duration * self.fps)),
            "-an",
            "-c:v", "libx264", "-preset", "veryfast", "-crf", "20",
            "-pix_fmt", "yuv420p", "-r", str(self.fps),
            "-movflags", "+faststart", output
        ]

        result = subprocess.run(cmd, capture_output=True, text=True)
        if result.returncode != 0:
            print(f"  [warn] FFmpeg error for scene {scene['id']}:")
            print(result.stderr[-500:])
            # Fallback: render simple color card
            return self.render_fallback_scene(scene, duration)

        return output

    def render_fallback_scene(self, scene: Dict[str, Any], duration: float) -> str:
        """Fallback: render a simple solid-color scene if FFmpeg fails."""
        output = f"scene_{scene['id']}_fallback.mp4"
        cmd = [
            self.ffmpeg, "-y", "-hide_banner", "-loglevel", "error",
            "-f", "lavfi", "-i",
            f"color=c=0x1a1a2e:s={self.width}x{self.height}:r={self.fps}:d={duration}",
            "-an", "-c:v", "libx264", "-preset", "veryfast", "-crf", "20",
            "-pix_fmt", "yuv420p", "-r", str(self.fps), output
        ]
        subprocess.run(cmd, check=True)
        return output

    # --------------------------------------------------------------------- #
    # Filter chain builders
    # --------------------------------------------------------------------- #

    def build_background(self, scene: Dict[str, Any], duration: float) -> str:
        """Build FFmpeg lavfi background source string."""
        bg = None
        for elem in scene.get("elements", []):
            if elem["type"] == "background":
                bg = elem
                break

        if not bg:
            bg = {"kind": "color", "value": "0x1a1a2e"}

        if bg.get("kind") == "gradient":
            colors = ":".join(bg.get("colors", ["0x0a0a0a", "0x1a1a2e"]))
            return (
                f"gradients=s={self.width}x{self.height}:rate={self.fps}"
                f":c0={colors}:nb_colors=4:duration={duration}"
            )
        elif bg.get("kind") == "color":
            return (
                f"color=c={bg.get('value', '0x1a1a2e')}:"
                f"s={self.width}x{self.height}:r={self.fps}:d={duration}"
            )
        else:
            return f"color=c=0x1a1a2e:s={self.width}x{self.height}:r={self.fps}:d={duration}"

    def build_drawtext(self, elem: Dict[str, Any], current_label: str,
                       duration: float, input_idx: int) -> tuple[str, str]:
        """Build drawtext filter for text elements."""
        x = self.resolve_position(elem["position"][0], self.width)
        y = self.resolve_position(elem["position"][1], self.height)

        escape = lambda s: s.replace("\\", "\\\\").replace("'", "\\'").replace(
            ":", "\\:").replace("[", "\\[").replace("]", "\\]")

        font = elem.get("font", "Arial.ttf")
        font_opt = f":fontfile='{font}'" if font else ""

        filter_str = (
            f"[{current_label}]drawtext=text='{escape(elem['content'])}':"
            f"fontcolor={elem['color']}:fontsize={elem['font_size']}:"
            f"x='{x}':y='{y}':"
            f"enable='between(t,0,{duration})'"
            f"[v{input_idx}]"
        )
        return filter_str, f"v{input_idx}"

    def build_character_animation(self, elem: Dict[str, Any],
                                  input_idx: int, duration: float) -> tuple[str, str]:
        """Build character animation filter (sprite crop + overlay).

        Slices frames from sprite sheet, selects active frame per time,
        overlays on background at position with scale.
        """
        sprite = self.find_sprite(elem["sprite"])
        frame_count = sprite["frame_count"]
        cols = sprite["columns"]
        fw = sprite["frame_w"]
        fh = sprite["frame_h"]
        anim_fps = elem.get("fps", 10)
        start_frame = elem.get("start_frame", 0)

        # Frame index expression: floor((t - start) * fps) % frame_count
        rel_t = f"t-{elem['start']}"
        if elem.get("loop", True):
            frame_idx = f"floor({rel_t}*{anim_fps})%{frame_count}"
        else:
            frame_idx = f"min(floor({rel_t}*{anim_fps}),{frame_count - 1})"

        col_expr = f"({frame_idx})%{cols}"
        row_expr = f"floor({frame_idx}/{cols})"

        scale = elem.get("scale", 1.0)

        parts = []
        # Crop individual frame from sprite sheet
        parts.append(
            f"[{input_idx}]crop={fw}:{fh}:{col_expr}*{fw}:{row_expr}*{fh}"
            f"[char{input_idx}_frame]"
        )
        # Scale
        parts.append(
            f"[char{input_idx}_frame]scale=iw*{scale}:ih*{scale}"
            f"[char{input_idx}_scaled]"
        )
        # Overlay on current background
        enable = f"between(t,{elem['start']},{elem['end']})"
        parts.append(
            f"[current][char{input_idx}_scaled]overlay="
            f"x={elem['position'][0]}:y={elem['position'][1]}:"
            f"enable='{enable}'[v{input_idx + 1}]"
        )

        # Replace [current] placeholder with actual label
        parts_str = ",".join(parts).replace("[current]", f"[{current_label}]")
        return parts_str, f"v{input_idx + 1}"

    def build_still_image(self, elem: Dict[str, Any], input_idx: int,
                          duration: float) -> tuple[str, str]:
        """Build still image filter (scale + crop + optional Ken Burns)."""
        img_path = elem.get("file", "")
        parts = []
        # Image is input `input_idx`
        parts.append(
            f"[{input_idx}]scale=iw*{self.width}/iw:ih*{self.height}/ih:"
            f"force_original_aspect_ratio=increase[img{input_idx}_scaled]"
        )
        parts.append(
            f"[img{input_idx}_scaled]crop={self.width}:{self.height}"
            f"[img{input_idx}_cropped]"
        )
        # Ken Burns if requested
        if elem.get("ken_burns"):
            parts.append(
                f"[img{input_idx}_cropped]zoompan=z='min(zoom+0.0015,1.4)':"
                f"x='iw/2-(iw/zoom/2)':y='ih/2-(ih/zoom/2)':d={int(self.fps * 60)}"
                f"[img{input_idx}_kenburns]"
            )
            final_label = f"img{input_idx}_kenburns"
        else:
            final_label = f"img{input_idx}_cropped"

        # Overlay on current background
        enable = f"between(t,{elem['start']},{elem['end']})"
        parts.append(
            f"[current][{final_label}]overlay="
            f"x='(main_w-overlay_w)/2':y='(main_h-overlay_h)/2':"
            f"enable='{enable}'[v{input_idx + 1}]"
        )

        parts_str = ",".join(parts).replace("[current]", f"[{current_label}]")
        return parts_str, f"v{input_idx + 1}"

    def build_bullet_list(self, elem: Dict[str, Any], current_label: str,
                          duration: float, input_idx: int) -> tuple[str, str]:
        """Build bullet list filter — multiple drawtext with timing."""
        parts = []
        items = elem.get("items", [])
        item_duration = elem.get("item_duration", 2.0)
        x = self.resolve_position(elem["position"][0], self.width)
        base_y = self.resolve_position(elem["position"][1], self.height)

        for i, item in enumerate(items):
            item_start = i * item_duration
            item_end = min(duration, item_start + item_duration)
            if item_start >= duration:
                break

            y = f"({base_y} + {i} * 50)"
            escape = lambda s: s.replace("\\", "\\\\").replace("'", "\\'").replace(
                ":", "\\:").replace("[", "\\[").replace("]", "\\]")

            parts.append(
                f"[{current_label}]drawtext=text='• {escape(item)}':"
                f"fontcolor=white:fontsize=32:x='{x}':y='{y}':"
                f"alpha='if(lt(t,{item_start}),0,if(lt(t,{item_start+0.5}),"
                f"(t-{item_start})/0.5,if(lt(t,{item_end-0.5}),1,"
                f"(t-{item_end})/-0.5)))':"
                f"enable='between(t,{item_start},{item_end})'"
                f"[v{input_idx + i}]"
            )
            current_label = f"v{input_idx + i}"

        return ",".join(parts), current_label

    # --------------------------------------------------------------------- #
    # Code block rendering (syntax highlighting)
    # --------------------------------------------------------------------- #

    def build_code_block(self, elem: Dict[str, Any], current_label: str,
                         duration: float, input_idx: int) -> tuple[str, str]:
        """
        Build a syntax-highlighted code block.

        Each token type (keyword, string, comment, number, function, etc.)
        gets its own drawtext layer with color highlighting. Lines are laid
        out vertically with line numbers on the left.
        """
        code = elem.get("code", "")
        font_size = elem.get("font_size", 24)
        font = elem.get("font", "C:/Windows/Fonts/arial.ttf")
        base_x = self.resolve_position(elem["position"][0], self.width)
        base_y = self.resolve_position(elem["position"][1], self.height)
        line_height = font_size + 8

        parts = []
        current = current_label
        line_idx = 0

        for line in code.split('\n'):
            if not line.strip():
                line_idx += 1
                continue

            # Line number
            parts.append(
                f"[{current}]drawtext=text='{line_idx + 1:3d}':"
                f"fontcolor=#6272a4:fontsize={font_size}:"
                f"x='({base_x} - {font_size} * 3 - 20)':y='{base_y} + {line_idx} * {line_height}':"
                f"enable='between(t,0,{duration})'"
                f"[v{input_idx + line_idx * 10}]"
            )
            current = f"v{input_idx + line_idx * 10}"

            # Tokenize and draw each token
            tokens = tokenize_python(line)
            token_x = 0
            for token in tokens:
                color = TOKEN_COLORS.get(token["type"], TOKEN_COLORS["default"])
                parts.append(
                    f"[{current}]drawtext=text='{self._escape_drawtext(token['content'])}':"
                    f"fontcolor={color}:fontsize={font_size}:fontfile='{font}':"
                    f"x='({base_x} + {token_x})':y='{base_y} + {line_idx} * {line_height}':"
                    f"enable='between(t,0,{duration})'"
                    f"[v{input_idx + line_idx * 10 + 1 + len(parts) % 1000}]"
                )
                current = f"v{input_idx + line_idx * 10 + 1 + len(parts) % 1000}"
                token_x += len(token["content"]) * font_size * 0.6

            line_idx += 1

        return ",".join(parts), current

    def build_code_execution(self, elem: Dict[str, Any], current_label: str,
                             duration: float, input_idx: int) -> tuple[str, str]:
        """
        Build code execution visualization - highlights the currently
        executing line with a background box and cursor animation.

        The code is shown line by line with the active line highlighted,
        simulating step-by-step execution.
        """
        code = elem.get("code", "")
        font_size = elem.get("font_size", 24)
        font = elem.get("font", "C:/Windows/Fonts/arial.ttf")
        base_x = self.resolve_position(elem["position"][0], self.width)
        base_y = self.resolve_position(elem["position"][1], self.height)
        line_height = font_size + 8

        parts = []
        current = current_label
        lines = code.split('\n')

        for line_idx, line in enumerate(lines):
            line_start = line_idx * (duration / len(lines)) if lines else 0
            line_end = min(duration, (line_idx + 1) * (duration / len(lines))) if lines else duration

            # Highlight background for active line
            parts.append(
                f"[{current}]drawtext=text='':"
                f"fontcolor=white:fontsize={font_size}:"
                f"x='{base_x}':y='{base_y} + {line_idx} * {line_height}':"
                f"enable='between(t,{line_start},{line_end})'"
                f"[v{input_idx + line_idx * 5}]"
            )
            current = f"v{input_idx + line_idx * 5}"

            # Draw the line text
            escape = lambda s: s.replace("\\", "\\\\").replace("'", "\\'").replace(
                ":", "\\:").replace("[", "\\[").replace("]", "\\]")
            parts.append(
                f"[{current}]drawtext=text='{escape(line)}':"
                f"fontcolor=white:fontsize={font_size}:fontfile='{font}':"
                f"x='{base_x}':y='{base_y} + {line_idx} * {line_height}':"
                f"enable='between(t,{line_start},{line_end})'"
                f"[v{input_idx + line_idx * 5 + 1}]"
            )
            current = f"v{input_idx + line_idx * 5 + 1}"

        return ",".join(parts), current

    # --------------------------------------------------------------------- #
    # Audio
    # --------------------------------------------------------------------- #

    def render_narration(self, scene: Dict[str, Any], start: float,
                         duration: float) -> str:
        """Placeholder: narration WAV generation.

        In a full integration, this calls Edge TTS / Piper / SAPI via
        ytgen-render's TTS backend. Here we create a silent WAV placeholder.
        """
        output = f"narration_{scene['id']}.wav"
        cmd = [
            self.ffmpeg, "-y", "-hide_banner", "-loglevel", "error",
            "-f", "lavfi", "-i",
            f"anullsrc=channel_layout=mono:sample_rate=44100:d={duration}",
            "-ar", "44100", "-ac", "1", "-c:a", "pcm_s16le", output
        ]
        subprocess.run(cmd, check=True, capture_output=True)
        return output

    def mix_audio(self, segments: List[tuple], total_duration: float) -> str:
        """Mix narration WAVs with background music."""
        if not segments:
            # Silence only
            output = "narration_silence.wav"
            cmd = [
                self.ffmpeg, "-y", "-hide_banner", "-loglevel", "error",
                "-f", "lavfi", "-i",
                f"anullsrc=channel_layout=stereo:sample_rate=44100:d={total_duration}",
                "-ar", "44100", "-ac", "2", "-c:a", "pcm_s16le", output
            ]
            subprocess.run(cmd, check=True, capture_output=True)
            return output

        # Build filter: delay each segment to its start time, then amix
        inputs = []
        filters = []
        for i, (start_sec, wav) in enumerate(segments):
            inputs.extend(["-i", wav])
            delay_ms = int(start_sec * 1000)
            filters.append(
                f"[{i}:a]adelay={delay_ms}|{delay_ms},apad"
                f"[aud{i}]"
            )

        all_inputs = "".join(f"[{i}:a]" for i in range(len(segments)))
        amix = f"{all_inputs}amix=inputs={len(segments)}:duration=longest[aout]"

        filter_complex = ";".join(filters + [amix])

        output = "narration_track.wav"
        cmd = [
            self.ffmpeg, "-y", "-hide_banner", "-loglevel", "error",
            *sum((["-i", s] for _, s in segments), []),
            "-filter_complex", filter_complex,
            "-map", "[aout]", "-ar", "44100", "-ac", "2",
            "-c:a", "pcm_s16le", "-t", str(total_duration), output
        ]
        subprocess.run(cmd, check=True, capture_output=True)
        return output

    # --------------------------------------------------------------------- #
    # Assembly
    # --------------------------------------------------------------------- #

    def concat_clips(self, clips: List[str], output: str) -> str:
        """Concatenate video clips using FFmpeg concat demuxer."""
        list_file = output + ".txt"
        with open(list_file, "w") as f:
            for c in clips:
                f.write(f"file '{c}'\n")
        cmd = [
            self.ffmpeg, "-y", "-hide_banner", "-loglevel", "error",
            "-f", "concat", "-safe", "0", "-i", list_file,
            "-c", "copy", output
        ]
        subprocess.run(cmd, check=True, capture_output=True)
        return output

    def final_mux(self, video: str, audio: str, output: str):
        """Mux silent video + narration audio into final MP4."""
        cmd = [
            self.ffmpeg, "-y", "-hide_banner", "-loglevel", "error",
            "-i", video, "-i", audio,
            "-c:v", "copy", "-c:a", "aac", "-b:a", "128k",
            "-shortest", "-movflags", "+faststart", output
        ]
        subprocess.run(cmd, check=True, capture_output=True)

    # --------------------------------------------------------------------- #
    # Helpers
    # --------------------------------------------------------------------- #

    def resolve_position(self, pos, dimension: int) -> str:
        """Resolve position string to pixel value expression."""
        if pos == "center":
            return f"({dimension}-text_w)/2"
        elif pos.endswith("%"):
            pct = float(pos.rstrip("%")) / 100
            return f"({dimension}*{pct})"
        else:
            return str(pos)  # Assume pixel value

    def _escape_drawtext(self, s: str) -> str:
        """Escape special characters for FFmpeg drawtext filter."""
        return s.replace("\\", "\\\\").replace("'", "\\'").replace(
            ":", "\\:").replace("[", "\\[").replace("]", "\\]")

    def find_sprite(self, sprite_id: str) -> Dict[str, Any]:
        for s in self.assets.get("sprites", []):
            if s["id"] == sprite_id:
                return s
        raise ValueError(f"Sprite not found: {sprite_id}")


def main():
    parser = argparse.ArgumentParser(
        description="Compile JSON video manifest to MP4"
    )
    parser.add_argument("manifest", help="Path to JSON manifest file")
    parser.add_argument("output", help="Output MP4 path")
    parser.add_argument("--ffmpeg", default="ffmpeg", help="FFmpeg binary path")
    parser.add_argument("--rust-animate", default=None,
                        help="Path to rust-animate-filter binary (optional)")
    args = parser.parse_args()

    compiler = VideoCompiler(args.manifest, args.ffmpeg, args.rust_animate)
    compiler.compile(args.output)


if __name__ == "__main__":
    main()
