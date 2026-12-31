use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RouteGoal {
    Latency,
    LowestLatency,
    Balanced,
    Throughput,
    Stability,
}

impl RouteGoal {
    pub fn parse(s: &str) -> Self {
        match s.to_lowercase().as_str() {
            "lowest-latency" | "lowest_latency" | "latency" => RouteGoal::Latency,
            "balanced" | "balanced-gaming" | "balanced_gaming" => RouteGoal::Balanced,
            "throughput" | "maximum-throughput" | "maximum_throughput" => RouteGoal::Throughput,
            "stability" | "most-stable" | "most_stable" => RouteGoal::Stability,
            _ => RouteGoal::Latency,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteRanking {
    pub name: String,
    pub score: u32,
    pub latency_score: u32,
    pub stability_score: u32,
    pub throughput_score: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteScore {
    pub composite: u32,
    pub latency_score: u32,
    pub stability_score: u32,
    pub throughput_score: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OptimizationResult {
    // PROTOCOL.md fields
    pub recommended_adapter: String,
    pub explanation: String,
    pub rankings: Vec<RouteRanking>,

    // PROJECT.md fields
    #[serde(default)]
    pub current_adapter: String,
    #[serde(default)]
    pub confidence_score: u32,
    #[serde(default)]
    pub scores: HashMap<String, RouteScore>,
    #[serde(default)]
    pub rationales: HashMap<String, String>,
    #[serde(default)]
    pub should_switch: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteApplyResult {
    pub success: bool,
    pub active_preferred: String,
    pub metric_assigned: u32,

    #[serde(default)]
    pub adapter_name: String,
    #[serde(default)]
    pub assigned_metric: u32,
    #[serde(default)]
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteAutoSwitchedEvent {
    pub new_adapter: String,
    pub old_adapter: String,
    pub reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timestamp: Option<u64>,
}

/// Application-specific policy routing rule configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplicationRoute {
    pub app_name: String,
    pub target_adapter: String,
    #[serde(default)]
    pub block: bool,
}

/// Result returned from applying or modifying an application routing policy rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplicationRouteResult {
    pub success: bool,
    pub app_name: String,
    pub target_adapter: String,
    pub block: bool,
    pub message: String,
}
