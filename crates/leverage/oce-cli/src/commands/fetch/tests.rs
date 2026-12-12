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

#[derive(Default)]
struct Script(Mutex<VecDeque<(String, Response<Body>)>>);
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
        ("corrupt", VERSION, 2),
        ("older", "0.1.2", 0),
    ] {
        let dir = scratch(case);
        let path = dir.join("installed");
        let (files, receipt) = synthetic::bundle(version);
        let index = synthetic::index(&files, &receipt);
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
        let id = if exit == 1 { "B" } else { "A" };
        let args = Args {
            selector: format!("{id}@{}", receipt.header.content_id),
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
            let tags: Vec<_> = (0..count).map(|i| tag(&format!("v{n}.{i}.0"))).collect();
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
            transport::raw(&http, deadline(), SHA, "x", 1)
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
            let result = transport::raw(&http, deadline(), SHA, "x", bound as u64);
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

#[test]
fn interruption_and_competing_creation_never_publish_a_partial_tree() {
    let dir = scratch("race");
    let path = dir.join("A");
    let files = Files::from([("a".into(), vec![1]), ("mutants/b".into(), vec![2])]);
    let dest = Destination::open(&path).unwrap();
    let mut checks = 0;
    let result = dest.stage(&files, || {
        checks += 1;
        if checks == 4 {
            return Err(Error::limit("deadline"));
        }
        Ok(())
    });
    assert_eq!(result.unwrap_err().code, "fetch-limit-exceeded");
    assert_eq!(dir.read_dir().unwrap().count(), 0);
    checks = 0;
    assert!(
        dest.stage(&files, || {
            checks += 1;
            if checks == 4 {
                fs::create_dir(&path).unwrap();
            }
            Ok(())
        })
        .is_err()
    );
    assert_eq!(path.read_dir().unwrap().count(), 0);
    assert_eq!(dir.read_dir().unwrap().count(), 1);
    drop(dest);
    fs::remove_dir_all(dir).unwrap();
}
#[cfg(unix)]
#[test]
fn parent_swap_and_dangling_target_are_refused() {
    use std::os::unix::fs::symlink;
    let dir = scratch("links");
    let parent = dir.join("parent");
    fs::create_dir(&parent).unwrap();
    let path = parent.join("A");
    let dest = Destination::open(&path).unwrap();
    fs::rename(&parent, dir.join("old")).unwrap();
    symlink("old", &parent).unwrap();
    assert!(Destination::open(&path).is_err());
    assert!(
        dest.publish(&Files::from([("a".into(), vec![0])]), deadline())
            .is_err()
    );
    assert_eq!(parent.read_dir().unwrap().count(), 0);
    symlink("missing", dir.join("target")).unwrap();
    assert!(Destination::open(&dir.join("target")).is_err());
    fs::remove_dir_all(dir).unwrap();
}
