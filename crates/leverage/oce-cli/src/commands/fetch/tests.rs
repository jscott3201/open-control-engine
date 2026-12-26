//! Real verification and publication, with an offline, ordered HTTPS script.
use super::*;
use publish::Destination;
use std::{collections::VecDeque, fs, sync::Mutex};
use ureq::{Body, http::Response};
#[path = "../../../../oce-registry/tests/registry/synthetic.rs"]
mod synthetic;

const SHA: &str = "abcdef0123456789abcdef0123456789abcdef01";
const RAW: &str = "https://raw.githubusercontent.com/jscott3201/open-control-library";
const TAGS: &str = "https://api.github.com/repos/jscott3201/open-control-library/tags";
const VERSION: &str = env!("CARGO_PKG_VERSION");

#[test]
fn rendered_verdict_and_verification_context_follow_the_cli_exit() {
    use clap::Parser;
    let dir = scratch("render");
    let path = dir.join("installed");
    for (exit, verdict) in [
        (1, "no matching stamped bundle"),
        (2, "fetch refused"),
        (0, "bundle verified and published"),
    ] {
        let (mut files, mut receipt) = synthetic::bundle(VERSION);
        if exit == 2 {
            let mutant = synthetic::MUTANT.replace("out result", "in spare : Boolean\nout result");
            let vectors = serde_json::from_slice(&files["vectors.json"]).unwrap();
            (files, receipt) = synthetic::run(VERSION, synthetic::SOURCE, &mutant, vectors);
        }
        let script = Script::default();
        script.file(
            "registry.json",
            synthetic::encode(&synthetic::index(&files, &receipt)),
        );
        if exit != 1 {
            for (name, bytes) in files {
                script.file(&format!("faults/fan/A/{name}"), bytes);
            }
        }
        let id = if exit == 1 { "B" } else { "A" };
        let selector = format!("{id}@{}", receipt.header.content_id);
        let cli = crate::Cli::try_parse_from([
            "oce",
            "fetch",
            &selector,
            "--rev",
            SHA,
            "--render",
            "always",
            "--out",
            path.to_str().unwrap(),
        ])
        .unwrap();
        let (mut stdout, mut stderr) = (vec![], vec![]);
        let status = crate::dispatch(
            cli,
            &mut crate::Streams {
                stdin: &mut std::io::empty(),
                stdout: &mut stdout,
                stderr: &mut stderr,
                stderr_is_terminal: false,
            },
            |args| execute(args, script, deadline()),
        );
        let doc: Value = serde_json::from_slice(&stdout).unwrap();
        assert_eq!(status.code(), exit, "{doc}");
        assert!(
            String::from_utf8(stderr)
                .unwrap()
                .ends_with(&format!("oce fetch {selector}: {verdict}\n"))
        );
        if exit == 2 {
            let error = &doc["errors"][0];
            assert_eq!(error["at"], synthetic::PATH, "{doc}");
            assert_eq!(error["cause"], "load-warning");
            assert!(!error["diagnostic_codes"].as_array().unwrap().is_empty());
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn invalid_revision_is_a_cli_error() {
    let mut stdout = vec![];
    let exit = crate::run(
        [
            "oce",
            "fetch",
            &format!("A@oce:canon1:{}", "a".repeat(64)),
            "--rev",
            "main",
        ],
        &mut crate::Streams {
            stdin: &mut std::io::empty(),
            stdout: &mut stdout,
            stderr: &mut vec![],
            stderr_is_terminal: false,
        },
    );
    assert_eq!(exit.code(), 2);
    let doc: Value = serde_json::from_slice(&stdout).unwrap();
    assert_eq!(doc["errors"][0]["at"], "rev");
    assert_eq!(doc["errors"][0]["code"], "invalid-selector");
}

#[test]
fn pagination_alias_requires_a_numeric_repository_id() {
    for id in ["123", "", "12x"] {
        let http = Script::default();
        let link = format!(
            "<https://api.github.com/repositories/{id}/tags?page=2&per_page=100>; rel=\"next\""
        );
        http.push(
            format!("{TAGS}?per_page=100&page=1"),
            Response::builder()
                .header("Link", link)
                .body(Body::builder().data(b"[]".to_vec()))
                .unwrap(),
        );
        if id == "123" {
            http.page(2, synthetic::encode(&json!([tag("v1.0.0")])), false);
            assert_eq!(transport::newest(&http, deadline()).unwrap(), SHA);
        } else {
            let e = transport::newest(&http, deadline()).unwrap_err();
            assert_eq!((e.code, e.at.as_str()), (TRANSPORT, "tags"));
        }
    }
}

#[test]
fn length_preflight_and_streamed_excess_distinguish_manifest_from_budget() {
    for (length, size, file, code) in [
        (Some("2"), 0, None, "fetch-limit-exceeded"),
        (Some("+1"), 1, None, TRANSPORT),
        (Some("2"), 0, Some("card.md"), "file-mismatch"),
        (None, 2, Some("card.md"), "file-mismatch"),
        (Some("1"), 0, None, TRANSPORT),
    ] {
        let http = Script::default();
        let mut response = Response::builder().header("Link", &b"\xff"[..]);
        if let Some(n) = length {
            response = response.header("Content-Length", n);
        }
        http.push(
            format!("{RAW}/{SHA}/x"),
            response.body(Body::builder().data(vec![0; size])).unwrap(),
        );
        let e = transport::raw(&http, deadline(), SHA, "x", 1, file).unwrap_err();
        assert_eq!((e.code, e.at.as_str()), (code, file.unwrap_or("x")));
        if code == TRANSPORT {
            assert!(e.detail.contains("Content-Length"));
        }
    }
}

mod publication;

#[derive(Default)]
struct Script(Mutex<VecDeque<(String, Response<Body>)>>);
impl Drop for Script {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            assert!(
                self.0.get_mut().unwrap().is_empty(),
                "unused scripted response"
            );
        }
    }
}
impl Script {
    fn push(&self, url: String, response: Response<Body>) {
        self.0.lock().unwrap().push_back((url, response));
    }
    fn file(&self, path: &str, data: Vec<u8>) {
        self.push(
            format!("{RAW}/{SHA}/{path}"),
            Response::new(Body::builder().data(data)),
        );
    }
    fn page(&self, n: usize, bytes: Vec<u8>, more: bool) {
        let mut response = Response::builder();
        if more {
            response = response.header(
                "Link",
                format!("<{TAGS}?page={}&per_page=100>; rel=\"next\"", n + 1),
            );
        }
        self.push(
            format!("{TAGS}?per_page=100&page={n}"),
            response.body(Body::builder().data(bytes)).unwrap(),
        );
    }
}
impl Transport for Script {
    fn get(&self, url: &str, timeout: Duration) -> transport::ResponseResult {
        assert!(timeout <= Duration::from_secs(30) && !timeout.is_zero());
        let (expected, response) = self.0.lock().unwrap().pop_front().expect("unexpected GET");
        assert_eq!(url, expected);
        Ok(response)
    }
}
fn deadline() -> Deadline {
    Deadline(Instant::now() + DEADLINE)
}
fn tag(name: &str) -> Value {
    json!({"name":name,"commit":{"sha":SHA}})
}
fn scratch(name: &str) -> PathBuf {
    let path = std::env::temp_dir()
        .canonicalize()
        .unwrap()
        .join(format!("oce-fetch-{name}-{}", std::process::id()));
    fs::create_dir(&path).unwrap();
    path
}
fn transcript(case: &str, outcome: Outcome, path: &std::path::Path, expected: u8) {
    assert_eq!(
        outcome.exit.code(),
        expected,
        "{}",
        outcome.report.to_json(false)
    );
    let mut report = outcome.report;
    if expected == 0 {
        let mut value = report.object(true)["fetch"].clone();
        assert_eq!(value["path"], json!(path));
        value["path"] = json!("installed");
        report.set("fetch", value);
    }
    let text = format!(
        "exit: {expected}\n--- stdout\n{}--- stderr\n",
        report.to_json(expected == 0)
    );
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(format!("tests/fixtures/runs/fetch_{case}.txt"));
    if oce_bless::enabled("OCE_BLESS_CLI") {
        fs::write(&file, &text).unwrap();
    }
    assert_eq!(fs::read_to_string(file).unwrap(), text);
}
#[test]
fn pinned_tree_success_miss_and_corruption() {
    for (case, version, exit) in [
        ("success", VERSION, 0),
        ("miss", VERSION, 1),
        ("unstamped", VERSION, 1),
        ("content_id_mismatch", VERSION, 1),
        ("corrupt", VERSION, 2),
        ("older", "0.1.2", 0),
    ] {
        let dir = scratch(case);
        let path = dir.join("installed");
        let (files, receipt) = synthetic::bundle(version);
        let mut index = synthetic::index(&files, &receipt);
        if case == "unstamped" {
            let row = &mut index["bundles"][0];
            row["status"] = json!("draft");
            row["verified"] = Value::Null;
            row["content_id"] = Value::Null;
            row["files"].as_array_mut().unwrap().retain(|file| {
                file["path"] != "receipt.json"
                    && !file["path"].as_str().unwrap().starts_with("mutants/")
            });
        }
        let http = Script::default();
        let rev = if case == "success" {
            let mut older = tag("v1.9.9");
            older["commit"]["sha"] = json!("0".repeat(40));
            http.page(
                1,
                synthetic::encode(&json!([older, tag("v2.0.0-beta")])),
                true,
            );
            http.page(2, synthetic::encode(&json!([tag("v1.10.0")])), false);
            None
        } else {
            Some(SHA.into())
        };
        http.file("registry.json", synthetic::encode(&index));
        if exit != 1 {
            for (name, bytes) in &files {
                let mut data = bytes.clone();
                if exit == 2 && name == "vectors.json" {
                    data[0] ^= 1;
                }
                http.file(&format!("faults/fan/A/{name}"), data);
            }
        }
        let id = if case == "miss" { "B" } else { "A" };
        let args = Args {
            selector: if case == "content_id_mismatch" {
                format!("A@oce:canon1:{}", "a".repeat(64))
            } else {
                format!("{id}@{}", receipt.header.content_id)
            },
            rev,
            out: Some(path.clone()),
        };
        let outcome = execute(args, http, deadline());
        transcript(case, outcome, &path, exit);
        if exit == 0 {
            for (name, data) in files {
                assert_eq!(fs::read(path.join(name)).unwrap(), data);
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                assert_eq!(
                    fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                    0o700
                );
            }
            assert!(Destination::open(&path).is_err());
        } else {
            assert_eq!(dir.read_dir().unwrap().count(), 0);
        }
        fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn an_older_bundle_is_refused_with_its_cause_and_the_remedy_in_the_text() {
    let dir = scratch("no_checked_run");
    let path = dir.join("installed");
    let (mut files, receipt) = synthetic::bundle("0.1.2");
    let older = synthetic::without_the_checked_run(&files);
    files.insert("receipt.json".into(), older);
    let http = Script::default();
    http.file(
        "registry.json",
        synthetic::encode(&synthetic::index(&files, &receipt)),
    );
    for (name, data) in files {
        http.file(&format!("faults/fan/A/{name}"), data);
    }
    let selector = format!("A@{}", receipt.header.content_id);
    let args = Args {
        selector: selector.clone(),
        rev: Some(SHA.into()),
        out: Some(path.clone()),
    };
    let outcome = execute(args, http, deadline());
    assert_eq!(
        outcome.report.to_human(),
        format!(
            "{selector}: error[receipt-mismatch] The stored receipt does not attest this bundle. Cause: no-checked-run. The receipt records no run in Checked execution, as every receipt of engine 0.13.0 and earlier: the bundle has to be verified and stamped again with this engine. Until then, use the engine that stamped it.\noce fetch {selector}: fetch refused\n"
        )
    );
    transcript("no_checked_run", outcome, &path, 2);
    assert_eq!(dir.read_dir().unwrap().count(), 0, "nothing is published");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn bad_stamps_and_missing_bases_stop_after_the_index() {
    let (files, r) = synthetic::bundle(VERSION);
    for (field, value, code) in [
        (
            "verified",
            json!({"engine_version":"0.0.0"}),
            "stamp-mismatch",
        ),
        ("derived_from", json!("ocl:B"), "missing-base"),
    ] {
        let mut doc = synthetic::index(&files, &r);
        let row = &mut doc["bundles"][0];
        if field == "verified" {
            row[field]["engine_version"] = value["engine_version"].clone();
        } else {
            row[field] = value;
        }
        let http = Script::default();
        http.file("registry.json", synthetic::encode(&doc));
        let error = acquire(
            &format!("A@{}", r.header.content_id),
            Some(SHA.into()),
            http,
            deadline(),
        )
        .unwrap_err();
        assert_eq!(error.code, code);
    }
}

#[test]
fn provenance_is_nearest_first_and_only_the_target_is_requested() {
    let (files, r) = synthetic::bundle(VERSION);
    let mut doc = synthetic::index(&files, &r);
    let source = synthetic::SOURCE.replace("derived_from none", "derived_from ocl:B");
    let vectors = serde_json::from_slice(&files["vectors.json"]).unwrap();
    let (files, r) = synthetic::run(VERSION, &source, synthetic::MUTANT, vectors);
    let mut target = synthetic::index(&files, &r)["bundles"][0].clone();
    target["derived_from"] = json!("ocl:B");
    let mut base = doc["bundles"][0].clone();
    base["id"] = json!("B");
    base["path"] = json!("faults/fan/B");
    base["derived_from"] = json!("ocl:C");
    let mut root = base.clone();
    root["id"] = json!("C");
    root["path"] = json!("faults/fan/C");
    root["derived_from"] = Value::Null;
    doc["bundles"] = json!([target, base, root]);
    let http = Script::default();
    http.file("registry.json", synthetic::encode(&doc));
    for (name, data) in files {
        http.file(&format!("faults/fan/A/{name}"), data);
    }
    let (_, value) = acquire(
        &format!("A@{}", r.header.content_id),
        Some(SHA.into()),
        http,
        deadline(),
    )
    .unwrap();
    assert_eq!(value["bases"][0]["id"], "B");
    assert_eq!(value["bases"][1]["id"], "C");
}

#[test]
fn discovery_counts_all_pages_and_bytes_including_unstable_tags() {
    for extra in [0, 1] {
        let http = Script::default();
        for n in 1..=11 {
            let count = if n == 11 { 24 + extra } else { 100 };
            let tags: Vec<_> = (0..count)
                .map(|i| {
                    if i % 2 == 0 {
                        tag(&format!("v{n}.{i}.0-rc"))
                    } else {
                        tag(&format!("v{n}.{i}.0"))
                    }
                })
                .collect();
            http.page(n, synthetic::encode(&json!(tags)), n != 11);
        }
        let result = transport::newest(&http, deadline());
        if extra == 0 {
            assert_eq!(result.unwrap(), SHA);
        } else {
            assert_eq!(result.unwrap_err().code, "fetch-limit-exceeded");
        }
        let http = Script::default();
        let first = synthetic::encode(&json!([tag("v1.0.0")]));
        let mut second = b"[]".to_vec();
        second.resize((1 << 20) + extra - first.len(), b' ');
        http.page(1, first, true);
        http.page(2, second, false);
        let result = transport::newest(&http, deadline());
        if extra == 0 {
            assert_eq!(result.unwrap(), SHA);
        } else {
            assert_eq!(result.unwrap_err().code, "fetch-limit-exceeded");
        }
    }
    let http = Script::default();
    for n in 1..=11 {
        http.page(n, synthetic::encode(&json!([tag("v1.0.0")])), true);
    }
    assert_eq!(
        transport::newest(&http, deadline()).unwrap_err().code,
        "fetch-limit-exceeded"
    );
}
#[test]
fn only_stable_numeric_versions_and_full_lowercase_commits() {
    for name in [
        "1.0.0",
        "v1.0",
        "v1.2.3.4",
        "v01.0.0",
        "v0.01.2",
        "v1.2.03",
        "v1.2.3-rc1",
        "v1.2.3+local",
        "v.1.2",
        "v1.2.٣",
    ] {
        let http = Script::default();
        http.page(1, synthetic::encode(&json!([tag(name)])), false);
        assert_eq!(
            transport::newest(&http, deadline()).unwrap_err().code,
            TRANSPORT
        );
    }
    assert!(transport::commit(SHA));
    for s in [
        &SHA[..39],
        &format!("{SHA}a"),
        &SHA.to_uppercase(),
        &"g".repeat(40),
    ] {
        assert!(!transport::commit(s));
    }
}
#[test]
fn redirects_encoded_bodies_and_untrusted_pagination_are_refused() {
    for response in [
        Response::builder().status(302).header("Location", TAGS),
        Response::builder().header("Content-Encoding", "gzip"),
    ] {
        let http = Script::default();
        http.push(
            format!("{RAW}/{SHA}/x"),
            response.body(Body::builder().data(vec![0])).unwrap(),
        );
        assert_eq!(
            transport::raw(&http, deadline(), SHA, "x", 1, None)
                .unwrap_err()
                .code,
            TRANSPORT
        );
    }
    for url in [
        TAGS.replace("github.com", "github.com.example"),
        TAGS.replace("https:", "http:"),
        TAGS.replace("github.com", "github.com@host"),
        format!("{TAGS}/.."),
    ] {
        let http = Script::default();
        http.push(
            format!("{TAGS}?per_page=100&page=1"),
            Response::builder()
                .header("Link", format!("<{url}?page=2&per_page=100>; rel=\"next\""))
                .body(Body::builder().data(synthetic::encode(&json!([tag("v1.0.0")]))))
                .unwrap(),
        );
        assert_eq!(
            transport::newest(&http, deadline()).unwrap_err().code,
            TRANSPORT
        );
    }
}
#[test]
fn streamed_limits_and_expiry_apply_without_a_length_header() {
    for bound in [MAX_INDEX_BYTES, oce_registry::MAX_FILE_BYTES] {
        for n in [bound, bound + 1] {
            let http = Script::default();
            http.file("x", vec![0; n]);
            let result = transport::raw(&http, deadline(), SHA, "x", bound as u64, None);
            if n == bound {
                assert_eq!(result.unwrap().len(), bound);
            } else {
                assert_eq!(result.unwrap_err().code, "fetch-limit-exceeded");
            }
        }
    }
    assert_eq!(
        transport::newest(&Script::default(), Deadline(Instant::now()))
            .unwrap_err()
            .code,
        "fetch-limit-exceeded"
    );
}
#[test]
fn the_caller_stops_waiting_even_if_transport_ignores_its_timeout() {
    struct Blocked(std::sync::mpsc::Receiver<()>);
    impl Transport for Blocked {
        fn get(&self, _: &str, _: Duration) -> transport::ResponseResult {
            let _ = self.0.recv_timeout(Duration::from_secs(5));
            Ok(Response::new(Body::builder().data(b"[]".to_vec())))
        }
    }
    let dir = scratch("timeout");
    let (release, blocked) = std::sync::mpsc::channel();
    let args = Args {
        selector: format!("A@oce:canon1:{}", "a".repeat(64)),
        out: Some(dir.join("A")),
        rev: None,
    };
    let start = Instant::now();
    let error = fetch(
        &args,
        Blocked(blocked),
        Deadline(start + Duration::from_millis(100)),
    )
    .unwrap_err();
    drop(release);
    assert_eq!(error.code, "fetch-limit-exceeded");
    assert!(start.elapsed() < Duration::from_secs(4));
    assert_eq!(dir.read_dir().unwrap().count(), 0);
    fs::remove_dir(dir).unwrap();
}
