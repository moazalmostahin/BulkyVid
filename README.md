<div align="center">
  
<p align="center">
  <img src="[https://i.ibb.co/NdcX02sV/logo.png](https://ibb.co.com/zhpMBTCR)" width="140"/>
</p>
# BulkyVid

**CPU-first, zero-VRAM bulk YouTube code-to-video engine powered by local & remote GGUF models.**

[![Python 3.11+](https://img.shields.io/badge/python-3.11%2B-3776AB?logo=python&logoColor=white)](pyproject.toml)
[![Zero GPU VRAM](https://img.shields.io/badge/GPU_VRAM-0_GB_Required-10B981)](src/yt_gguf_studio/autoconfig/optimizer.py)
[![GGUF v1/v2/v3](https://img.shields.io/badge/GGUF-v1%20%7C%20v2%20%7C%20v3-F59E0B)](src/yt_gguf_studio/models/gguf_inspector.py)
[![Video Engine](https://img.shields.io/badge/PyAV-H.264%20%2B%20AAC-38BDF8)](src/yt_gguf_studio/video/compositor.py)
[![CLI + API](https://img.shields.io/badge/Interface-Typer_CLI_%7C_FastAPI-818CF8)](src/yt_gguf_studio/cli.py)
[![Tests](https://img.shields.io/badge/pytest-18%20passed-22C55E)](tests/)

*Generate complete, YouTube-ready videos — MP4, thumbnails, synced captions, chapters, and SEO metadata — on ordinary CPU hardware without pixel diffusion or GPU bottlenecks.*

[Features](#-why-bulkyvid) · [Architecture](#-architecture) · [Quickstart](#-quickstart) · [Model Sources](#-model-sources--uris) · [Code-to-Video DSL](#-code-to-video-dsl) · [Bulk Processing](#-bulk-batch-processing) · [REST API](#-fastapi-control-plane) · [Extending](#-modularity--plugin-extensibility) · [Benchmarks](#-benchmarks)

</div>

---

## 🖥️ Studio Demo & Screenshots

A complete click-through of the **BulkyVid / YT Bulk Studio** local web studio — paste a batch of topics, tune format, voice and visuals, watch renders stream through the queue, preview the finished MP4 in-app, and manage local GGUF engines. Everything shown runs **fully on CPU** (Windows · i7-11700 8C/16T · 16 GB RAM · Qwen2.5-7B-Instruct Q4_K_M).

[![YT Bulk Studio — 24-second animated walkthrough](docs/demo/bulkyvid-gui-tour.gif)](docs/demo/bulkyvid-gui-tour.mp4)

<p align="center">
  <a href="docs/demo/bulkyvid-gui-tour.mp4"><strong>▶ Watch the full 102-second HD screen recording (1920×1080 · MP4 · 9.8 MB)</strong></a>
</p>

> The GIF above is a compressed 24-second preview — click it (or the link) for the full 102 s tour: **Dashboard → Studio → Render Queue → in-app video preview → Scenes / Script → Engines → Settings**.

### 📊 Dashboard — hardware-aware overview, queue stats and setup checklist

![BulkyVid Studio dashboard](docs/screenshots/dashboard.png)

### ✍️ Studio — 1–50 topics per batch, format / duration / style, voices, themes and LLM routing

![Studio batch composer](docs/screenshots/studio.png)

### 🗂️ Render queue — live status, filters, retries and one-click MP4 / thumbnail / script

![Render queue with finished videos](docs/screenshots/queue.png)

### 🎬 Job details — preview the rendered Short, inspect metadata and download every asset

![Job detail modal with in-app video preview](docs/screenshots/job-detail.png)

### ⚙️ Engines — auto-configured llama.cpp runtime, GGUF model catalog and hosted endpoints

![Engines and hardware auto-configuration](docs/screenshots/engines.png)

### 🛠️ Settings — studio defaults, CPU rendering / performance tuning and YouTube OAuth

![Settings page](docs/screenshots/settings.png)

<details>
<summary><strong>📸 More screens — scene breakdown, engine logs, GGUF catalog &amp; YouTube setup</strong></summary>

<br/>

**Scene-by-scene breakdown** — narration, captions, motion type and render engine per scene:

![Scenes tab with narration and captions](docs/screenshots/job-scenes.png)

**Local GGUF engine** — llama-server health, PID / port, launch arguments and live logs:

![Local engine status and logs](docs/screenshots/engines-local.png)

**GGUF model catalog** — curated Qwen2.5 tiers, custom local files and direct Hugging Face / URL downloads:

![GGUF model catalog and custom download](docs/screenshots/engines-models.png)

**YouTube publishing** — OAuth client, default privacy, category, tags and made-for-kids flag:

![YouTube publishing settings](docs/screenshots/settings-youtube.png)

</details>

> 🧩 **About these screens:** they show **YT Bulk Studio**, the optional local web app — the Node.js reference implementation of this pipeline, maintained in the separate `yt-bulk-studio/` project. The Python engine documented below is operated through the `ytgen` CLI and the FastAPI control plane.

---

## ⚡ Why BulkyVid?

Traditional AI video pipelines synthesize frames pixel-by-pixel using diffusion models — requiring 16–48 GB of GPU VRAM, producing blurry on-screen text and code, and stalling under bulk workloads.

**BulkyVid** (`yt-gguf-studio`, CLI: `ytgen`) takes a **code-to-video** approach:

1. A quantized **GGUF model** (local, Hugging Face, Kaggle/`keggal`, or personal HTTP endpoint) plans a compact, grammar-constrained JSON **`VideoBlueprint`** — *never raw pixels*.
2. **Audio-first CPU TTS** (`piper`, `espeak-ng`, or built-in NumPy cadence synth) locks scene durations and word timings to narration, mixing a ducked procedural ambient pad + transition chimes.
3. A **streaming vector compositor** compiles declarative scenes (code walkthroughs, animated charts, comparisons, timelines, kinetic bullets, and AST-sandboxed procedural Python) directly into **H.264/AAC MP4** via PyAV with **O(1) frame memory**.
4. A **two-stage pipelined orchestrator** keeps **one** warm `mmap`-backed GGUF planner loaded while parallel CPU workers render and package full YouTube upload bundles concurrently with **SQLite WAL checkpoints**.

| Capability | Pixel Diffusion Pipelines | Unoptimized FP16 LLM | **BulkyVid (GGUF + Code-to-Video)** |
| :--- | :---: | :---: | :---: |
| **GPU VRAM Required** | 16–48 GB | 12–24+ GB | **0 GB (Pure CPU + `mmap`)** |
| **On-Screen Text & Code** | Often garbled/blurry | N/A | **Vector-crisp + Pygments syntax highlighting** |
| **Frame Memory Footprint** | High (full frame buffers) | N/A | **O(1) streaming to PyAV (`+faststart`)** |
| **Crash Recovery (Bulk)** | Usually restarts from scratch | Manual | **SQLite WAL checkpoint/resume** |
| **YouTube Assets Output** | Raw silent video | Text script only | **MP4 + `1280x720` thumbnail + SRT/VTT + chapters JSON** |

---

## 🏗 Architecture

```mermaid
flowchart LR
    subgraph Sources["Model Sources"]
        L["Local Path / Dir"]
        HF["Hugging Face Hub (hf://)"]
        KG["Kaggle Models & Datasets (kaggle:// | keggal://)"]
        HTTP["Personal HTTP/S3 (http:// | personal://)"]
    end

    subgraph Control["Inspection & AutoConfig"]
        INS["GGUF v1/v2/v3 Inspector (Local & HTTP Range)"]
        HW["Hardware & Cgroup Profiler (Cores, SIMD, 0-VRAM)"]
        OPT["AutoConfigEngine (Quant, Threads, KV, Workers)"]
    end

    subgraph Stage1["Stage 1: Warm GGUF Planner"]
        LLM["InferenceBackend (llama.cpp CPU / server / synth)"]
        BP["Validated VideoBlueprint (Pydantic v2 + GBNF JSON)"]
    end

    subgraph Stage2["Stage 2: Parallel CPU Render Pool"]
        TTS["AudioTimeline (Piper / espeak-ng / Synth + Ducking)"]
        REN["SceneRenderer (Vector / PythonSandbox / HTML)"]
        ENC["StreamingMp4Encoder (PyAV libx264 + AAC)"]
        PKG["YouTube Packager (MP4, PNG, SRT/VTT, JSON)"]
    end

    DB[("SQLite WAL Checkpoint Store")]

    Sources --> INS --> OPT
    HW --> OPT
    OPT --> LLM --> BP
    BP <--> DB
    BP --> TTS --> REN --> ENC --> PKG
    PKG --> DB
```

### Key Architectural Highlights
- **Zero-VRAM Guarantee**: Enforces `n_gpu_layers=0` with `use_mmap=True` so weights stream through the OS page cache rather than requiring GPU memory or copying tensors redundantly.
- **Pre-Download Remote GGUF Inspection**: Reads GGUF v1/v2/v3 headers via HTTP `Range` requests *before* downloading multi-GB files, computing architecture, quantization tier, KV cache bytes, and peak RSS estimates.
- **Cgroup-Aware Auto-Configuration**: Probes physical vs logical CPU cores, SIMD instruction sets (`AVX-512`, `AVX2+FMA`, `ARM NEON`), `/proc/meminfo`, and container cgroup v1/v2 memory/CPU quotas to size threads, context length, KV quantization (`q8_0`/`f16`), and worker pool concurrency automatically.
- **Two-Stage Producer–Consumer Bulk Execution**: Shares a single warm GGUF planner across a batch, dispatches validated blueprints immediately into a `ProcessPoolExecutor` of CPU render workers, and unloads model weights once planning completes so OS page cache favors video encoding.

---

## 🚀 Quickstart

### 1. Prerequisites
- **Python 3.11+**
- **Optional offline voiceover**: `espeak-ng` (fast CPU speech) or `piper` (neural ONNX CPU voice)
  ```bash
  # Ubuntu / Debian
  sudo apt-get update && sudo apt-get install -y espeak-ng
  ```
- *No separate `ffmpeg` binary is required* — media muxing and encoding run through **PyAV** (`libx264` + `aac`).

### 2. Install

```bash
git clone https://github.com/moazalmostahin/BulkyVid.git
cd BulkyVid

# Core package + CLI (`ytgen`) + dev tools
pip install -e ".[dev]"

# CPU-optimized llama-cpp-python (prebuilt zero-CUDA wheel)
pip install --extra-index-url https://abetlen.github.io/llama-cpp-python/whl/cpu llama-cpp-python

# Optional: HTML5/CSS3/SVG Playwright renderer
pip install -e ".[browser]" && playwright install chromium
```

### 3. Inspect Host Hardware & Auto-Config Plan

```bash
ytgen inspect-hw
ytgen inspect-hw --aspect 9:16
```

### 4. Inspect a Local or Remote GGUF Model (No Full Download)

```bash
# Local file
ytgen inspect-gguf /path/to/model-Q4_K_M.gguf

# Remote HTTP(S) / Hugging Face direct URL (HTTP Range header probe)
ytgen inspect-gguf https://huggingface.co/Qwen/Qwen2.5-0.5B-Instruct-GGUF/resolve/main/qwen2.5-0.5b-instruct-q4_k_m.gguf
```

### 5. Generate Your First YouTube Video

```bash
# Fast zero-weight code-to-video run (uses `script_synth` blueprint generator)
ytgen generate \
  --topic "How GGUF mmap Eliminates GPU VRAM" \
  --aspect 16:9 \
  --theme cyber_dark \
  --out ./output

# Vertical YouTube Short (9:16)
ytgen generate \
  --topic "Streaming O(1) Memory Video Encoding in Python" \
  --aspect 9:16 \
  --theme midnight_indigo \
  --out ./output

# Powered by a GGUF model from Hugging Face (auto-downloaded & cached)
ytgen generate \
  --topic "Zero-VRAM CPU Video Generation with GGUF" \
  --model hf://Qwen/Qwen2.5-0.5B-Instruct-GGUF:qwen2.5-0.5b-instruct-q4_k_m.gguf \
  --backend llamacpp \
  --out ./output
```

### 6. Run a Bulk Batch

```bash
ytgen batch configs/sample_batch.yaml --out ./output
```

---

## 🧠 Model Sources & URIs

`ModelManager` automatically resolves models across local storage and personal or public remote hosts, verifies integrity, selects the best quantization fitting your RAM budget, and tracks disk usage in an **LRU cache** (`ModelCacheManager`).

| Source | Accepted URI Formats | Auth / Notes |
| :--- | :--- | :--- |
| **Local Filesystem** | `/path/model-Q4_K_M.gguf`<br/>`local:///path/models_dir`<br/>`file:///path/models_dir` | Directories auto-rank `.gguf` files (including multi-part shards) by RAM budget & preferred quant order. |
| **Hugging Face Hub** | `hf://owner/repo`<br/>`hf://owner/repo:file.gguf@rev`<br/>`https://huggingface.co/owner/repo/resolve/main/file.gguf` | Supports private personal repos via `HF_TOKEN` and split shard groups (`-00001-of-00002.gguf`). |
| **Kaggle / Keggal** | `kaggle://owner/model/framework/variation[:file.gguf]`<br/>`keggal://owner/model/framework/variation`<br/>`kaggle://dataset:owner/dataset-slug[:file.gguf]` | Uses `kagglehub` (`KAGGLE_USERNAME` / `KAGGLE_KEY` or `~/.kaggle/kaggle.json`). Includes `keggal://` alias. |
| **Personal HTTP(S) / S3** | `https://models.example.com/model-Q4_K_M.gguf`<br/>`personal://models.example.com/model.gguf#sha256=<hex>` | Bearer auth via `PERSONAL_MODEL_TOKEN`, HTTP `Range` pre-check & resumable `.part` downloads, optional SHA-256 verification. |
| **Remote `llama-server`** | `http://127.0.0.1:8080/v1/chat/completions` (`--backend llama_server`) | Connects to any self-hosted `llama-server` or OpenAI-compatible GGUF endpoint with structured JSON schema decoding. |

### Environment Variables

| Variable | Purpose | Default |
| :--- | :--- | :--- |
| `YT_GGUF_HOME` | Base directory for model cache & SQLite checkpoint DB | `~/.cache/yt_gguf_studio` |
| `HF_TOKEN` | Hugging Face token for private/gated repos | *unset* |
| `KAGGLE_USERNAME` / `KAGGLE_KEY` | Kaggle API credentials | *unset* |
| `PERSONAL_MODEL_TOKEN` | Bearer token for personal HTTP/S3 GGUF endpoints | *unset* |
| `LLAMA_SERVER_URL` | Endpoint URL for `llama_server` backend | `http://127.0.0.1:8080/v1/chat/completions` |
| `LLAMA_SERVER_API_KEY` | Optional API key for `llama-server` | *unset* |
| `PIPER_MODEL_PATH` | Path to a local `.onnx` voice model for Piper neural CPU TTS | *unset* |

---

## ⚙️ Auto-Configuration Engine

[`AutoConfigEngine`](src/yt_gguf_studio/autoconfig/optimizer.py) adapts every execution parameter dynamically from host telemetry and GGUF header metadata:

| Usable RAM Tier | Preferred Quant Order | KV Cache | Context Tuning |
| :--- | :--- | :---: | :--- |
| **≥ 24 GiB** | `Q5_K_M`, `Q4_K_M`, `Q5_K_S`, `Q4_K_S`, `IQ4_XS`, `Q3_K_M`, `Q8_0` | `f16` | Up to model max (default `4096`), auto-halved if peak RSS exceeds budget |
| **9–24 GiB** | `Q4_K_M`, `IQ4_XS`, `Q4_K_S`, `Q4_0`, `Q3_K_M`, `Q3_K_S`, `Q2_K` | `q8_0` | Up to model max (default `4096`), guarded by headroom |
| **< 9 GiB** | `Q3_K_S`, `Q2_K`, `IQ2_XS`, `Q3_K_M`, `Q4_K_S`, `Q4_0` | `q8_0` | Aggressively scaled down to `1024` minimum to prevent OOM |

- **SIMD-tuned `n_batch`**: `512` (`AVX-512`), `256` (`AVX2` / `NEON`), `128` (generic).
- **Thread pinning**: `n_threads` matches physical cores (avoiding SMT contention); `n_threads_batch` scales up to logical quota.
- **Worker sizing**: Bounds Stage 2 render workers by both remaining RAM budget (`450 MiB/worker` estimate) and physical cores (up to 6 workers), dividing encoder threads cleanly (`encoder_threads = max(1, eff_cores // render_workers)`).

---

## 🎬 Code-to-Video DSL

BulkyVid compiles structured Pydantic v2 **`VideoBlueprint`** specs into motion graphics with zero pixel synthesis.

### Scene Visual Primitives (`visual_type`)

| Primitive | What It Renders |
| :--- | :--- |
| `title_hook` | Centered opening hook, animated accent underline, subtitle, and audio equalizer motif |
| `kinetic_bullets` | Staggered reveal cards with numbered pills and active-item focus border |
| `code_walkthrough` | macOS-chrome IDE window with **Pygments** syntax highlighting, auto-fitted font scaling (including `9:16`), and dynamic line highlighting |
| `data_chart` | Animated vector horizontal **bar** and **line** charts synced to narration progress |
| `comparison_split` | Side-by-side (`16:9`) or stacked (`9:16`) Before/After comparison panels |
| `timeline_steps` | Animated vertical node-and-connector architecture workflow |
| `procedural_code` | AST-validated safe Python sandbox executing `def render_scene(canvas, t, progress):` |
| `outro_cta` | Spring-eased call-to-action card with subscribe badge and takeaway links |

### Built-In Themes
`cyber_dark` · `midnight_indigo` · `emerald_terminal` · `amber_studio` · `clean_light`

### Renderers
- **`native_vector`** *(default)*: Direct Pillow RGB-buffer rendering with `"RGBA"` draw mode, cached backdrop/code cards, and streaming PyAV `libx264` + `aac` encoding (`+faststart`).
- **`html_motion`**: Compiles blueprints into deterministic HTML5/CSS3/SVG documents driven by `window.__seekTo(t)` in headless Chromium via Playwright.

### Sandboxed Procedural Python Example
Forbidden AST nodes (`import`, `with`, `global`), dunder accesses (`__class__`), and unsafe builtins (`open`, `eval`, `exec`) raise `SandboxViolationError` before execution:

```python
def render_scene(canvas, t, progress):
    cx, cy = canvas.width * 0.5, canvas.height * 0.48
    for i in range(5):
        angle = t * 1.8 + i * (2 * pi / 5)
        px = cx + cos(angle) * 140
        py = cy + sin(angle) * 70
        canvas.circle(px, py, 24, fill=(56, 189, 248, 230))
        canvas.line(cx, cy, px, py, width=3)
    canvas.progress_bar(120, canvas.height - 180, canvas.width - 240, 18, progress)
```

### YouTube Upload Bundle Output
Every finished job produces a self-contained directory ready for upload:

```text
output/001-zero-vram-gguf/
├── video.mp4               # H.264 (yuv420p) + AAC stereo (48 kHz, +faststart)
├── thumbnail.png           # 1280x720 auto-fitted high-CTR thumbnail
├── captions.srt            # Word-timed SubRip captions
├── captions.vtt            # WebVTT captions
├── youtube_metadata.json   # Title, SEO description, tags, category, and exact chapter timestamps
└── blueprint.json          # Reproducible VideoBlueprint snapshot
```

---

## 📦 Bulk Batch Processing

BulkyVid loads topic queues from **`.yaml` / `.yml`**, **`.json`**, **`.jsonl`**, or **`.csv`**.

```yaml
# configs/sample_batch.yaml
jobs:
  - job_id: "001-zero-vram-gguf"
    topic: "How GGUF Quantization Runs 7B LLMs Without GPU VRAM"
    audience: "AI engineers and indie builders"
    channel_style: "tech_explainer"      # tech_explainer | youtube_short | code_tutorial | data_breakdown
    aspect_ratio: "16:9"                 # 16:9 | 9:16
    theme: "cyber_dark"
    duration_target_sec: 35

  - job_id: "003-shorts-cpu-streaming"
    topic: "Streaming O(1) Memory Video Encoding in Python"
    audience: "Python backend engineers"
    channel_style: "youtube_short"
    aspect_ratio: "9:16"
    theme: "midnight_indigo"
    duration_target_sec: 25
```

```bash
# Run with automatic CPU worker tuning & SQLite WAL resume enabled
ytgen batch configs/sample_batch.yaml --batch-id my-batch --out ./output

# Override worker count or force fresh re-generation
ytgen batch configs/sample_batch.yaml --workers 2 --no-resume --out ./output

# Run batch against a local or remote GGUF model
ytgen batch configs/sample_batch.yaml \
  --model kaggle://owner/model/gguf/default \
  --backend llamacpp \
  --out ./output
```

**Idempotent Resume & Fault Isolation**:
- `completed` jobs with an existing `video.mp4` are skipped instantly on re-run.
- `planned` jobs reuse their saved `blueprint.json` from SQLite without re-running GGUF inference.
- A malformed completion or single-job failure is isolated and recorded as `failed` without aborting the rest of the batch.

---

## 🌐 FastAPI Control Plane

Launch the optional REST server for remote job submission and hardware telemetry:

```bash
ytgen serve --host 127.0.0.1 --port 8000
```

| Method & Path | Description |
| :--- | :--- |
| `GET /health` | Liveness probe (`{"status": "ok"}`) |
| `GET /hardware` | Live CPU, SIMD, RAM, 0-VRAM status, and computed `ExecutionPlan` |
| `POST /jobs/batch` | Queue an asynchronous bulk batch job (`BatchSubmitRequest`) |
| `GET /batches/{batch_id}` | Poll per-job status, durations, output directories, and errors from SQLite |

```bash
curl -X POST http://127.0.0.1:8000/jobs/batch \
  -H "Content-Type: application/json" \
  -d '{
    "batch_id": "api-demo",
    "backend_name": "script_synth",
    "jobs": [
      {"job_id": "demo-1", "topic": "GGUF CPU Inference", "aspect_ratio": "16:9", "theme": "cyber_dark"}
    ]
  }'
```

---

## 🧩 Modularity & Plugin Extensibility

All four core subsystems register via lightweight, lazy-loaded registries in [`src/yt_gguf_studio/core/registry.py`](src/yt_gguf_studio/core/registry.py):

| Registry | Built-In Plugins | Contract |
| :--- | :--- | :--- |
| `model_provider_registry` | `local`, `huggingface`, `kaggle`, `remote_http` | `ModelSourceProvider` |
| `inference_backend_registry` | `llamacpp`, `llama_server`, `script_synth` | `InferenceBackend` |
| `scene_renderer_registry` | `native_vector`, `html_motion` | `SceneRenderer` |
| `tts_provider_registry` | `piper`, `espeak`, `synth` | `TtsProvider` |

Add a new model host, inference format (e.g., ONNX/OpenVINO), renderer (e.g., Manim), or TTS engine in one class:

```python
from yt_gguf_studio.core.contracts import ModelArtifact, ModelSourceProvider
from yt_gguf_studio.core.registry import model_provider_registry

@model_provider_registry.register("s3")
class S3ModelProvider(ModelSourceProvider):
    scheme = "s3"

    def can_handle(self, uri: str) -> bool:
        return uri.lower().startswith("s3://")

    def resolve(self, uri: str, *, ram_budget_bytes=None, preferred_quants=None, token=None) -> ModelArtifact:
        # Fetch from bucket into local cache and return ModelArtifact
        ...
```

---

## 📊 Benchmarks

Measured on a **CPU-only Linux VM** (`Intel Xeon @ 2.30 GHz`, 4 physical / 4 logical cores, `AVX2+FMA`, `14.69 GiB` usable RAM, **`0 B` GPU VRAM**) running `ytgen batch configs/sample_batch.yaml` (3 videos, `espeak-ng` TTS, `script_synth` backend, `veryfast` H.264 preset):

| Job ID | Format | Video Duration | Render Time | MP4 Size |
| :--- | :---: | :---: | :---: | :---: |
| `001-zero-vram-gguf` | `1280x720` (`16:9`) | `67.2s` | `64.98s` | `2.8 MiB` |
| `002-code-to-video-pipeline` | `1280x720` (`16:9`) | `65.6s` | `63.86s` | `2.7 MiB` |
| `003-shorts-cpu-streaming` | `720x1280` (`9:16`) | `53.5s` | `50.58s` | `2.2 MiB` |
| **Total (Parallel Pool)** | **3 Bundles** | **`186.3s`** | **`65.12s` wall (~`2.86×` real-time)** | **`7.7 MiB` total** |

*Note: When using neural GGUF planning (`--backend llamacpp`), model load and JSON generation time depend on model parameter count and quantization (e.g., `Qwen2.5-0.5B-Instruct-Q4_K_M` loads in ~`0.7s` via `mmap` with `~0.79 GiB` estimated peak RAM at `n_ctx=4096, kv=q8_0`).*

---

## 🗂 Project Structure

```text
BulkyVid/
├── configs/
│   └── sample_batch.yaml          # Multi-aspect example batch manifest
├── src/yt_gguf_studio/
│   ├── cli.py                     # Typer + Rich CLI (`ytgen`)
│   ├── config.py                  # StudioConfig & env var defaults
│   ├── core/                      # Contracts, exceptions, lazy plugin registries
│   ├── autoconfig/                # Hardware/cgroup profiler & AutoConfigEngine
│   ├── models/                    # GGUF binary inspector, LRU cache & ModelManager
│   │   └── providers/             # local, huggingface, kaggle/keggal, remote_http
│   ├── inference/                 # VideoBlueprint DSL, prompts & BlueprintPlanner
│   │   └── backends/              # llamacpp_cpu, llama_server, script_synth
│   ├── audio/                     # Caption cues (SRT/VTT), ambient ducking mixer
│   │   └── tts/                   # piper, espeak-ng, procedural synth
│   ├── video/                     # Themes, easing, charts, syntax cards, thumbnail, PyAV encoder
│   │   └── renderers/             # native_vector, python_sandbox (AST), html_motion
│   ├── packaging/                 # YouTube upload bundle assembler
│   ├── batch/                     # YAML/JSON/JSONL/CSV loader, SQLite WAL store & orchestrator
│   └── server/                    # FastAPI control plane
├── tests/                         # 18 pytest unit & integration tests
└── pyproject.toml                 # Package metadata, optional extras & `ytgen` entrypoint
```

---

## 🧪 Testing

```bash
python3 -m pytest -v
```

Covers hardware & cgroup auto-config tiers, OOM RAM budget guardrails, local and HTTP `Range` GGUF header parsing, `local`/`huggingface`/`kaggle`/`keggal`/personal HTTP providers, SHA-256 verification & LRU cache eviction, `llama.cpp` zero-VRAM/`mmap`/`q8_0` KV wiring, AST sandbox security, full `16:9` & `9:16` H.264/AAC MP4 + YouTube bundle generation, `ProcessPoolExecutor` bulk batch checkpoint/resume & fault isolation, and FastAPI endpoints (`18/18` passing).

---

## 🗺 Roadmap

- [ ] YouTube Data API v3 upload plugin consuming `youtube_metadata.json` + `captions.srt`
- [ ] Optional Manim mathematical-animation `SceneRenderer` plugin
- [ ] Native `ONNX` / `OpenVINO` inference backend plugins
- [ ] Pre-packaged Docker image with `espeak-ng` and CPU `llama-cpp-python`
- [ ] Richer thumbnail templates & dynamic background motifs
- [ ] `git` CI workflow running `pytest` on every push

---

## CLI Command Reference

```text
ytgen inspect-hw [--aspect 16:9|9:16]
ytgen inspect-gguf <local_path | http(s)_url>
ytgen generate --topic TEXT [--model URI] [--backend auto|llamacpp|llama_server|script_synth]
               [--aspect 16:9|9:16] [--theme NAME] [--renderer native_vector|html_motion]
               [--tts auto|piper|espeak|synth] [--out DIR]
ytgen batch <manifest.yaml|json|jsonl|csv> [--model URI] [--backend ...]
            [--batch-id ID] [--out DIR] [--workers N] [--resume|--no-resume]
ytgen serve [--host 127.0.0.1] [--port 8000]
```
