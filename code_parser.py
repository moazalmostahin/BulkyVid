#!/usr/bin/env python3
"""
code_parser.py — Convert source code into JSON video manifest scenes.

Implements the Code2Video concept: source code is the video script.
Each function/class becomes a scene, variables become animated elements,
and execution flow becomes the timeline.

Supported languages: Python (via ast module), with extensible lexer for
syntax highlighting via FFmpeg drawtext layers.

Usage:
    python code_parser.py my_script.py output_manifest.json
    python code_parser.py my_script.py output_manifest.json --fps 30 --width 1280 --height 720
"""

import ast
import json
import sys
import argparse
from pathlib import Path
from typing import Dict, List, Any, Optional, Tuple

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

# Python keywords for highlighting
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
    'oct', 'open', 'ord', 'pow', 'print', 'print', 'range', 'repr', 'reversed',
    'round', 'set', 'setattr', 'slice', 'sorted', 'staticmethod', 'str', 'sum',
    'super', 'tuple', 'type', 'vars', 'zip',
}


# ---------------------------------------------------------------------------
# Tokenizer for syntax highlighting (simple regex-based)
# ---------------------------------------------------------------------------
import re

def tokenize_python(code: str) -> List[Dict[str, Any]]:
    """
    Tokenize Python code into highlighted tokens for FFmpeg drawtext layers.

    Returns a list of tokens with type, content, and position info.
    Each token becomes a separate drawtext layer for syntax highlighting.
    """
    tokens = []
    lines = code.split('\n')

    # Token patterns (ordered by priority)
    patterns = [
        ('comment', r'#.*$'),
        ('string', r'(?:"(?:\\.|[^"\\])*"|\'(?:\\.|[^\'\\])*\'|\'(?:\\.|[^\'\\])*\')'),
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


# ---------------------------------------------------------------------------
# AST parser: extract functions, classes, and execution structure
# ---------------------------------------------------------------------------

def extract_code_structure(code: str) -> Dict[str, Any]:
    """
    Parse Python code into a structured representation:
    - imports
    - functions (with their bodies)
    - classes (with methods)
    - top-level statements
    """
    tree = ast.parse(code)

    structure = {
        'imports': [],
        'functions': [],
        'classes': [],
        'statements': [],
    }

    for node in ast.walk(tree):
        if isinstance(node, ast.Import):
            for alias in node.names:
                structure['imports'].append({
                    'name': alias.name,
                    'alias': alias.asname,
                    'line': node.lineno,
                })
        elif isinstance(node, ast.ImportFrom):
            structure['imports'].append({
                'name': node.module,
                'alias': None,
                'line': node.lineno,
            })
        elif isinstance(node, ast.FunctionDef):
            structure['functions'].append({
                'name': node.name,
                'args': [a.arg for a in node.args.args],
                'decorators': [d.id if isinstance(d, ast.Name) else str(d) for d in node.decorator_list],
                'line': node.lineno,
                'end_line': node.end_lineno,
                'docstring': ast.get_docstring(node),
            })
        elif isinstance(node, ast.ClassDef):
            structure['classes'].append({
                'name': node.name,
                'bases': [b.id if isinstance(b, ast.Name) else str(b) for b in node.bases],
                'decorators': [d.id if isinstance(d, ast.Name) else str(d) for d in node.decorator_list],
                'line': node.lineno,
                'end_line': node.end_lineno,
                'docstring': ast.get_docstring(node),
                'methods': [n.name for n in node.body if isinstance(n, ast.FunctionDef)],
            })
        elif isinstance(node, (ast.Assign, ast.AnnAssign, ast.Expr, ast.If, ast.For, ast.While, ast.With, ast.Try)):
            # Top-level statements (not inside functions/classes)
            if node.lineno > 1:  # Skip module-level docstring
                structure['statements'].append({
                    'type': type(node).__name__,
                    'line': node.lineno,
                })

    return structure


# ---------------------------------------------------------------------------
# Manifest generation
# ---------------------------------------------------------------------------

def code_to_manifest(
    code: str,
    output_path: str = "output.mp4",
    fps: int = 30,
    width: int = 1280,
    height: int = 720,
    theme: str = "midnight",
    voice: str = "en_US-ryan-high",
) -> Dict[str, Any]:
    """
    Convert Python source code into a JSON video manifest.

    Code2Video concept: each function/class becomes a scene, variables
    become animated elements, and execution flow becomes the timeline.
    """
    structure = extract_code_structure(code)
    tokens = tokenize_python(code)

    scenes = []
    current_time = 0.0

    # Scene 1: Title card
    scenes.append({
        "id": "scene-title",
        "kind": "title_card",
        "duration": 4,
        "start": current_time,
        "narration": f"Introducing {structure['functions'][0]['name'] if structure['functions'] else 'Code'}",
        "narration_duration": 4,
        "elements": [
            {
                "type": "background",
                "kind": "gradient",
                "colors": ["0x0f172a", "0x1e293b", "0x334155"],
                "animate": "slow_pan",
            },
            {
                "type": "text",
                "content": structure['functions'][0]['name'] if structure['functions'] else "Code",
                "font_size": 72,
                "font": "C:/Windows/Fonts/arial.ttf",
                "color": "#fbbf24",
                "position": ["center", "center"],
                "animate": "slide_in_left",
                "duration": 3,
            },
            {
                "type": "text",
                "content": "Code2Video",
                "font_size": 36,
                "font": "C:/Windows/Fonts/arial.ttf",
                "color": "#38bdf8",
                "position": ["center", "70%"],
                "animate": "fade_in",
                "duration": 2,
            },
        ],
    })
    current_time += 4

    # Scene 2: Imports (if any)
    if structure['imports']:
        import_text = "\n".join(f"import {imp['name']}" for imp in structure['imports'][:5])
        scenes.append({
            "id": "scene-imports",
            "kind": "code_block",
            "duration": 6,
            "start": current_time,
            "narration": "First, we import the required modules",
            "narration_duration": 6,
            "elements": [
                {
                    "type": "background",
                    "kind": "color",
                    "value": "0x0a0a0a",
                    "animate": "none",
                },
                {
                    "type": "code_block",
                    "code": import_text,
                    "language": "python",
                    "font_size": 32,
                    "position": ["center", "center"],
                    "animate": "fade_in",
                    "duration": 4,
                },
            ],
        })
        current_time += 6

    # Scene 3+: Each function
    for func in structure['functions']:
        func_code = extract_function_code(code, func['line'], func.get('end_line', func['line'] + 10))
        scenes.append({
            "id": f"scene-func-{func['name']}",
            "kind": "code_block",
            "duration": 8,
            "start": current_time,
            "narration": f"Function {func['name']} takes {', '.join(func['args']) if func['args'] else 'no arguments'}",
            "narration_duration": 8,
            "elements": [
                {
                    "type": "background",
                    "kind": "color",
                    "value": "0x0a0a0a",
                    "animate": "none",
                },
                {
                    "type": "text",
                    "content": f"def {func['name']}({', '.join(func['args'])})",
                    "font_size": 48,
                    "font": "C:/Windows/Fonts/arial.ttf",
                    "color": "#ff9e64",
                    "position": ["center", "15%"],
                    "animate": "slide_in_left",
                    "duration": 2,
                },
                {
                    "type": "code_block",
                    "code": func_code,
                    "language": "python",
                    "font_size": 28,
                    "position": ["center", "55%"],
                    "animate": "fade_in",
                    "duration": 5,
                },
            ],
        })
        current_time += 8

    # Scene 4+: Classes
    for cls in structure['classes']:
        scenes.append({
            "id": f"scene-class-{cls['name']}",
            "kind": "code_block",
            "duration": 8,
            "start": current_time,
            "narration": f"Class {cls['name']} with methods: {', '.join(cls['methods'])}",
            "narration_duration": 8,
            "elements": [
                {
                    "type": "background",
                    "kind": "color",
                    "value": "0x0a0a0a",
                    "animate": "none",
                },
                {
                    "type": "text",
                    "content": f"class {cls['name']}",
                    "font_size": 48,
                    "font": "C:/Windows/Fonts/arial.ttf",
                    "color": "#ff9e64",
                    "position": ["center", "15%"],
                    "animate": "slide_in_left",
                    "duration": 2,
                },
                {
                    "type": "code_block",
                    "code": f"class {cls['name']}:\n    " + "\n    ".join(cls['methods']),
                    "language": "python",
                    "font_size": 28,
                    "position": ["center", "55%"],
                    "animate": "fade_in",
                    "duration": 5,
                },
            ],
        })
        current_time += 8

    # Scene 5: Conclusion
    scenes.append({
        "id": "scene-outro",
        "kind": "title_card",
        "duration": 4,
        "start": current_time,
        "narration": "That's how it works",
        "narration_duration": 4,
        "elements": [
            {
                "type": "background",
                "kind": "gradient",
                "colors": ["0x0a0a0a", "0x000000"],
                "animate": "slow_pan",
            },
            {
                "type": "text",
                "content": "Code Execution Complete",
                "font_size": 64,
                "font": "C:/Windows/Fonts/arial.ttf",
                "color": "#50fa7b",
                "position": ["center", "center"],
                "animate": "fade_in",
                "duration": 3,
            },
        ],
    })
    current_time += 4

    manifest = {
        "$schema": "ytgen-video-v1.json",
        "metadata": {
            "title": "Code Execution",
            "description": "Auto-generated from source code",
            "duration": current_time,
            "format": "short",
            "resolution": [width, height],
            "fps": fps,
            "theme": theme,
            "voice": voice,
        },
        "assets": {
            "images": [],
            "audio": [],
            "fonts": ["C:/Windows/Fonts/arial.ttf"],
            "sprites": [],
        },
        "scenes": scenes,
        "output": {
            "format": "mp4",
            "codec": "h264",
            "crf": 20,
            "preset": "veryfast",
            "pix_fmt": "yuv420p",
            "faststart": True,
        },
    }

    return manifest


def extract_function_code(code: str, start_line: int, end_line: int) -> str:
    """Extract function source code from line numbers."""
    lines = code.split('\n')
    # AST line numbers are 1-indexed
    start = max(0, start_line - 1)
    end = min(len(lines), end_line)
    return '\n'.join(lines[start:end])


def generate_manifest_from_file(
    input_path: str,
    output_path: str = "manifest.json",
    fps: int = 30,
    width: int = 1280,
    height: int = 720,
    theme: str = "midnight",
    voice: str = "en_US-ryan-high",
) -> str:
    """Read a source code file and generate a JSON video manifest."""
    with open(input_path, 'r', encoding='utf-8') as f:
        code = f.read()

    manifest = code_to_manifest(
        code=code,
        output_path=output_path,
        fps=fps,
        width=width,
        height=height,
        theme=theme,
        voice=voice,
    )

    with open(output_path, 'w', encoding='utf-8') as f:
        json.dump(manifest, f, indent=2)

    print(f"[code_parser] Manifest written to {output_path}")
    print(f"[code_parser] Scenes: {len(manifest['scenes'])}")
    print(f"[code_parser] Duration: {manifest['metadata']['duration']}s")

    return output_path


if __name__ == "__main__":
    parser = argparse.ArgumentParser(
        description="Convert source code to JSON video manifest (Code2Video)"
    )
    parser.add_argument("input", help="Input source code file (Python)")
    parser.add_argument("output", help="Output JSON manifest path")
    parser.add_argument("--fps", type=int, default=30, help="Output FPS")
    parser.add_argument("--width", type=int, default=1280, help="Output width")
    parser.add_argument("--height", type=int, default=720, help="Output height")
    parser.add_argument("--theme", default="midnight", help="Video theme")
    parser.add_argument("--voice", default="en_US-ryan-high", help="TTS voice")

    args = parser.parse_args()
    generate_manifest_from_file(
        input_path=args.input,
        output_path=args.output,
        fps=args.fps,
        width=args.width,
        height=args.height,
        theme=args.theme,
        voice=args.voice,
    )
