//! The table `resume` would give an edited block, for every row of a model with blocks before,
//! between and after it, some without a parameter.

use oce_model::{BlockId, ModelGraph, Value, ValueType};

use super::ParamTable;
use crate::tests::common::{Mb, rp};

/// Five blocks: two rows, none, four rows, one row, none.
fn model() -> ModelGraph {
    let mut builder = Mb::new();
    for (class, params) in [
        ("CDL.Reals.Limiter", vec![rp("uMin", 0.0), rp("uMax", 1.0)]),
        ("CDL.Reals.Add", vec![]),
        (
            "CDL.Reals.PID",
            vec![
                rp("k", 1.0),
                rp("Ti", 2.0),
                rp("yMin", 3.0),
                rp("yMax", 4.0),
            ],
        ),
        (
            "CDL.Integers.AddParameter",
            vec![("p".into(), Value::Integer(5))],
        ),
        ("CDL.Reals.Subtract", vec![]),
    ] {
        builder.block(class, &[], &[ValueType::Real], params);
    }
    builder.finish()
}

fn assert_same(staged: &oce_model::ParamTable, expected: &oce_model::ParamTable, what: &str) {
    let same = staged.values.len() == expected.values.len()
        && staged
            .values
            .iter()
            .zip(&expected.values)
            .all(|((name, value), (other, wanted))| name == other && value.bit_eq(wanted));
    assert!(same, "{what}: {staged:?}, expected {expected:?}");
}

#[test]
fn a_staged_table_holds_the_edited_blocks_rows_with_its_pending_edits_and_the_new_value() {
    let model = model();
    let mut table = ParamTable::build_at_load(&model);
    // An edit already pending on the PID, and one on the block before it.
    let row_of = |table: &ParamTable, block: u32, name: &str| {
        table
            .entries
            .iter()
            .position(|entry| entry.block == BlockId(block) && &*entry.name == name)
            .expect("a parameter of the model")
    };
    for (block, name) in [(0, "uMax"), (2, "yMin")] {
        let row = row_of(&table, block, name);
        table.entries[row].value = Value::Real(-7.5);
    }

    for (idx, edited) in table.entries.iter().enumerate() {
        let new = Value::Real(99.0);
        let mut expected = model.blocks[edited.block.0 as usize].params.clone();
        for (name, value) in &mut expected.values {
            let row = row_of(&table, edited.block.0, name);
            *value = if row == idx {
                new.clone()
            } else {
                table.entries[row].value.clone()
            };
        }
        assert_same(
            &table.staged_table(idx, &new),
            &expected,
            &format!("row {idx}"),
        );
    }
    // The pending edit of another block is not in a block's table.
    let gain = row_of(&table, 2, "k");
    let staged = table.staged_table(gain, &Value::Real(0.5));
    let expected = oce_model::ParamTable {
        values: vec![
            rp("k", 0.5),
            rp("Ti", 2.0),
            rp("yMin", -7.5),
            rp("yMax", 4.0),
        ],
    };
    assert_same(&staged, &expected, "k");
}
