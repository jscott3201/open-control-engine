//! Engineering reports over a single loaded edition. No receipt or ID attests this metadata.
mod evidence;
mod links;
mod rows;
#[cfg(test)]
mod tests;
mod writer;

use super::{Outcome, check::MAX_CHECK_REPORT_BYTES as LIMIT, id, report_for};
use crate::{
    CheckArgs, Exit, Streams, codes,
    report::{Facts, Report},
};
use links::Links;
use oce_api::{
    Engine, IoInventory, IoSummary, LoadReport,
    semantic::{Dir, Interface},
};
use serde_json::{Map, Value, json};
use std::fmt::Write;
use writer::Writer;

#[derive(PartialEq, Eq, Clone, Copy)]
pub(crate) enum View {
    Listed,
    All,
    Doc,
}

#[derive(Debug)]
enum Failure {
    Size,
    Inconsistent,
    Ports(&'static str, String),
}
type Result<T> = std::result::Result<T, Failure>;
type Envelope = Map<String, Value>;

fn direction(d: Dir) -> &'static str {
    match d {
        Dir::In => "in",
        Dir::Out => "out",
    }
}

struct Inventory<'a> {
    view: View,
    interface: &'a Interface,
    io: &'a IoInventory,
    summary: IoSummary,
    request: &'static str,
    links: Links<'a>,
    content_id: String,
    load: &'a LoadReport,
}

impl<'a> Inventory<'a> {
    fn new(
        engine: &'a Engine,
        load: &'a LoadReport,
        durable: &oce_api::resolved_model::InventoryDto,
        content_id: String,
        view: View,
    ) -> Result<Self> {
        let interface = engine.semantic_interface().ok_or(Failure::Inconsistent)?;
        let io = engine.io();
        let request = match io.list_request() {
            None => "off-by-default",
            Some(false) => "explicit-off",
            Some(true) => "on",
        };
        Ok(Self {
            view,
            interface,
            io,
            summary: engine.io_summary(),
            request,
            links: Links::new(engine.topology(), interface, durable, view)?,
            content_id,
            load,
        })
    }
    fn device(&self) -> Option<&str> {
        self.interface.io.as_ref()?.controlled_device.as_deref()
    }
    fn warnings(&self) -> impl Iterator<Item = &str> {
        self.load
            .warnings
            .iter()
            .take(oce_verify::MAX_LOAD_WARNINGS)
            .map(|v| v.code.as_str())
    }
    fn json(&self, w: &mut Writer, env: &Envelope) -> Result<()> {
        let s = self.summary;
        let all = self.view != View::Listed;
        w.begin('{')?;
        w.field("command", &env["command"])?;
        if all {
            w.key("connectors")?;
            self.connectors(w)?;
        }
        w.text("content_id", Some(&self.content_id))?;
        w.text("controlled_device", self.device())?;
        let counts = json!({
            "aliases":s.aliases, "connectors":s.total, "declarations":s.declarations,
            "listed":s.listed, "receipts":s.receipts, "required_inputs":s.required_inputs,
            "signal_classes":{
                "AI":s.analog_inputs,"AO":s.analog_outputs,
                "DI":s.digital_inputs,"DO":s.digital_outputs,
                "EI":s.enumerated_inputs,"EO":s.enumerated_outputs
            }
        });
        w.field("counts", &counts)?;
        if all {
            w.key("declarations")?;
            self.declarations(w)?;
        }
        let discovery = json!({
            "all":"oce points --all <file>",
            "api":"Engine::io()",
            "evidence":"oce doc <file>"
        });
        w.field("discovery", &discovery)?;
        w.field(
            "enabled_empty",
            &json!(self.request == "on" && s.listed == 0),
        )?;
        for k in ["errors", "findings", "form", "input"] {
            w.field(k, &env[k])?;
        }
        if all {
            w.key("keys")?;
            self.keys(w)?;
        }
        w.text("list_request", Some(self.request))?;
        w.key("load_warnings")?;
        w.begin('[')?;
        for code in self.warnings() {
            w.item()?;
            w.string(code)?;
        }
        w.end(']')?;
        w.field("load_warnings_total", &json!(self.load.warnings.len()))?;
        w.field("ok", &env["ok"])?;
        if !all {
            w.key("points")?;
            self.declarations(w)?;
        }
        w.text("root", Some(&self.interface.root))?;
        for k in ["schema", "stages", "tool"] {
            if let Some(v) = env.get(k) {
                w.field(k, v)?;
            }
        }
        w.end('}')
    }
    fn human(&self, w: &mut Writer, env: &Envelope) -> Result<()> {
        let s = self.summary;
        let label = match self.request {
            "on" if s.listed == 0 => "on (no executable declarations)",
            "on" => "on",
            "explicit-off" => "explicitly off",
            _ => "off by default",
        };
        let plural = |n| if n == 1 { "" } else { "s" };
        writeln!(
            w,
            "List: {label} · {} of {} declaration{} listed · {} connector{} · {} required input{} · {} receipt{} · {} alias{}",
            s.listed,
            s.declarations,
            plural(s.declarations),
            s.total,
            plural(s.total),
            s.required_inputs,
            plural(s.required_inputs),
            s.receipts,
            plural(s.receipts),
            s.aliases,
            if s.aliases == 1 { "" } else { "es" }
        )?;
        writeln!(
            w,
            "Connectors: AI {} AO {} DI {} DO {} EI {} EO {}",
            s.analog_inputs,
            s.analog_outputs,
            s.digital_inputs,
            s.digital_outputs,
            s.enumerated_inputs,
            s.enumerated_outputs
        )?;
        w.write_str(
            "All views: oce points --all <file> or Engine::io() · Evidence: oce doc <file>\nRoot: ",
        )?;
        w.string(&self.interface.root)?;
        w.write_str(" · ID: ")?;
        w.string(&self.content_id)?;
        w.write_str(" · Device: ")?;
        w.optional(self.device())?;
        writeln!(
            w,
            "\nLoad warnings: {} of {}",
            self.warnings().count(),
            self.load.warnings.len()
        )?;
        for code in self.warnings() {
            w.write_str("  ")?;
            w.string(code)?;
            w.write_char('\n')?;
        }
        diagnostics(w, env)?;
        self.declarations(w)?;
        if self.view != View::Listed {
            self.connectors(w)?;
            self.keys(w)?;
        }
        Ok(())
    }
}

