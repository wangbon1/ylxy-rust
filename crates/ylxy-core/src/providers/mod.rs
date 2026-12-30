use async_trait::async_trait;

use crate::error::CoreResult;
use crate::models::{Course, Exam, LightApp, NotificationItem, Score, Term, TodoItem};

pub mod mock;
pub mod ylu_web;

/// Explicit fetch outcome allowing providers to report degraded or unsupported modules
/// without silently masking errors or erasing cached data.
#[derive(Debug, Clone)]
pub enum ModuleFetch<T> {
    Data(T),
    Degraded { data: T, reason: String },
    Unsupported(String),
}

/// Unified campus data provider interface.
#[async_trait]
pub trait CampusProvider: Send + Sync {
    async fn check_session(&self) -> CoreResult<bool>;
    async fn fetch_timetable(&self) -> CoreResult<ModuleFetch<(Vec<Term>, Vec<Course>)>>;
    async fn fetch_scores(&self) -> CoreResult<ModuleFetch<Vec<Score>>>;
    async fn fetch_exams(&self) -> CoreResult<ModuleFetch<Vec<Exam>>>;
    async fn fetch_notifications(&self) -> CoreResult<Vec<NotificationItem>>;
    async fn fetch_todos(&self) -> CoreResult<Vec<TodoItem>>;
    async fn fetch_light_apps(&self) -> CoreResult<Vec<LightApp>>;
}
