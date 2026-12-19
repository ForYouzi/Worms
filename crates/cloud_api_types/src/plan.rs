use std::str::FromStr;

use anyhow::Context as _;
use serde::{Deserialize, Serialize};

use crate::{KnownOrUnknown, Timestamp};

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Plan {
    #[default]
    ZedFree,
    ZedPro,
    ZedProTrial,
    ZedBusiness,
    ZedVip,
    ZedStudent,
    ZedTrial,
    ZedPayAsYouGo,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct PlanInfo {
    /// We've named this field `plan_v3` to avoid breaking older clients when we start returning new plan variants.
    #[serde(rename = "plan_v3")]
    pub plan: KnownOrUnknown<Plan, String>,
    pub subscription_period: Option<SubscriptionPeriod>,
    pub usage: CurrentUsage,
    pub trial_started_at: Option<Timestamp>,
    pub is_account_too_young: bool,
    pub has_overdue_invoices: bool,
}

impl PlanInfo {
    pub fn plan(&self) -> Plan {
        match &self.plan {
            KnownOrUnknown::Known(plan) => *plan,
            KnownOrUnknown::Unknown(_) => {
                // If we get a plan that we don't recognize, fall back to the Free plan.
                Plan::ZedFree
            }
        }
    }
}

#[derive(Debug, PartialEq, Clone, Copy, Serialize, Deserialize)]
pub struct SubscriptionPeriod {
    pub started_at: Timestamp,
    pub ended_at: Timestamp,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct CurrentUsage {
    pub edit_predictions: UsageData,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct UsageData {
    pub used: u32,
    pub limit: UsageLimit,
}

#[derive(Debug, PartialEq, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UsageLimit {
    Limited(i32),
    Unlimited,
}

impl FromStr for UsageLimit {
    type Err = anyhow::Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "unlimited" => Ok(Self::Unlimited),
            limit => limit
                .parse::<i32>()
                .map(Self::Limited)
                .context("failed to parse limit"),
        }
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use serde_json::json;

    use super::*;

    #[test]
    fn test_usage_limit_from_str() {
        let limit = UsageLimit::from_str("unlimited").unwrap();
        assert!(matches!(limit, UsageLimit::Unlimited));

        let limit = UsageLimit::from_str(&0.to_string()).unwrap();
        assert!(matches!(limit, UsageLimit::Limited(0)));

        let limit = UsageLimit::from_str(&50.to_string()).unwrap();
        assert!(matches!(limit, UsageLimit::Limited(50)));

        for value in ["not_a_number", "50xyz"] {
            let limit = UsageLimit::from_str(value);
            assert!(limit.is_err());
        }
    }

    #[test]
    fn test_current_usage_wire_format() {
        let usage = CurrentUsage {
            edit_predictions: UsageData {
                used: 7,
                limit: UsageLimit::Limited(2000),
            },
        };
        let value = json!({"edit_predictions": {"used": 7, "limit": {"limited": 2000}}});
        assert_eq!(serde_json::to_value(&usage).unwrap(), value);
        assert_eq!(
            serde_json::from_value::<CurrentUsage>(value).unwrap(),
            usage
        );

        let usage = serde_json::from_value::<CurrentUsage>(
            json!({"edit_predictions": {"used": 0, "limit": "unlimited"}}),
        )
        .unwrap();
        assert_eq!(usage.edit_predictions.limit, UsageLimit::Unlimited);
    }

    #[test]
    fn test_plan_deserialize_snake_case() {
        let plan = serde_json::from_value::<Plan>(json!("zed_free")).unwrap();
        assert_eq!(plan, Plan::ZedFree);

        let plan = serde_json::from_value::<Plan>(json!("zed_pro")).unwrap();
        assert_eq!(plan, Plan::ZedPro);

        let plan = serde_json::from_value::<Plan>(json!("zed_pro_trial")).unwrap();
        assert_eq!(plan, Plan::ZedProTrial);

        let plan = serde_json::from_value::<Plan>(json!("zed_student")).unwrap();
        assert_eq!(plan, Plan::ZedStudent);

        let plan = serde_json::from_value::<Plan>(json!("zed_trial")).unwrap();
        assert_eq!(plan, Plan::ZedTrial);

        let plan = serde_json::from_value::<Plan>(json!("zed_pay_as_you_go")).unwrap();
        assert_eq!(plan, Plan::ZedPayAsYouGo);
    }
}
