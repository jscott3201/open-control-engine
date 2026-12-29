//! The line about the derivative time `Td / Nd` of the two PID controllers, held against what the
//! engine accepts and refuses in each mode.

use oce_api::{Value, enumeration_types};

use crate::ranges::{above, accepted, below, range, real};

/// The line is inclusive, and says nothing about P and PI, where no pair is refused. The engine divides:
/// for the last pair the product `1e-13 * Nd` is `Td` itself, and the quotient is below the limit.
#[test]
fn the_line_about_the_derivative_time_is_the_limit_a_load_enforces() {
    let line = "Td / Nd >= 1e-13 if controllerType is PD or PID (not part of the catalog tag)";
    let controller = enumeration_types()
        .find(|row| row.class_path == "CDL.Types.SimpleController")
        .and_then(|row| row.id)
        .expect("the SimpleController enumeration");
    assert_eq!(1e-13 * 3e12, 0.3);
    for class in ["CDL.Reals.PID", "CDL.Reals.PIDWithReset"] {
        assert_eq!(range(class, "Td"), ["Td >= 1e-13", line]);
        assert_eq!(range(class, "Nd"), ["Nd >= 1e-13", line]);
        assert_eq!(range(class, "controllerType"), [line]);
        for (td, nd, expected) in [
            (1e-12, 10.0, true),
            (below(1e-12), 10.0, false),
            (0.1, 1e12, true),
            (0.1, above(1e12), false),
            (0.3, 3e12, false),
        ] {
            // P, PI, PD and PID.
            for (ordinal, derivative) in [(1, false), (2, false), (3, true), (4, true)] {
                let mode = Value::Enum {
                    class: controller,
                    ordinal,
                };
                let table = [("controllerType", mode), ("Td", real(td)), ("Nd", real(nd))];
                let expected = expected || !derivative;
                assert_eq!(accepted(class, &table), expected, "{class} {table:?}");
            }
            assert!(accepted(class, &[("Td", real(td)), ("Nd", real(nd))]));
        }
    }
}
