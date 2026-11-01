use std::collections::BTreeMap;
use std::fmt;

use serde_json::{json, Value};

#[derive(Debug)]
pub struct EvaluationError(String);

impl fmt::Display for EvaluationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for EvaluationError {}

#[derive(Default)]
struct Group {
    count: u64,
    correct: u64,
    squared_error: f64,
    // Exact confidence values are grouped together. This is an empirical
    // calibration measure, and sparse groups can give misleading estimates.
    confidence_groups: BTreeMap<u64, (f64, u64, u64)>,
}

pub fn summarize(input: Value) -> Result<Value, EvaluationError> {
    let fail = |message: &str| EvaluationError(message.to_owned());
    if input.get("schema_version").and_then(Value::as_u64) != Some(1) {
        return Err(fail("expected schema_version 1"));
    }
    let records = input
        .get("results")
        .and_then(Value::as_array)
        .ok_or_else(|| fail("expected a results array"))?;
    let mut groups: BTreeMap<&str, Group> = BTreeMap::new();
    for (index, record) in records.iter().enumerate() {
        let field = |key: &str| {
            record
                .get(key)
                .and_then(Value::as_str)
                .ok_or_else(|| EvaluationError(format!("result {index}: {key} must be a string")))
        };
        let variant = field("variant")?;
        let correct = field("expected")? == field("predicted")?;
        let group = groups.entry(variant).or_default();
        group.count += 1;
        group.correct += u64::from(correct);
        if let Some(value) = record.get("confidence").filter(|v| !v.is_null()) {
            let confidence = value
                .as_f64()
                .filter(|x| x.is_finite() && (0.0..=1.0).contains(x))
                .ok_or_else(|| {
                    EvaluationError(format!(
                        "result {index}: confidence must be a number between 0 and 1"
                    ))
                })?;
            let outcome = if correct { 1.0 } else { 0.0 };
            group.squared_error += (confidence - outcome) * (confidence - outcome);
            let key = if confidence == 0.0 {
                0
            } else {
                confidence.to_bits()
            };
            let bucket = group
                .confidence_groups
                .entry(key)
                .or_insert((confidence, 0, 0));
            bucket.1 += 1;
            bucket.2 += u64::from(correct);
        }
    }
    let mut summary = serde_json::Map::new();
    for (variant, group) in groups {
        let count: u64 = group.confidence_groups.values().map(|v| v.1).sum();
        let calibration = if count == 0 {
            None
        } else {
            Some(
                group
                    .confidence_groups
                    .values()
                    .map(|&(confidence, n, correct)| {
                        let difference = confidence - correct as f64 / n as f64;
                        (n as f64 / count as f64) * difference * difference
                    })
                    .sum::<f64>(),
            )
        };
        summary.insert(
            variant.to_owned(),
            json!({
                "count": group.count,
                "correct": group.correct,
                "accuracy": group.correct as f64 / group.count as f64,
                "mean_squared_calibration_error": calibration,
                "brier_score": (count > 0).then(|| group.squared_error / count as f64),
                "confidence_count": count,
            }),
        );
    }
    Ok(json!({ "schema_version": 1, "summary": summary, "results": records }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calibration_is_not_brier_score() {
        let records: Vec<_> = (0..10)
            .map(|i| {
                json!({
                    "variant": "test", "expected": "yes",
                    "predicted": if i < 9 { "yes" } else { "no" }, "confidence": 0.9
                })
            })
            .collect();
        let result = summarize(json!({"schema_version": 1, "results": records})).unwrap();
        let group = &result["summary"]["test"];
        assert!(group["mean_squared_calibration_error"].as_f64().unwrap() < 1e-12);
        assert!((group["brier_score"].as_f64().unwrap() - 0.09).abs() < 1e-12);
    }

    #[test]
    fn rejects_bad_records_and_keeps_original_fields() {
        assert!(summarize(json!({"schema_version":1,"results":[{"confidence":1.1}]})).is_err());
        let result = summarize(json!({"schema_version":1,"results":[{
            "variant":"x","expected":"a","predicted":"a","note":"kept"}]}))
        .unwrap();
        assert_eq!(result["results"][0]["note"], "kept");
        assert!(result["summary"]["x"]["brier_score"].is_null());
    }
}