fn diagnostics(w: &mut Writer, env: &Envelope) -> Result<()> {
    if let Some(stages) = env.get("stages") {
        w.write_str("Stages: ")?;
        w.value(stages)?;
        w.write_char('\n')?;
    }
    for key in ["findings", "errors"] {
        if let Some(entries) = env[key].as_array() {
            for entry in entries {
                write!(w, "{key}: ")?;
                w.value(entry)?;
                w.write_char('\n')?;
            }
        }
    }
    Ok(())
}

fn rendering(env: &Envelope, exit: Exit) -> Result<String> {
    let mut w = Writer::new(true, LIMIT);
    diagnostics(&mut w, env)?;
    write!(w, "oce {} ", env["command"].as_str().unwrap_or_default())?;
    w.value(&env["input"])?;
    w.write_str(match exit {
        Exit::Yes => ": loaded",
        Exit::No => ": error findings",
        Exit::Error => ": refused",
    })?;
    w.finish()
}

fn product(
    report: Report,
    inventory: Option<&Inventory<'_>>,
    json: bool,
    render: bool,
    limit: usize,
) -> Result<Outcome> {
    if report.findings_overflowed() {
        return Err(Failure::Size);
    }
    let exit = if report.has_errors() {
        Exit::Error
    } else if report.has_error_finding() {
        Exit::No
    } else {
        Exit::Yes
    };
    let command = report.command();
    let env = report.into_envelope(exit == Exit::Yes);
    let mut w = Writer::new(!json && inventory.is_some(), limit);
    if let Some(rows) = inventory {
        if json {
            rows.json(&mut w, &env)?;
        } else {
            rows.human(&mut w, &env)?;
        }
    } else {
        w.begin('{')?;
        for (key, value) in &env {
            w.field(key, value)?;
        }
        w.end('}')?;
    }
    let bytes = w.finish()?.into_bytes();
    // No inventory DOM or second spelling is retained by finish.
    let mut out = Outcome::verdict(exit, Report::new(command, None), bytes);
    if render {
        out.rendering = Some(
            rendering(&env, exit)
                .unwrap_or_else(|_| "oce: diagnostic rendering exceeds 33554432 bytes\n".into()),
        );
    }
    Ok(out)
}

