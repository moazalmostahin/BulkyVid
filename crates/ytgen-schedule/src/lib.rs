//! Bulk scheduling: concurrent job execution with retries, progress events,
//! and resume support.
//!
//! Jobs are independent video renders. A semaphore caps concurrency; failed
//! jobs are retried with backoff; completed jobs are persisted so a run can be
//! resumed without redoing finished work.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use thiserror::Error;
use tokio::sync::{broadcast, Semaphore};
use tokio::task;
use uuid::Uuid;
use ytgen_model::ModelManager;
use ytgen_render::Renderer;
use ytgen_scene::{map_script_to_timeline, Script};
use ytgen_config::ModelConfig;

pub use manifest::*;
pub use state::*;

mod manifest;
mod state;

/// Outcome of a single job.
#[derive(Debug, Clone, Serialize)]
pub struct JobResult {
    pub job_id: Uuid,
    pub topic: String,
    pub status: JobStatus,
    pub output_path: Option<PathBuf>,
    pub error: Option<String>,
    pub attempts: u32,
}

/// Lifecycle status of a job.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum JobStatus {
    Queued,
    Running { started_at: DateTime<Utc> },
    Completed { output_path: String, finished_at: DateTime<Utc> },
    Failed { error: String, attempts: u32, finished_at: DateTime<Utc> },
    Retrying { attempt: u32, next_at: DateTime<Utc> },
}

/// A schedulable video job.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Job {
    pub id: Uuid,
    pub spec: VideoSpec,
    pub status: JobStatus,
    pub progress: f32,
    pub attempts: u32,
    pub created_at: DateTime<Utc>,
}

/// Events broadcast to subscribers for progress UI/logging.
#[derive(Debug, Clone, Serialize)]
pub struct JobEvent {
    pub job_id: Uuid,
    pub topic: String,
    pub status: JobStatus,
    pub progress: f32,
}

