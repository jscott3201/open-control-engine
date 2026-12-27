//! The table `resume` would give an edited block, for one and for several changes, for every row of
//! a model with blocks before, between and after it, some without a parameter.

use oce_model::{BlockId, ModelGraph, Value, ValueType};

use super::change_list::Placed;
use super::{ParamTable, SEARCHES, slot_of};
use crate::tests::common::{Mb, rp};

/// The table of one block with the rows of `new` changed.
fn staged(table: &ParamTable, new: &[(usize, f64)]) -> oce_model::ParamTable {
    let list: Vec<(&str, Value)> = new.iter().map(|(_, v)| ("", Value::Real(*v))).collect();
    let placed = new.iter().enumerate();
    let placed: Vec<Placed> = placed
        .map(|(entry, (row, _))| Placed { row: *row, entry })
        .collect();
    table.staged_table(&placed, &list)
}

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
fn a_staged_table_holds_the_edited_blocks_rows_with_its_pending_edits_and_the_new_values() {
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
            &staged(&table, &[(idx, 99.0)]),
            &expected,
            &format!("row {idx}"),
        );
    }
    // The pending edit of another block is not in a block's table.
    let gain = row_of(&table, 2, "k");
    let one = staged(&table, &[(gain, 0.5)]);
    let expected = oce_model::ParamTable {
        values: vec![
            rp("k", 0.5),
            rp("Ti", 2.0),
            rp("yMin", -7.5),
            rp("yMax", 4.0),
        ],
    };
    assert_same(&one, &expected, "k");
    // Several changes, the pending one replaced among them, and the first and the last row.
    let (low, high) = (row_of(&table, 2, "yMin"), row_of(&table, 2, "yMax"));
    let several = staged(&table, &[(gain, 0.5), (low, -1.0), (high, 8.0)]);
    let expected = oce_model::ParamTable {
        values: vec![
            rp("k", 0.5),
            rp("Ti", 2.0),
            rp("yMin", -1.0),
            rp("yMax", 8.0),
        ],
    };
    assert_same(&several, &expected, "k, yMin and yMax");
}

/// The rows of each block are in the order of its own table. A row that is elsewhere is still
/// found, by a search.
#[test]
fn a_row_is_folded_back_at_its_place_among_the_rows_of_its_block() {
    let model = model();
    let table = ParamTable::build_at_load(&model);
    let mut folded = 0;
    for block in &model.blocks {
        let rows = table.rows_of(block.id);
        assert_eq!(rows.len(), block.params.values.len());
        for (place, row) in table.entries[rows].iter().enumerate() {
            assert_eq!(block.params.values[place].0, row.name);
            folded += 1;
        }
    }
    assert_eq!(folded, table.len());

    let pid = &model.blocks[2].params.values;
    let before = SEARCHES.get();
    assert_eq!(slot_of(pid, 1, "Ti"), Some(1));
    assert_eq!(SEARCHES.get(), before);
    assert_eq!(slot_of(pid, 0, "Ti"), Some(1), "not where it was expected");
    assert_eq!(slot_of(pid, 9, "Ti"), Some(1), "past the end");
    assert_eq!(slot_of(pid, 1, "Td"), None);
    assert_eq!(SEARCHES.get(), before + 3);
}
