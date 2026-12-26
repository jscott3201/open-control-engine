//! Shared vector receipt corpus for the integration and reload-oracle tests.

use super::support::{self, ahu_mutants, fixture_bytes, library_subject, library_vectors};

/// One golden: a set's bytes, its subject's bytes and the golden receipt's file.
pub(super) struct Golden {
    pub(super) name: &'static str,
    pub(super) set: Vec<u8>,
    pub(super) subject: Vec<u8>,
    mutants: Vec<(String, Vec<u8>)>,
    pub(super) receipt: &'static str,
}

impl Golden {
    /// The mutants as the run takes them.
    pub(super) fn mutant_inputs(&self) -> Vec<(&str, &[u8])> {
        self.mutants
            .iter()
            .map(|(path, bytes)| (path.as_str(), bytes.as_slice()))
            .collect()
    }
}

pub(super) fn goldens() -> Vec<Golden> {
    vec![
        Golden {
            name: "AHU-0016",
            set: library_vectors("AHU-0016"),
            subject: library_subject("AHU-0016"),
            mutants: support::library_mutants("AHU-0016"),
            receipt: "receipts/AHU-0016.receipt.json",
        },
        Golden {
            name: "AHU-0004",
            set: library_vectors("AHU-0004"),
            subject: library_subject("AHU-0004"),
            mutants: support::library_mutants("AHU-0004"),
            receipt: "receipts/AHU-0004.receipt.json",
        },
        Golden {
            name: "both_open_900",
            set: fixture_bytes("receipts/both_open_900.vectors.json"),
            subject: library_subject("AHU-0016"),
            mutants: Vec::new(),
            receipt: "receipts/both_open_900.receipt.json",
        },
        Golden {
            name: "empty_expect",
            set: fixture_bytes("receipts/empty_expect.vectors.json"),
            subject: library_subject("AHU-0016"),
            mutants: Vec::new(),
            receipt: "receipts/empty_expect.receipt.json",
        },
        Golden {
            name: "AHU-0016 with its mutants",
            set: fixture_bytes("AHU-0016/vectors.json"),
            subject: library_subject("AHU-0016"),
            mutants: ahu_mutants(),
            receipt: "receipts/AHU-0016.mutants.receipt.json",
        },
        Golden {
            name: "diagnostic_missing",
            set: fixture_bytes("receipts/diagnostic_missing.vectors.json"),
            subject: support::subject("twin_asserts"),
            mutants: Vec::new(),
            receipt: "receipts/diagnostic_missing.receipt.json",
        },
        tolerance("tolerance_pass"),
        tolerance("tolerance_fail"),
        tolerance("tolerance_masked"),
        tolerance("tolerance_no_data"),
        Golden {
            name: "checked_refused",
            set: fixture_bytes("receipts/checked_refused.vectors.json"),
            subject: support::subject("ratio_alarm"),
            mutants: Vec::new(),
            receipt: "receipts/checked_refused.receipt.json",
        },
    ]
}

/// A tolerance golden: `receipts/<name>.vectors.json` against the `signals` subject, its receipt
/// `receipts/<name>.receipt.json`.
pub(super) fn tolerance(name: &'static str) -> Golden {
    Golden {
        name,
        set: fixture_bytes(&format!("receipts/{name}.vectors.json")),
        subject: support::subject("signals"),
        mutants: Vec::new(),
        receipt: match name {
            "tolerance_pass" => "receipts/tolerance_pass.receipt.json",
            "tolerance_fail" => "receipts/tolerance_fail.receipt.json",
            "tolerance_masked" => "receipts/tolerance_masked.receipt.json",
            _ => "receipts/tolerance_no_data.receipt.json",
        },
    }
}
