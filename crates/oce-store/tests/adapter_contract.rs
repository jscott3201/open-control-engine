//! A single-point adapter, independent of `MemStore`. Its durable image stands in for the
//! backend between opens; snapshot reads translate a backend value into a public `PointSample`.

use std::sync::Mutex;

use oce_store::host::persist_loaded_model;
use oce_store::*;

const POINT: &str = "ahu.TOut";
const HANDLE: PointHandle = PointHandle(73);

#[derive(Default, Clone)]
struct Image {
    model: Option<ResolvedModel>,
    point: Option<(OcValue, PointStatus, u64)>,
    equipment: Option<EquipmentDto>,
    relation: Option<RelationDto>,
    payload: Option<SemanticPayloadDto>,
}

struct Adapter<'a> {
    durable: &'a Mutex<Image>,
    live: Mutex<Image>,
}

impl<'a> Adapter<'a> {
    fn open(durable: &'a Mutex<Image>) -> Self {
        Self {
            durable,
            live: Mutex::default(),
        }
    }
}

impl Durable for Adapter<'_> {
    fn recover(&self) -> StoreResult<()> {
        let mut live = self.live.lock().unwrap();
        live.clone_from(&self.durable.lock().unwrap());
        Ok(())
    }

    fn commit(&self) -> StoreResult<()> {
        let live = self.live.lock().unwrap();
        self.durable.lock().unwrap().clone_from(&live);
        Ok(())
    }

    fn flush(&self) -> StoreResult<()> {
        let live = self.live.lock().unwrap();
        self.durable.lock().unwrap().point.clone_from(&live.point);
        Ok(())
    }
}

impl ModelStore for Adapter<'_> {
    fn save_model(&self, model: &ResolvedModel) -> StoreResult<()> {
        self.live.lock().unwrap().model = Some(model.clone());
        Ok(())
    }

    fn load_model(&self, id: &DomainKey) -> StoreResult<ResolvedModel> {
        self.live
            .lock()
            .unwrap()
            .model
            .as_ref()
            .filter(|m| &m.model_id == id)
            .cloned()
            .ok_or_else(|| StoreError::ModelNotLoaded { key: id.clone() })
    }

    fn list_models(&self) -> StoreResult<Vec<DomainKey>> {
        Ok(self
            .live
            .lock()
            .unwrap()
            .model
            .iter()
            .map(|m| m.model_id.clone())
            .collect())
    }

    fn delete_model(&self, _: &DomainKey) -> StoreResult<()> {
        Err(StoreError::Unsupported { detail: "delete" })
    }
}

struct Snapshot(Option<(OcValue, PointStatus, u64)>);

impl PointSnapshot for Snapshot {
    fn read_resolved(&self, handle: PointHandle) -> Option<PointSample> {
        if handle != HANDLE {
            return None;
        }
        let (value, status, time) = self.0.as_ref()?;
        Some(PointSample::new(value.clone(), *status, *time))
    }

    fn read_by_key(&self, key: &DomainKey) -> Option<PointSample> {
        if key.as_str() != POINT {
            return None;
        }
        self.read_resolved(HANDLE)
    }
}

impl PointStore for Adapter<'_> {
    fn resolve_points(&self, keys: &[DomainKey]) -> StoreResult<Vec<PointHandle>> {
        if self.live.lock().unwrap().model.is_none() {
            return Err(StoreError::Validation {
                detail: "resolve before model save".into(),
            });
        }
        keys.iter()
            .map(|key| {
                if key.as_str() == POINT {
                    Ok(HANDLE)
                } else {
                    Err(StoreError::NotFound { key: key.clone() })
                }
            })
            .collect()
    }

    fn snapshot(&self) -> StoreResult<Box<dyn PointSnapshot>> {
        Ok(Box::new(Snapshot(self.live.lock().unwrap().point.clone())))
    }

    fn write_points(&self, batch: &[PointWrite]) -> StoreResult<usize> {
        let mut live = self.live.lock().unwrap();
        for write in batch {
            if write.key.as_str() != POINT {
                return Err(StoreError::NotFound {
                    key: write.key.clone(),
                });
            }
            let sample = &write.sample;
            let point = Some((sample.value.clone(), sample.status, sample.at_unix_nanos));
            match write.durability {
                Durability::Critical => self.durable.lock().unwrap().point = point.clone(),
                Durability::Telemetry => (),
            }
            live.point = point;
        }
        Ok(batch.len())
    }
}

#[test]
fn point_metadata_is_optional_for_rows_and_template_requirements() {
    let row = PointListRow::new(
        DomainKey::new(POINT),
        "Outside temperature",
        PointType::Ai,
        None,
    );
    assert!(row.controlled_device.is_none());
    assert!(row.description.is_none());

    let required = TemplatePointReq::new(PointValueType::Real, PointDirection::In);
    assert!(required.quantity.is_none());
}

