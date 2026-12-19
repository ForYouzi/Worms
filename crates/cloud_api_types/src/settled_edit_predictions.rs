use std::ops::Range;
use std::path::Path;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct SettledEditPrediction {
    pub request_id: String,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub settled_editable_region: Option<String>,
    pub ts_error_count_before_prediction: usize,
    pub ts_error_count_after_prediction: usize,
    pub can_collect_data: bool,
    pub is_in_open_source_repo: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample_data: Option<SettledEditPredictionSampleData>,
    #[serde(flatten)]
    pub kept_chars: EditPredictionSettledKeptChars,
    pub example: Option<serde_json::Value>,
    pub model_version: Option<String>,
    #[serde(rename = "e2e_latency")]
    pub e2e_latency_ms: u64,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct SettledEditPredictionSampleData {
    pub repository_url: Option<String>,
    pub revision: Option<String>,
    /// Note: this is only the uncommitted diff for files in `edit_history`
    /// This is done to avoid excessive memory usage
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uncommitted_diff: Option<String>,
    pub editable_path: Arc<Path>,
    pub editable_offset_range: Range<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buffer_diagnostics: Vec<zeta_prompt::ActiveBufferDiagnostic>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub editable_context: Vec<zeta_prompt::RelatedFile>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub future_edit_history_events: Vec<Arc<zeta_prompt::Event>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub navigation_history: Vec<EditPredictionRecentFile>,
    pub edit_events_before_quiescence: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_edit_cursor_offset: Option<usize>,
}

pub const MAX_EDIT_PREDICTION_SETTLED_PER_REQUEST: usize = 32;

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct SubmitEditPredictionSettledBatchBody {
    pub predictions: Vec<SettledEditPrediction>,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct SubmitEditPredictionSettledResponse {}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct EditPredictionRecentFile {
    pub path: Arc<Path>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor_position: Option<usize>,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct EditPredictionSettledKeptChars {
    #[serde(rename = "edit_bytes_candidate_new")]
    pub candidate_new: usize,
    #[serde(rename = "edit_bytes_reference_new")]
    pub reference_new: usize,
    #[serde(rename = "edit_bytes_candidate_deleted")]
    pub candidate_deleted: usize,
    #[serde(rename = "edit_bytes_reference_deleted")]
    pub reference_deleted: usize,
    #[serde(rename = "edit_bytes_kept")]
    pub kept: usize,
    #[serde(rename = "edit_bytes_correctly_deleted")]
    pub correctly_deleted: usize,
    #[serde(rename = "edit_bytes_discarded")]
    pub discarded: usize,
    #[serde(rename = "edit_bytes_context")]
    pub context: usize,
    #[serde(rename = "edit_bytes_kept_rate")]
    pub kept_rate: f64,
    #[serde(rename = "edit_bytes_recall_rate")]
    pub recall_rate: f64,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn test_settled_edit_prediction_wire_format() {
        let prediction = SettledEditPrediction {
            request_id: "request".into(),
            settled_editable_region: None,
            ts_error_count_before_prediction: 1,
            ts_error_count_after_prediction: 0,
            can_collect_data: true,
            is_in_open_source_repo: false,
            sample_data: Some(SettledEditPredictionSampleData {
                repository_url: None,
                revision: None,
                uncommitted_diff: None,
                editable_path: Path::new("src/main.rs").into(),
                editable_offset_range: 2..5,
                buffer_diagnostics: Vec::new(),
                editable_context: Vec::new(),
                future_edit_history_events: Vec::new(),
                navigation_history: Vec::new(),
                edit_events_before_quiescence: 3,
                next_edit_cursor_offset: None,
            }),
            kept_chars: EditPredictionSettledKeptChars {
                candidate_new: 1,
                reference_new: 2,
                candidate_deleted: 3,
                reference_deleted: 4,
                kept: 5,
                correctly_deleted: 6,
                discarded: 7,
                context: 8,
                kept_rate: 0.5,
                recall_rate: 0.25,
            },
            example: None,
            model_version: None,
            e2e_latency_ms: 42,
        };
        let value = json!({
            "request_id": "request",
            "ts_error_count_before_prediction": 1,
            "ts_error_count_after_prediction": 0,
            "can_collect_data": true,
            "is_in_open_source_repo": false,
            "sample_data": {
                "repository_url": null,
                "revision": null,
                "editable_path": "src/main.rs",
                "editable_offset_range": {"start": 2, "end": 5},
                "edit_events_before_quiescence": 3,
            },
            "edit_bytes_candidate_new": 1,
            "edit_bytes_reference_new": 2,
            "edit_bytes_candidate_deleted": 3,
            "edit_bytes_reference_deleted": 4,
            "edit_bytes_kept": 5,
            "edit_bytes_correctly_deleted": 6,
            "edit_bytes_discarded": 7,
            "edit_bytes_context": 8,
            "edit_bytes_kept_rate": 0.5,
            "edit_bytes_recall_rate": 0.25,
            "example": null,
            "model_version": null,
            "e2e_latency": 42,
        });

        assert_eq!(serde_json::to_value(&prediction).unwrap(), value);
        assert_eq!(
            serde_json::from_value::<SettledEditPrediction>(value).unwrap(),
            prediction
        );
    }
}
