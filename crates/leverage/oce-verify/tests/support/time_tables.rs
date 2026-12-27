//! Documents of `CDL.Integers.Sources.TimeTable` blocks: a class whose rules compare as many
//! parameters as the table has rows.
// Each test binary uses a different subset of these helpers.
#![allow(dead_code)]

/// One block, `urn:verify:table#top.<name>`. Its output, `urn:verify:table#top.<output>`, is the
/// row the clock is in, from 0.
pub struct Table<'a> {
    pub name: &'a str,
    pub output: &'a str,
    pub times: &'a [f64],
    pub time_scale: f64,
    pub period: f64,
}

/// The document of one block `tab` with the output `y`.
pub fn time_table(times: &[f64], time_scale: f64, period: f64) -> Vec<u8> {
    time_tables(&[Table {
        name: "tab",
        output: "y",
        times,
        time_scale,
        period,
    }])
}

fn id(local: &str) -> String {
    format!(r#"{{"@id": "urn:verify:table#top{local}"}}"#)
}

fn node(local: &str, members: &str) -> String {
    format!(r#"{{"@id": "urn:verify:table#top{local}", {members}}}"#)
}

/// The document of `tables`.
pub fn time_tables(tables: &[Table<'_>]) -> Vec<u8> {
    let list = |name: &dyn Fn(&Table<'_>) -> String| -> String {
        let ids: Vec<String> = tables.iter().map(|table| id(&name(table))).collect();
        format!("[{}]", ids.join(", "))
    };
    let mut nodes = vec![node(
        "",
        &format!(
            r#""@type": "S231:Block", "S231:containsBlock": {}, "S231:hasOutput": {}"#,
            list(&|table| format!(".{}", table.name)),
            list(&|table| format!(".{}", table.output)),
        ),
    )];
    nodes.extend(tables.iter().flat_map(nodes_of));
    format!(
        r#"{{"@context": {{"S231": "http://data.ashrae.org/S231#"}}, "@graph": [{}]}}"#,
        nodes.join(", ")
    )
    .into_bytes()
}

fn nodes_of(table: &Table<'_>) -> [String; 6] {
    let block = format!(".{}", table.name);
    let port = format!(".{}", table.output);
    let output = r#""@type": "S231:IntegerOutput", "S231:isOfDataType": {"@id": "S231:Integer"}"#;
    let cells: Vec<String> = table
        .times
        .iter()
        .enumerate()
        .map(|(row, time)| format!("{time:?}, {row}.0"))
        .collect();
    let value = |of: f64| format!(r#""S231:value": {of:?}"#);
    [
        node(
            &block,
            &format!(
                r#""@type": "http://example.org#Buildings.Controls.OBC.CDL.Integers.Sources.TimeTable", "S231:hasParameter": [{}, {}, {}], "S231:hasOutput": {}"#,
                id(&format!("{block}.table")),
                id(&format!("{block}.timeScale")),
                id(&format!("{block}.period")),
                id(&format!("{block}.y_1"))
            ),
        ),
        node(
            &format!("{block}.table"),
            &format!(
                r#""S231:isArray": true, "S231:numberDimensions": 2, "S231:sizeOfDimensions": "({}, 2)", "S231:value": [{}]"#,
                table.times.len(),
                cells.join(", ")
            ),
        ),
        node(&format!("{block}.timeScale"), &value(table.time_scale)),
        node(&format!("{block}.period"), &value(table.period)),
        node(
            &format!("{block}.y_1"),
            &format!(r#"{output}, "S231:isConnectedTo": {}"#, id(&port)),
        ),
        node(&port, output),
    ]
}