/// Errors raised by the scheduler.
#[derive(Error, Debug)]
pub enum ScheduleError {
    #[error("I/O error: {0}")]
    Io(#[source] std::io::Error),
    #[error("serialization error: {0}")]
    Serialize(#[source] serde_json::Error),
    #[error("model not found: {0}")]
    ModelNotFound(String),
    #[error("model error: {0}")]
    ModelError(#[source] ytgen_model::ModelError),
    #[error("inference error: {0}")]
    Inference(#[source] ytgen_model::ModelError),
    #[error("scene error: {0}")]
    Scene(#[source] ytgen_scene::SceneError),
    #[error("render error: {0}")]
    Render(#[source] ytgen_render::RenderError),
    #[error("task join error: {0}")]
    Join(#[source] tokio::task::JoinError),
}

/// The scheduler.
pub struct Scheduler {
    pub concurrency: usize,
    pub max_retries: u32,
    pub retry_delay_secs: u64,
    pub data_dir: PathBuf,
    event_tx: Option<broadcast::Sender<JobEvent>>,
}

impl Scheduler {
    pub fn new(data_dir: PathBuf, concurrency: usize, max_retries: u32, retry_delay_secs: u64) -> Self {
        Self {
            concurrency: concurrency.max(1),
            max_retries,
            retry_delay_secs,
            data_dir,
            event_tx: None,
        }
    }

    /// Subscribe to job progress events.
    pub fn subscribe(&mut self) -> broadcast::Receiver<JobEvent> {
        let (tx, rx) = broadcast::channel(1024);
        self.event_tx = Some(tx);
        rx
    }

    /// Run a manifest to completion, returning one result per video.
    /// Completed jobs from a previous run are skipped when `run_id` is provided
    /// and state exists.
    pub async fn run(
        &mut self,
        manifest: &Manifest,
        model_manager: &ModelManager,
        renderer: &Arc<dyn Renderer + Send + Sync>,
        run_id: Option<Uuid>,
    ) -> Result<Vec<JobResult>, ScheduleError> {
        let run_id = run_id.unwrap_or_else(Uuid::new_v4);
        let run_dir = self.data_dir.join(format!("run_{}", run_id));
        std::fs::create_dir_all(&run_dir).map_err(|e| ScheduleError::Io(e.into()))?;

        let state_path = run_dir.join("jobs.json");
        let mut jobs: HashMap<Uuid, Job> = HashMap::with_capacity(manifest.videos.len());

        // Resume: load existing state, skip completed.
        if state_path.exists() {
            let text = std::fs::read_to_string(&state_path).map_err(|e| ScheduleError::Io(e.into()))?;
            let previous: Vec<Job> = serde_json::from_str(&text).map_err(|e| ScheduleError::Serialize(e))?;
            for j in previous {
                jobs.insert(j.id, j);
            }
            tracing::info!("resumed run {} with {} jobs from state", run_id, jobs.len());
        } else {
            for spec in &manifest.videos {
                let id = Uuid::new_v4();
                jobs.insert(id, Job {
                    id,
                    spec: spec.clone(),
                    status: JobStatus::Queued,
                    progress: 0.0,
                    attempts: 0,
                    created_at: Utc::now(),
                });
            }
            persist_state(&state_path, &jobs).await?;
        }

        let queued_count = jobs.values().filter(|j| matches!(j.status, JobStatus::Queued | JobStatus::Retrying {..})).count();
        tracing::info!("scheduling {} jobs with concurrency {}", queued_count, self.concurrency);

        let sem = Arc::new(Semaphore::new(self.concurrency));
        let jobs = Arc::new(tokio::sync::Mutex::new(jobs));
        let model_manager = Arc::new(model_manager.clone());

        let mut handles = Vec::with_capacity(jobs.lock().await.len());
        let job_ids: Vec<Uuid> = jobs.lock().await.keys().copied().collect();

        for job_id in job_ids {
            let sem = sem.clone();
            let jobs = jobs.clone();
            let mm = model_manager.clone();
            let max_retries = self.max_retries;
            let retry_delay = self.retry_delay_secs;
            let state_path = state_path.clone();

            let renderer_owned = renderer.clone();
            let handle = task::spawn(async move {
                let _permit = sem.acquire().await;
                run_single_job(
                    job_id,
                    &mm,
                    &renderer_owned,
                    max_retries,
                    retry_delay,
                    &jobs,
                    &state_path,
                ).await;
            });
            handles.push(handle);
        }

        // Await all tasks concurrently so a completed task's semaphore permit
        // is released and can be acquired by a still-waiting task.
        use futures_util::future::join_all;
        join_all(handles).await;

        let final_jobs = jobs.lock().await.clone();
        let mut results = Vec::with_capacity(final_jobs.len());
        for j in final_jobs.values() {
            results.push(JobResult {
                job_id: j.id,
                topic: j.spec.topic.clone(),
                status: j.status.clone(),
                output_path: match &j.status {
                    JobStatus::Completed { output_path, .. } => Some(PathBuf::from(output_path)),
                    _ => None,
                },
                error: match &j.status {
                    JobStatus::Failed { error, .. } => Some(error.clone()),
                    _ => None,
                },
                attempts: j.attempts,
            });
        }

        Ok(results)
    }
}

/// Run a single job with retries, updating shared state after each transition.
async fn run_single_job(
    job_id: Uuid,
    model_manager: &Arc<ModelManager>,
    renderer: &Arc<dyn Renderer + Send + Sync>,
    max_retries: u32,
    retry_delay_secs: u64,
    jobs: &Arc<tokio::sync::Mutex<HashMap<Uuid, Job>>>,
    state_path: &Path,
) {
    let mut attempt = {
        let mut jl = jobs.lock().await;
        let job = match jl.get_mut(&job_id) {
            Some(j) => j,
            None => return,
        };
        if matches!(job.status, JobStatus::Completed {..}) {
            return;
        }
        job.status = JobStatus::Running { started_at: Utc::now() };
        job.progress = 0.05;
        job.attempts
    };

    // Persist the initial Running state once.
    let _unused = persist_state(state_path, &*jobs.lock().await).await;

    loop {
        let spec = {
            let jl = jobs.lock().await;
            jl.get(&job_id).unwrap().spec.clone()
        };

        tracing::info!(job_id = %job_id, topic = %spec.topic, attempt, "starting job pipeline");
        let result = run_job_pipeline(&spec, model_manager, renderer).await;
        tracing::info!(job_id = %job_id, topic = %spec.topic, attempt, ok = result.is_ok(), "pipeline finished");

        let changed = match result {
            Ok(output_path) => {
                let mut jl = jobs.lock().await;
                if let Some(job) = jl.get_mut(&job_id) {
                    job.status = JobStatus::Completed {
                        output_path: output_path.to_string_lossy().into_owned(),
                        finished_at: Utc::now(),
                    };
                    job.progress = 1.0;
                }
                tracing::info!(job_id = %job_id, topic = %spec.topic, "completed");
                return;
            }
            Err(e) => {
                attempt += 1;
                let mut jl = jobs.lock().await;
                if let Some(job) = jl.get_mut(&job_id) {
                    job.attempts = attempt;
                    if attempt <= max_retries {
                        job.status = JobStatus::Retrying {
                            attempt,
                            next_at: Utc::now() + chrono::Duration::seconds(retry_delay_secs as i64),
                        };
                        job.progress = 0.0;
                        tracing::warn!(job_id = %job_id, attempt, error = %e, "retrying");
                    } else {
                        job.status = JobStatus::Failed {
                            error: e.to_string(),
                            attempts: attempt,
                            finished_at: Utc::now(),
                        };
                        tracing::error!(job_id = %job_id, error = %e, "failed after {} attempts", attempt);
                    }
                }
                if attempt > max_retries {
                    return;
                }
                tokio::time::sleep(std::time::Duration::from_secs(retry_delay_secs)).await;
                true
            }
        };

        if changed {
            let _unused = persist_state(state_path, &*jobs.lock().await).await;
        }
    }
}

/// The per-job pipeline: resolve/download model → generate script → timeline → render.
async fn run_job_pipeline(
    spec: &VideoSpec,
    model_manager: &ModelManager,
    renderer: &Arc<dyn Renderer + Send + Sync>,
) -> Result<PathBuf, ScheduleError> {
    // 1. Resolve model config from spec.model_id.
    let model_cfg = match &spec.model_id {
        Some(id) => {
            let p = std::path::Path::new(id);
            if p.exists() {
                ModelConfig {
                    id: id.clone(),
                    source: ytgen_config::ModelSource::Local { path: p.to_path_buf() },
                    quant: "Q4_K_M".into(),
                    context_len: 2048,
                    threads: 4,
                }
            } else {
                return Err(ScheduleError::ModelNotFound(id.clone()));
            }
        }
        None => return Err(ScheduleError::ModelNotFound("<none>".into())),
    };

    // 2. Prepare (download+verify) the model.
    let token = std::env::var("HF_TOKEN").ok();
    let prepared = model_manager.prepare(&model_cfg, token.as_deref()).await
        .map_err(ScheduleError::ModelError)?;

    // 3. Generate script via LLM (blocking).
    let prompt = build_script_prompt(&spec.topic, spec.duration_sec);
    let script_json = task::spawn_blocking(move || {
        prepared.backend.generate(&prompt)
    }).await.map_err(ScheduleError::Join)?
    .map_err(ScheduleError::Inference)?;

    let script: Script = serde_json::from_str(&script_json).map_err(ScheduleError::Serialize)?;

    // 4. Map to timeline.
    let timeline = map_script_to_timeline(&script).map_err(ScheduleError::Scene)?;

    // 5. Determine output path.
    let output_dir = spec.output.as_deref().unwrap_or_else(|| Path::new("output"));
    let safe_topic: String = spec.topic.chars().filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '-').collect();
    let output_file = output_dir.join(format!("{}.mp4", safe_topic));
    std::fs::create_dir_all(output_dir).map_err(|e| ScheduleError::Io(e.into()))?;

    // 6. Render (blocking). Clone the Arc so it is 'static for spawn_blocking.
    let renderer = renderer.clone();
    let output_file_for_render = output_file.clone();
    task::spawn_blocking(move || {
        renderer.render(&timeline, &output_file_for_render)
    }).await.map_err(ScheduleError::Join)?
    .map_err(ScheduleError::Render)?;

    Ok(output_file)
}

fn build_script_prompt(topic: &str, duration_sec: f64) -> String {
    format!(
        r#"You are a YouTube scriptwriter. Write a JSON-only script for a {} second video about: {}

Output exactly this JSON schema, no markdown, no extra text:
{{
  "title": "<catchy title>",
  "voice": "<optional voice id>",
  "scenes": [
    {{"kind":"title_card","content":"<main title>","duration_sec":<seconds>,"metadata":{{"subtext":"<optional subtext>"}}}},
    {{"kind":"narration","content":"<narration text>","duration_sec":<seconds>}},
    {{"kind":"slide","content":"<slide title>","duration_sec":<seconds>,"metadata":{{"bullets":["<b1>","<b2>"]}}}},
    {{"kind":"title_card","content":"<closing title>","duration_sec":<seconds>}}
  ]
}}

Requirements:
- Total scene durations should sum to approximately {} seconds.
- Only use kinds: title_card, narration, slide, still_image, text_overlay.
- Valid JSON only.
"#,
        duration_sec, topic, duration_sec
    )
}

async fn persist_state(state_path: &Path, jobs: &HashMap<Uuid, Job>) -> Result<(), ScheduleError> {
    let list: Vec<Job> = jobs.values().cloned().collect();
    let text = serde_json::to_string_pretty(&list).map_err(ScheduleError::Serialize)?;
    std::fs::write(state_path, text).map_err(|e| ScheduleError::Io(e.into()))?;
    Ok(())
}