impl SemanticStore for Adapter<'_> {
    fn upsert_equipment(&self, eq: &EquipmentDto) -> StoreResult<()> {
        self.live.lock().unwrap().equipment = Some(eq.clone());
        Ok(())
    }

    fn add_relation(&self, rel: &RelationDto) -> StoreResult<()> {
        if rel.kind != RelationKind::HasPoint {
            return Err(StoreError::Unsupported {
                detail: "relation kind",
            });
        }
        self.live.lock().unwrap().relation = Some(rel.clone());
        Ok(())
    }

    fn put_semantic_payload(&self, payload: &SemanticPayloadDto) -> StoreResult<()> {
        self.live.lock().unwrap().payload = Some(payload.clone());
        Ok(())
    }

    fn get_semantic_payloads(&self, subject: &DomainKey) -> StoreResult<Vec<SemanticPayloadDto>> {
        Ok(self
            .live
            .lock()
            .unwrap()
            .payload
            .iter()
            .filter(|p| &p.subject == subject)
            .cloned()
            .collect())
    }

    fn point_list(&self, device: Option<&str>) -> StoreResult<Vec<PointListRow>> {
        let image = self.live.lock().unwrap();
        let Some(rel) = &image.relation else {
            return Ok(vec![]);
        };
        if device.is_some_and(|d| d != rel.src.as_str()) {
            return Ok(vec![]);
        }
        Ok(vec![
            PointListRow::new(
                rel.dst.clone(),
                "Outside temperature",
                PointType::Ai,
                Some(PortSettings {
                    hardwired: Some(true),
                    trend: Some(TrendRequest {
                        interval: 0.25,
                        enable: Some(false),
                    }),
                    physical: Some(Physical::Sensor),
                }),
            )
            .with_controlled_device(rel.src.as_str())
            .with_description("North wall sensor"),
        ])
    }

    fn retrieve(&self, query: &SemanticQuery) -> StoreResult<Vec<RetrievalHit>> {
        match query {
            SemanticQuery::TagContains { containment_json } => Ok(self
                .live
                .lock()
                .unwrap()
                .equipment
                .iter()
                .filter(|e| e.tags_json == *containment_json)
                .map(|e| RetrievalHit::new(e.key.clone(), 1.0))
                .collect()),
            _ => Err(StoreError::RetrievalUnsupported {
                detail: "only exact tags",
            }),
        }
    }

    fn match_template(&self, required: &[TemplatePointReq]) -> StoreResult<Vec<DomainKey>> {
        let [req] = required else {
            return Ok(vec![]);
        };
        if req.value_type != PointValueType::Real
            || req.direction != PointDirection::In
            || req.quantity.as_deref().is_some_and(|q| q != "Temperature")
        {
            return Ok(vec![]);
        }
        Ok(self
            .live
            .lock()
            .unwrap()
            .equipment
            .iter()
            .map(|e| e.key.clone())
            .collect())
    }
}

#[test]
fn populated_inventory_survives_commit_and_recovery() -> StoreResult<()> {
    // Hand-authored storage contract: one sensor fans out to both Add inputs,
    // and the output alias owns a disabled trend. No engine projection is needed.
    let raw = include_bytes!("fixtures/fanout_inventory.json");
    let durable = Mutex::default();
    let expected = {
        let model: ResolvedModel = serde_json::from_slice(raw).unwrap();
        let writer = Adapter::open(&durable);
        writer.save_model(&model)?;
        writer.commit()?;
        serde_json::to_vec(&model).unwrap()
    };
    let reader = Adapter::open(&durable);
    reader.recover()?;
    let key = DomainKey::new("urn:site:Plant.M");
    let model = reader.load_model(&key)?;
    assert_eq!(serde_json::to_vec(&model).unwrap(), expected);
    let inventory = model.inventory.unwrap();
    assert_eq!(inventory.root, key);
    let root = inventory.settings.unwrap();
    assert_eq!(root.generate_pointlist, Some(true));
    assert_eq!(root.controlled_device.as_deref(), Some("AHU"));
    let [input, output] = inventory.declarations.as_slice() else {
        panic!("expected input and output")
    };
    assert_eq!(input.key.as_str(), "urn:site:Plant.M.u");
    assert!(input.required && input.listed && output.receipt && output.listed);
    let settings = input.settings.unwrap();
    assert_eq!(settings.physical, Some(Physical::Sensor));
    assert!(settings.requests_hardwiring());
    assert_eq!(
        input
            .records
            .iter()
            .map(|r| r.payload.as_str())
            .collect::<Vec<_>>(),
        ["z", "a"]
    );
    let point = model.points.iter().find(|p| p.key == input.key).unwrap();
    assert_eq!(
        point.domain,
        SignalDomain::Real {
            min: Some((-0.0_f64).to_bits()),
            max: Some(12.5_f64.to_bits())
        }
    );
    assert_eq!(input.domain, Some(point.domain));
    assert_eq!(input.links.len(), 2);
    assert_eq!(point.endpoints.len(), 2);
    for (port, endpoint) in point.endpoints.iter().enumerate() {
        assert_eq!(endpoint.owner.as_ref(), "urn:site:Plant.M.add");
        assert_eq!(endpoint.port, port);
        assert_eq!(
            endpoint.iri.as_ref(),
            format!("urn:site:Plant.M.add.u{}", port + 1)
        );
        assert_eq!(input.links[port].as_str(), endpoint.iri.as_ref());
    }
    let driver = DomainKey::new("urn:site:Plant.M.add.y");
    assert_eq!(output.driver.as_ref(), Some(&driver));
    assert_eq!(output.links, [driver]);
    let settings = output.settings.unwrap();
    assert_eq!(settings.hardwired, None);
    assert!(!settings.requests_hardwiring());
    let trend = settings.trend.unwrap();
    assert_eq!(trend.cadence(), TrendCadence::Periodic(0.25));
    assert!(!trend.enabled());
    Ok(())
}

