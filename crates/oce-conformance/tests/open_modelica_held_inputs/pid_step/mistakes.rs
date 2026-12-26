//! What each [wrong version](Version) of the step would have shown, and at which frames
//! (`pid_step.mistakes.csv`).

use super::super::VISIBLE;
use super::pilots::{MISTAKES, PidRun, RUNS};
use super::readings::Version;
use super::{OUTPUTS, assert_or_bless, outputs};

const WRONG: [Version; 9] = [
    Version::Replaced,
    Version::OneFrameLate,
    Version::FrameInput,
    Version::FirstSwitchMissed,
    Version::LastSwitchMissed,
    Version::NoAntiWindup,
    Version::NoKick,
    Version::ResetAtStart,
    Version::ResetFromOldError,
];

/// What one wrong version shows at one frame period.
struct Mistake {
    /// The frames where an output is further than [`VISIBLE`] from OpenModelica's.
    seen: Vec<usize>,
    /// The furthest output: its distance, its frame, its name, and the value shown.
    furthest: (f64, usize, &'static str, f64),
}

/// By how much a distance has to be larger to count as further, as a fraction. The outputs of a
/// mirrored pair are equally far off but for rounding, and so are two frames at a limit: the first
/// of them is named, whatever the last bits say.
const FURTHER: f64 = 1e-6;

/// `moved` is added to the distances of `y` and taken from those of `y_resettable`; it is 0 but in the
/// test of [`FURTHER`].
fn mistake(run: &PidRun, step: usize, version: Version, moved: f64) -> Mistake {
    let solver = outputs(&run.tightest(), step);
    let [wrong, _] = run.textbook(step, version);
    let mut seen = Vec::new();
    let mut furthest = (0.0, 0, "y", wrong[0][0]);
    for k in 0..solver[0].len() {
        for (index, (name, _)) in OUTPUTS.into_iter().enumerate() {
            let distance = (wrong[index][k] - solver[index][k]).abs() + [moved, -moved][index];
            if distance > furthest.0 * (1.0 + FURTHER) {
                furthest = (distance, k, name, wrong[index][k]);
            }
            if distance > VISIBLE && seen.last() != Some(&k) {
                seen.push(k);
            }
        }
    }
    Mistake { seen, furthest }
}

/// `1-3 7 9-10` for `[1, 2, 3, 7, 9, 10]`.
fn ranges(frames: &[usize]) -> String {
    let runs = frames.chunk_by(|a, b| a + 1 == *b);
    let texts: Vec<String> = runs
        .map(|run| match run {
            [only] => only.to_string(),
            _ => format!("{}-{}", run[0], run[run.len() - 1]),
        })
        .collect();
    texts.join(" ")
}

fn mistakes_table(moved: f64) -> String {
    let mut text = String::from(
        "run,frame_period,mistake,frames_seen,furthest_time,output,reference,wrong,distance,bounds\n",
    );
    for run in &RUNS {
        let reference = run.reference();
        for &step in run.frames {
            for version in WRONG {
                let Mistake { seen, furthest } = mistake(run, step, version, moved);
                let (distance, k, name, wrong) = furthest;
                // This run cannot show this mistake.
                if distance <= run.bound.total() {
                    continue;
                }
                text.push_str(&format!(
                    "{},{},{version:?},{},{},{name},{:.6},{wrong:.6},{distance:.3e},{:.0e}\n",
                    run.stem,
                    run.period(step),
                    ranges(&seen),
                    run.start + run.period(step) * k as f64,
                    reference.column(name)[k * step],
                    distance / run.bound.total(),
                ));
            }
        }
    }
    text
}

/// Each mistake moves some output of a run by more than a million times the bound, or cannot show in
/// it at all: `four_switches` holds one error until its last frame, only `crossing` has a reset, and
/// `released` has no derivative term.
#[test]
fn each_mistake_is_far_outside_the_bound_in_every_run_that_can_show_it() {
    for run in &RUNS {
        for &step in run.frames {
            for version in WRONG {
                let hidden = match version {
                    Version::OneFrameLate => run.stem == "four_switches",
                    Version::NoKick => run.stem == "released",
                    Version::ResetAtStart | Version::ResetFromOldError => run.stem != "crossing",
                    _ => false,
                };
                let (distance, ..) = mistake(run, step, version, 0.0).furthest;
                let bounds = distance / run.bound.total();
                let place = run.place(step);
                if hidden {
                    assert!(bounds <= 1.0, "{place} {version:?}: {distance}");
                } else {
                    assert!(bounds > 1e6, "{place} {version:?}: {distance}");
                }
            }
        }
    }
}

#[test]
fn the_table_of_mistakes_is_what_the_wrong_versions_give() {
    assert_or_bless("pid_step.mistakes.csv", &mistakes_table(0.0), MISTAKES);
}

/// Many units in the last place on the distances of either output, either way, change no line:
/// neither the output nor the frame that a line names hangs on rounding.
#[test]
fn the_table_of_mistakes_does_not_hang_on_the_last_bits() {
    for moved in [1e-13, -1e-13] {
        assert_eq!(mistakes_table(moved), mistakes_table(0.0), "{moved}");
    }
}
