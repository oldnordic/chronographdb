use super::super::error::*;
use std::time::Duration;

#[test]
fn test_error_definition_has_all_required_fields() {
    let def = ERROR_CATALOG.get(&SwarmError::InsufficientLandmarks(2).code()).unwrap();

    assert!(!def.description.is_empty());
    assert!(def.triggers.len() > 0);
    assert!(def.recovery_strategies.len() > 0);

    let strategy = &def.recovery_strategies[0];
    assert!(!strategy.name.is_empty());
    assert!(strategy.estimated_duration > Duration::ZERO);
    assert!(strategy.success_criteria.criteria.len() > 0);
}
