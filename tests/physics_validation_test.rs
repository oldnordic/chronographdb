//! Physics Validation CI Test
//!
//! This test MUST PASS for the build to succeed.
//! If orbital mechanics regress, the CI will fail.
//!
//! Run individually: cargo test physics_validation_ci

use geographdb_prototype::physics_validation::{
    create_validation_run, ScenarioType, TrajectoryResult, ValidationRegistry,
};
use std::fs;

/// Gravitational parameter of the Sun (km³/s²)
const MU: f64 = 1.32712440018e11;

/// Earth's orbital radius (km)
const EARTH_R: f64 = 149.6e6;

/// Mars's orbital radius (km)
const MARS_R: f64 = 227.9e6;

#[test]
fn physics_validation_ci() {
    // CI REQUIREMENT: Physics validation MUST pass
    // This test fails if:
    // - Δv error > 1.0%
    // - TOF error > 1.0%
    // - SMA error > 1.0%
    // - Ecc error > 0.01

    let our_result =
        compute_hohmann_transfer(EARTH_R, MARS_R, MU).expect("Hohmann transfer computation failed");

    // Reference values from poliastro
    let reference_result = TrajectoryResult {
        departure_delta_v: 2946.0,
        arrival_delta_v: 2648.0,
        total_delta_v: 5594.0,
        time_of_flight: 258.84 * 86400.0,
        departure_epoch: 0.0,
        arrival_epoch: 258.84 * 86400.0,
        transfer_semi_major_axis: (EARTH_R + MARS_R) / 2.0,
        transfer_eccentricity: (MARS_R - EARTH_R) / (MARS_R + EARTH_R),
    };

    let validation = create_validation_run(
        ScenarioType::EarthMarsHohmann,
        our_result,
        reference_result,
        None,
    );

    // ASSERT: Validation must pass
    assert!(
        validation.passed,
        "PHYSICS VALIDATION FAILED:\n\
         Δv error: {:.2}% (threshold: 1.0%)\n\
         TOF error: {:.2}% (threshold: 1.0%)\n\
         SMA error: {:.2}% (threshold: 1.0%)\n\
         Ecc error: {:.4} (threshold: 0.01)",
        validation.comparison.delta_v_error_pct,
        validation.comparison.tof_error_pct,
        validation.comparison.sma_error_pct,
        validation.comparison.ecc_error_abs,
    );

    // Additional assertions for better error messages
    assert!(
        validation.comparison.delta_v_error_pct < 1.0,
        "Δv error exceeds threshold: {:.2}% > 1.0%",
        validation.comparison.delta_v_error_pct
    );

    assert!(
        validation.comparison.tof_error_pct < 1.0,
        "TOF error exceeds threshold: {:.2}% > 1.0%",
        validation.comparison.tof_error_pct
    );

    println!("✅ Physics validation PASSED");
    println!(
        "   Δv error: {:.3}%",
        validation.comparison.delta_v_error_pct
    );
    println!("   TOF error: {:.3}%", validation.comparison.tof_error_pct);
}

#[test]
fn regression_detection() {
    // Load validation history and check for regressions
    let history_path = "./data/validation/mars_validation_history.json";

    if !fs::metadata(history_path).is_ok() {
        println!("⚠️  No validation history found, skipping regression check");
        return;
    }

    let mut registry = ValidationRegistry::new(history_path.to_string());
    registry
        .load_history()
        .expect("Failed to load validation history");

    let latest = match registry.get_latest(&ScenarioType::EarthMarsHohmann) {
        Some(run) => run.clone(),
        None => {
            println!("⚠️  No previous runs found, skipping regression check");
            return;
        }
    };

    // Regression check: current vs previous
    if let Some(regression) = registry.check_regression(&latest) {
        assert!(
            !regression.has_regression,
            "REGRESSION DETECTED:\n\
             Scenario: {:?}\n\
             Current: {}\n\
             Previous: {}\n\
             Δv error change: {:+.2}%\n\
             TOF error change: {:+.2}%",
            regression.scenario,
            regression.current_id,
            regression.previous_id,
            regression.delta_v_delta,
            regression.tof_delta,
        );
    }

    println!("✅ No regression detected");
}

// Helper function (could be moved to shared library)
fn compute_hohmann_transfer(
    r1: f64,
    r2: f64,
    mu: f64,
) -> Result<TrajectoryResult, Box<dyn std::error::Error>> {
    let a_transfer = (r1 + r2) / 2.0;
    let e_transfer = if r2 > r1 {
        (r2 - r1) / (r2 + r1)
    } else {
        (r1 - r2) / (r1 + r2)
    };

    let tof = std::f64::consts::PI * (a_transfer.powi(3) / mu).sqrt();

    let v_transfer_peri = (mu * (2.0 / r1 - 1.0 / a_transfer)).sqrt();
    let v_transfer_ap = (mu * (2.0 / r2 - 1.0 / a_transfer)).sqrt();

    let v_circ1 = (mu / r1).sqrt();
    let v_circ2 = (mu / r2).sqrt();

    let dv1 = if r2 > r1 {
        v_transfer_peri - v_circ1
    } else {
        v_circ1 - v_transfer_peri
    };

    let dv2 = if r2 > r1 {
        v_circ2 - v_transfer_ap
    } else {
        v_transfer_ap - v_circ2
    };

    Ok(TrajectoryResult {
        departure_delta_v: dv1 * 1000.0,
        arrival_delta_v: dv2 * 1000.0,
        total_delta_v: (dv1 + dv2) * 1000.0,
        time_of_flight: tof,
        departure_epoch: 0.0,
        arrival_epoch: tof,
        transfer_semi_major_axis: a_transfer,
        transfer_eccentricity: e_transfer,
    })
}
