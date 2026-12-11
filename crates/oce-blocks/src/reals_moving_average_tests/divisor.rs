//! The production switch answers the same first-window cases as the independent generator.

#[test]
fn first_window_decisions_match_the_shared_cases() {
    let cases = include_str!("../../../../tools/golden-gen/moving_average_divisor_cases.txt");
    for row in cases
        .lines()
        .filter(|s| !s.is_empty() && !s.starts_with('#'))
    {
        let fields: Vec<_> = row.split_whitespace().collect();
        let [t, start, delta, full] = fields[..] else {
            panic!("expected t, start, delta and full: {row}");
        };
        let actual = super::first_window_full(
            super::Probe::default(),
            t.parse().unwrap(),
            start.parse().unwrap(),
            delta.parse().unwrap(),
        );
        assert_eq!(actual, full.parse::<bool>().unwrap(), "{row}");
    }
}
