//! Pressure and humidity controls. Literal formula anchors from the independent
//! #1090 replay and `oce-blocks`' `hand_pinned_numeric_anchors_cover_units_pressure_and_range_edges`.
use super::reals_arithmetic::numeric_refusal;
use super::{Value, assert_real, frame, loaded, real};
use oce_api::{ClassPortsError, NumericKind, NumericSite, class_ports};

fn air(kelvin: f64, fraction: f64) -> [(&'static str, Value); 2] {
    [("TDryBul", real(kelvin)), ("phi", real(fraction))]
}

#[test]
fn dew_point_needs_positive_vapor_pressure() {
    let path = "CDL.Psychrometrics.DewPoint_TDryBulPhi";
    let mut engine = loaded(path, &[]);
    for phi in [0., -0.01] {
        numeric_refusal(
            &mut engine,
            path,
            0.,
            &air(293.15, phi),
            NumericKind::Nan,
            NumericSite::Output(0),
        );
    }
    assert_real(
        &frame(&mut engine, 0., &air(293.15, 0.5), "TDewPoi"),
        282.4598738198692,
    );
    // A finite result is not a guarantee the declared phi maximum was enforced.
    assert_real(
        &frame(&mut engine, 1., &air(293.15, 1.2), "TDewPoi"),
        296.1397588298837,
    );
}

#[test]
fn pressure_changes_moist_enthalpy_but_not_dry_air() {
    let path = "CDL.Psychrometrics.SpecificEnthalpy_TDryBulPhi";
    let mut low = loaded(path, &[("pAtm", real(90000.))]);
    let mut standard = loaded(path, &[]);
    for engine in [&mut low, &mut standard] {
        // With no vapor, 1006 J/(kg K) times the Celsius temperature.
        assert_real(&frame(engine, 0., &air(273.15, 0.), "h"), 0.);
        assert_real(&frame(engine, 1., &air(293.15, 0.), "h"), 20120.);
    }
    let moist = air(293.15, 0.5);
    assert_real(&frame(&mut low, 2., &moist, "h"), 40_912.156_584_822_15);
    let Value::Real(h) = frame(&mut standard, 2., &moist, "h") else {
        panic!("Real enthalpy")
    };
    assert!(h > 20120. && h < 40_912.156_584_822_15);
    // One representable fraction below the pressure boundary pinned in
    // specific_enthalpy_pressure_denominator_boundary_is_pinned.
    let below = 0.878_645_541_534_310_3_f64;
    assert_real(
        &frame(&mut low, 3., &air(373.16, below), "h"),
        1.033_620_503_115_673_8e22,
    );
    for phi in [below.next_up(), below.next_up().next_up(), 1.] {
        numeric_refusal(
            &mut low,
            path,
            4.,
            &air(373.16, phi),
            NumericKind::Nan,
            NumericSite::Output(0),
        );
    }
    assert!(matches!(
        class_ports(path, &[("pAtm", real(0.))]),
        Err(ClassPortsError::InvalidParameters { .. })
    ));
}

#[test]
fn wet_bulb_evaluation_does_not_enforce_the_stull_range() {
    let mut engine = loaded("CDL.Psychrometrics.WetBulb_TDryBulPhi", &[]);
    for (t, dry, wet) in [
        (0., 252.15, 251.586_760_550_067_3),
        (1., 324.15, 313.500_416_505_372_1),
    ] {
        assert_real(&frame(&mut engine, t, &air(dry, 0.5), "TWetBul"), wet);
    }
    // Direct substitution into the pin's Stull equation. At the corners
    // the approximation can exceed dry bulb; it is not clamped to it.
    for (t, dry, phi, expected) in [
        (2., 253.15, 0.05, 255.559915547),
        (3., 323.15, 0.99, 323.185021593),
        (4., 293.15, 0.5, 286.849341969),
    ] {
        let Value::Real(wet) = frame(&mut engine, t, &air(dry, phi), "TWetBul") else {
            panic!("Real wet bulb")
        };
        assert!((wet - expected).abs() < 1e-9, "{dry} {phi}: {wet}");
    }
}
