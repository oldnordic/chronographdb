# Orbital Mechanics Model Declaration

**Version:** 1.0
**Last Updated:** 2025-02-26
**Validation Commit:** 61a5476f

---

## Model Scope

This document declares the orbital mechanics model used in physics validation tests. All implementations must adhere to these specifications to ensure valid comparisons.

## Two-Body Approximation

### Assumptions
```
✓ Sun-centric coordinate system
✓ Earth and Mars treated as point masses
✓ Circular, coplanar orbits (no inclination)
✓ No perturbations (J2, drag, solar pressure, N-body)
✓ Patched conics (transfer orbit is half-ellipse)
```

### Constants

| Symbol | Value | Units | Source |
|--------|-------|-------|--------|
| μ (Sun) | 1.32712440018×10¹¹ | km³/s² | JPL DE440 |
| Earth R | 149.6×10⁶ | km | Mean orbital radius |
| Mars R | 227.9×10⁶ | km | Mean orbital radius |

### Units

All internal calculations use:
- **Distance:** kilometers (km)
- **Time:** seconds (s)
- **Velocity:** km/s
- **Δv:** m/s (for display/comparison)

## Mathematical Model

### Hohmann Transfer

The transfer orbit is an ellipse with semi-major axis:

```
a_transfer = (r_departure + r_arrival) / 2
```

Eccentricity:

```
e = |r_arrival - r_departure| / (r_arrival + r_departure)
```

Time of flight (half-period):

```
TOF = π × √(a³ / μ)
```

Velocity at perihelion (departure):

```
v_peri = √(μ × (2/r_departure - 1/a_transfer))
```

Velocity at aphelion (arrival):

```
v_ap = √(μ × (2/r_arrival - 1/a_transfer))
```

### Delta-V Computation

```
v_circ_departure = √(μ / r_departure)
v_circ_arrival = √(μ / r_arrival)

Δv_departure = |v_peri - v_circ_departure|
Δv_arrival = |v_circ_arrival - v_ap|

Δv_total = Δv_departure + Δv_arrival
```

## Known Deviations from Reference

### Time of Flight Difference (~1062 seconds)

Our implementation differs from poliastro by approximately 17.7 minutes on the TOF. This is attributable to:

1. **Orbital radius constants:** We use mean circular radii. poliastro may use instantaneous ephemeris positions.
2. **μ precision:** Different sources may use slightly different solar μ values.
3. **Floating-point rounding:** Order of operations affects final precision.

**This deviation is expected and acceptable** for the validation threshold (1.0%). Our 0.005% error is well within tolerance.

## Validation Thresholds

| Metric | Threshold | Current Value | Status |
|--------|-----------|---------------|--------|
| Δv error | < 1.0% | 0.047% | ✅ PASS |
| TOF error | < 1.0% | 0.005% | ✅ PASS |
| SMA error | < 1.0% | 0.0% | ✅ PASS |
| Ecc error | < 0.01 | 0.0 | ✅ PASS |

## Reference Implementation

All validations are compared against **poliastro** (Python orbital mechanics library) using equivalent scenarios.

## Scope Creep Warnings

❌ **NOT covered by this model:**
- Non-circular orbits (eccentricity > 0)
- Orbital inclination changes
- Non-coplanar transfers
- N-body perturbations
- Atmospheric effects
- Relativistic corrections

For these scenarios, a separate model declaration will be created.

## Change Log

| Date | Change | Commit |
|------|--------|--------|
| 2025-02-26 | Initial model declaration | 61a5476f |

---

**Note:** Any changes to constants or formulas must be documented here with justification.