pub(crate) fn run(
    args: &CheckArgs,
    view: View,
    json: bool,
    render: bool,
    streams: &mut Streams<'_>,
) -> Outcome {
    let command = if view == View::Doc { "doc" } else { "points" };
    let form = id::form_of(&args.file, args.from);
    let fresh = || {
        let mut report = report_for(command, &args.file);
        report.set("form", json!(form.as_ref().ok().map(|f| id::form_name(*f))));
        report
    };
    let mut attempt = || {
        let mut report = fresh();
        let form = match &form {
            Ok(f) => *f,
            Err((code, detail)) => {
                report.error(code, detail.to_string(), None);
                return product(report, None, true, render, LIMIT);
            }
        };
        let Ok(cxf) = id::document(
            &args.file,
            args.namespace.as_deref(),
            form,
            streams,
            &mut report,
        ) else {
            return product(report, None, true, render, LIMIT);
        };
        let (engine, load, mut edition) =
            match id::load_edition(&cxf, "document", oce_api::ExecutionMode::Reference) {
                Ok(loaded) => loaded,
                Err(fault) => {
                    fault.record(&mut report, "input");
                    return product(report, None, true, render, LIMIT);
                }
            };
        drop(cxf);
        let durable = edition
            .model
            .inventory
            .take()
            .ok_or(Failure::Inconsistent)?;
        drop(edition);
        let id = match id::content_id(&engine) {
            Ok(id) => id,
            Err(fault) => {
                fault.record(&mut report, "input");
                return product(report, None, true, render, LIMIT);
            }
        };
        let inventory = Inventory::new(&engine, &load, &durable, id.to_string(), view);
        drop(durable);
        assembled(report, inventory, json, render)
    };
    let failure = match attempt() {
        Ok(out) => return out,
        Err(f) => f,
    };
    refusal(fresh(), failure, render).unwrap_or_else(|_| {
        // Even a synthetic argv larger than the OS limit cannot force unbounded output.
        let mut fallback = Report::new(command, None);
        fallback.set("form", Value::Null);
        refusal(fallback, Failure::Size, render).expect("constant refusal fits")
    })
}

fn assembled(
    report: Report,
    inventory: Result<Inventory<'_>>,
    json: bool,
    render: bool,
) -> Result<Outcome> {
    match inventory {
        Ok(rows) => product(report, Some(&rows), json, render, LIMIT),
        Err(failure) => refusal(report, failure, render),
    }
}

fn refusal(mut report: Report, failure: Failure, render: bool) -> Result<Outcome> {
    match failure {
        Failure::Size => report.error(
            codes::REPORT_TOO_LARGE,
            "selected stdout exceeds 33554432 bytes",
            None,
        ),
        Failure::Inconsistent => report.error(
            codes::INVENTORY_INCONSISTENT,
            "inconsistent inventory or topology",
            None,
        ),
        Failure::Ports(cause, detail) => report.error_at(
            codes::CLASS_PORTS_REFUSED,
            detail,
            None,
            &Facts {
                cause: Some(cause),
                ..Facts::about("input")
            },
        ),
    }
    product(report, None, true, render, LIMIT)
}