#[test]
fn recovery_precedes_the_fresh_save_and_minted_handles_read_durable_quality() -> StoreResult<()> {
    let durable = Mutex::default();
    let inputs = [(POINT, PointValueType::Real)];
    let mut model = ResolvedModel {
        inventory: None,
        model_id: DomainKey::new("ahu"),
        schema_rev: 1,
        classes: vec![],
        blocks: vec![],
        points: vec![],
        connections: vec![],
        containment: vec![],
    };
    let key = DomainKey::new(POINT);
    {
        let adapter = Adapter::open(&durable);
        persist_loaded_model(&adapter, &model, inputs)?;
        adapter.commit()?;
        let critical = PointSample::new(OcValue::Real(-4.5), PointStatus::Fault, 125);
        let telemetry = PointSample::new(OcValue::Real(11.0), PointStatus::Ok, 130);
        assert_eq!(
            adapter.write_points(&[
                PointWrite::new(key.clone(), critical, Durability::Critical),
                PointWrite::new(key.clone(), telemetry, Durability::Telemetry),
            ])?,
            2
        );
    } // Restart before flushing the newer sample.
    let adapter = Adapter::open(&durable);
    model.schema_rev = 2;
    let handles = persist_loaded_model(&adapter, &model, inputs)?;
    assert_eq!(adapter.load_model(&model.model_id)?.schema_rev, 2);
    assert_eq!(handles, [PointHandle(73)]);
    let snapshot = adapter.snapshot()?;
    for sample in [
        snapshot.read_by_key(&key),
        snapshot.read_resolved(handles[0]),
    ] {
        let sample = sample.expect("durable point");
        assert_eq!(sample.value, OcValue::Real(-4.5));
        assert_eq!(sample.status, PointStatus::Fault);
        assert_eq!(sample.at_unix_nanos, 125);
    }
    assert!(snapshot.read_resolved(PointHandle(0)).is_none());
    Ok(())
}

#[test]
fn semantic_requests_and_returned_rows_use_the_public_adapter_contract() -> StoreResult<()> {
    let durable = Mutex::default();
    let adapter = Adapter::open(&durable);
    let store: &dyn Store = &adapter;
    let ahu = DomainKey::new("ahu");
    let point = DomainKey::new(POINT);
    let tags = r#"{"ahu":true}"#;
    let equipment = EquipmentDto::new(ahu.clone())
        .with_subtype("AHU")
        .with_tags_json(tags)
        .with_embedding(vec![0.25]);
    store.upsert_equipment(&equipment)?;
    store.add_relation(&RelationDto::new(
        ahu.clone(),
        point.clone(),
        RelationKind::HasPoint,
    ))?;
    let payload =
        SemanticPayloadDto::new(ahu.clone(), "Brick", "text/turtle", "raw\n").with_version("1.3");
    store.put_semantic_payload(&payload)?;
    let payloads = store.get_semantic_payloads(&ahu)?;
    let [stored] = payloads.as_slice() else {
        panic!("expected one payload")
    };
    assert_eq!(stored.payload, "raw\n");
    assert_eq!(stored.version.as_deref(), Some("1.3"));

    let rows = store.point_list(Some("ahu"))?;
    let [row] = rows.as_slice() else {
        panic!("expected one point")
    };
    assert_eq!(row.point, point);
    assert_eq!(row.name, "Outside temperature");
    assert_eq!(row.point_type, PointType::Ai);
    assert_eq!(row.controlled_device.as_deref(), Some("ahu"));
    let settings = row.settings.unwrap();
    assert_eq!(settings.hardwired, Some(true));
    assert_eq!(
        settings.trend,
        Some(TrendRequest {
            interval: 0.25,
            enable: Some(false)
        })
    );
    assert_eq!(row.description.as_deref(), Some("North wall sensor"));

    let hits = store.retrieve(&SemanticQuery::TagContains {
        containment_json: tags.into(),
    })?;
    let [hit] = hits.as_slice() else {
        panic!("expected one hit")
    };
    assert_eq!(hit.key, ahu);
    assert_eq!(hit.score.to_bits(), 1.0_f64.to_bits());
    let query = SemanticQuery::FuzzyText {
        query: "ahu".into(),
        k: 1,
    };
    assert!(matches!(
        store.retrieve(&query),
        Err(StoreError::RetrievalUnsupported {
            detail: "only exact tags"
        })
    ));
    let req = TemplatePointReq::new(PointValueType::Real, PointDirection::In)
        .with_quantity("Temperature");
    assert_eq!(store.match_template(&[req])?, [ahu]);
    Ok(())
}
