//! Load only extracted asset metadata, never a user's saves.
use crate::{Defaults, Descriptor, Result};
use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Deserialize)]
pub struct ItemCatalogue {
    pub schema: u32,
    pub start_of_round: String,
    pub items_list: String,
    pub resolved_by: String,
    pub order: String,
    pub catalog: Vec<Descriptor>,
}
impl ItemCatalogue {
    pub fn from_extracted(json: &Value) -> Result<Self> {
        let value: Self = serde_json::from_value(json.clone()).map_err(|e| e.to_string())?;
        if value.schema != 1
            || value.catalog.is_empty()
            || value.catalog.iter().any(|a| a.id.is_empty())
        {
            return Err("unsupported or incomplete ordered asset catalogue".into());
        }
        Ok(value)
    }
}
impl Defaults {
    /// Native original default seed draw and level index come from the caller.
    /// Only quota/hour/credit values are loaded from actual extracted TimeOfDay.
    pub fn from_extracted(json: &Value, seed: i32, level_idx: i32) -> Result<Self> {
        let arr = json["classes"]["TimeOfDay"]
            .as_array()
            .ok_or("missing TimeOfDay")?;
        if arr.len() != 1 {
            return Err("ambiguous TimeOfDay".into());
        }
        let f = &arr[0]["fields"];
        let q = &f["quotaVariables"];
        let i = |v: &Value| {
            v.as_i64()
                .and_then(|a| i32::try_from(a).ok())
                .ok_or("missing TimeOfDay integer")
        };
        let hour_length = f["lengthOfHours"]
            .as_f64()
            .ok_or("missing original hour length")? as f32;
        let hours = i(&f["numberOfHours"])?;
        if !hour_length.is_finite() || hour_length <= 0.0 || hours <= 0 {
            return Err("invalid original time basis".into());
        }
        Ok(Self {
            seed,
            level_idx,
            hour_length,
            hours,
            starting_profit: i(&q["startingQuota"])?,
            deadline_days: i(&q["deadlineDaysAmount"])?,
            starting_credits: i(&q["startingCredits"])?,
        })
    }
}
