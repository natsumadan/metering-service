use rust_decimal::Decimal;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettlementDelta {
    pub settled_credits: Decimal,
    pub released_to_available: Decimal,
    pub reserved_pool_delta: Decimal,
    pub unreserved_excess: Decimal,
}

pub fn validate_positive_amount(amount: Decimal, field_name: &str) -> Result<(), String> {
    if amount <= Decimal::ZERO {
        return Err(format!("{field_name} must be greater then zero"));
    }
    Ok(())
}

pub fn validate_non_negative_amount(amount: Decimal, field_name: &str) -> Result<(), String> {
    if amount < Decimal::ZERO {
        return Err(format!("{field_name} must not be negative"));
    }
    Ok(())
}
pub fn compute_settlement(
    reserved_credits: Decimal,
    actual_credits: Decimal,
) -> Result<SettlementDelta, String> {
    validate_non_negative_amount(actual_credits, "actual_credits")?;
    validate_positive_amount(reserved_credits, "reserved_credits")?;

    if actual_credits <= reserved_credits {
        let unused = reserved_credits - actual_credits;
        Ok(SettlementDelta {
            settled_credits: actual_credits,
            released_to_available: unused,
            reserved_pool_delta: -reserved_credits,
            unreserved_excess: Decimal::ZERO,
        })
    } else {
        let excess = actual_credits - reserved_credits;
        Ok(SettlementDelta {
            settled_credits: actual_credits,
            released_to_available: Decimal::ZERO,
            reserved_pool_delta: -reserved_credits,
            unreserved_excess: excess,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;
    #[test]
    fn settle_partial_usage_returns_unused_credits_to_available() {
        let res = Decimal::from_str("10.00").unwrap();
        let actual = Decimal::from_str("3.50").unwrap();
        let delta = compute_settlement(res, actual).unwrap();

        assert_eq!(delta.settled_credits, Decimal::from_str("3.50").unwrap());
        assert_eq!(
            delta.released_to_available,
            Decimal::from_str("6.50").unwrap()
        );
        assert_eq!(
            delta.reserved_pool_delta,
            Decimal::from_str("-10.00").unwrap()
        );
        assert_eq!(delta.unreserved_excess, Decimal::ZERO);
    }
    #[test]
    fn settle_over_reserved_caps_hold_and_reports_excess() {
        let res = Decimal::from_str("5.00").unwrap();
        let actual = Decimal::from_str("7.50").unwrap();
        let delta = compute_settlement(res, actual).unwrap();

        assert_eq!(delta.settled_credits, Decimal::from_str("7.50").unwrap());
        assert_eq!(delta.released_to_available, Decimal::ZERO);
        assert_eq!(
            delta.reserved_pool_delta,
            Decimal::from_str("-5.00").unwrap()
        );
        assert_eq!(delta.unreserved_excess, Decimal::from_str("2.50").unwrap());
    }
}
