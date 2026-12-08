use std::future::Future;

use serde::Deserialize;
use serde_json::{Value, json};

use crate::actor::ActorId;
use crate::client::Client;
use crate::error::{Error, Result};
use crate::front::Front;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Worker {
    PrettyPrint,
    Parser,
    Search,
    SourceMap,
}

impl Worker {
    const fn name(self) -> &'static str {
        match self {
            Worker::PrettyPrint => "prettyPrint",
            Worker::Parser => "parser",
            Worker::Search => "search",
            Worker::SourceMap => "sourceMap",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrettySource {
    pub code: String,
    #[serde(default)]
    pub source_map: Value,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CensusGrouping {
    CoarseType,
    AllocationStack,
    InvertedAllocationStack,
    InternalType,
}

impl CensusGrouping {
    #[must_use]
    pub fn breakdown(self) -> Value {
        let count = json!({ "by": "count", "count": true, "bytes": true });
        match self {
            CensusGrouping::CoarseType => json!({
                "by": "coarseType",
                "objects": { "by": "objectClass", "then": count, "other": count },
                "strings": count,
                "scripts": { "by": "filename", "then": count, "noFilename": count },
                "other": { "by": "internalType", "then": count },
                "domNode": { "by": "descriptiveType", "then": count },
            }),
            CensusGrouping::AllocationStack | CensusGrouping::InvertedAllocationStack => json!({
                "by": "allocationStack",
                "then": count,
                "noStack": count,
            }),
            CensusGrouping::InternalType => json!({ "by": "internalType", "then": count }),
        }
    }

    #[must_use]
    pub fn is_inverted(self) -> bool {
        self == CensusGrouping::InvertedAllocationStack
    }
}

#[derive(Clone, Debug, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CensusNode {
    #[serde(default)]
    pub name: Value,
    #[serde(default)]
    pub bytes: i64,
    #[serde(default)]
    pub total_bytes: i64,
    #[serde(default)]
    pub count: i64,
    #[serde(default)]
    pub total_count: i64,
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub report_leaf_index: Option<Value>,
    #[serde(default)]
    pub children: Option<Vec<CensusNode>>,
}

#[derive(Clone, Debug, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DominatorNode {
    pub node_id: u64,
    #[serde(default)]
    pub label: Vec<Value>,
    #[serde(default)]
    pub shallow_size: u64,
    #[serde(default)]
    pub retained_size: u64,
    #[serde(default)]
    pub parent_id: Option<u64>,
    #[serde(default)]
    pub more_children_available: bool,
    #[serde(default)]
    pub children: Option<Vec<DominatorNode>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tools(Front);

impl Tools {
    #[must_use]
    pub fn new(client: &Client, actor: ActorId) -> Tools {
        Tools(Front::new(client, actor))
    }

    pub fn worker_task(
        &self,
        worker: Worker,
        task: &str,
        args: Value,
    ) -> impl Future<Output = Result<Value>> + Send + 'static + use<> {
        self.0.field(
            "workerTask",
            json!({ "worker": worker.name(), "task": task, "args": args }),
            "result",
        )
    }

    pub fn pretty_print(
        &self,
        url: &str,
        text: &str,
        indent: u32,
    ) -> impl Future<Output = Result<PrettySource>> + Send + 'static + use<> {
        let reply = self.worker_task(
            Worker::PrettyPrint,
            "prettyPrint",
            json!([{ "url": url, "indent": " ".repeat(indent as usize), "sourceText": text }]),
        );
        let actor = self.0.actor().clone();
        async move {
            serde_json::from_value(reply.await?).map_err(|error| Error::malformed(&actor, error))
        }
    }

    pub fn capture_profile(&self) -> impl Future<Output = Result<String>> + Send + 'static + use<> {
        self.0.field("captureProfile", json!({}), "gzipped")
    }

    pub fn snapshot_path(
        &self,
        snapshot: &str,
    ) -> impl Future<Output = Result<String>> + Send + 'static + use<> {
        self.0
            .field("snapshotPath", json!({ "snapshotId": snapshot }), "path")
    }

    pub fn read_snapshot(
        &self,
        path: &str,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done("readHeapSnapshot", json!({ "path": path }))
    }

    pub fn delete_snapshot(
        &self,
        path: &str,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done("deleteHeapSnapshot", json!({ "path": path }))
    }

    pub fn snapshot_time(
        &self,
        path: &str,
    ) -> impl Future<Output = Result<Option<f64>>> + Send + 'static + use<> {
        self.0
            .field("getCreationTime", json!({ "path": path }), "time")
    }

    pub fn census(
        &self,
        path: &str,
        grouping: CensusGrouping,
        filter: &str,
    ) -> impl Future<Output = Result<CensusNode>> + Send + 'static + use<> {
        self.0.field(
            "takeCensus",
            json!({
                "path": path,
                "breakdown": grouping.breakdown(),
                "inverted": grouping.is_inverted(),
                "filter": filter,
            }),
            "report",
        )
    }

    pub fn census_diff(
        &self,
        first: &str,
        second: &str,
        grouping: CensusGrouping,
        filter: &str,
    ) -> impl Future<Output = Result<CensusNode>> + Send + 'static + use<> {
        self.0.field(
            "takeCensusDiff",
            json!({
                "first": first,
                "second": second,
                "breakdown": grouping.breakdown(),
                "inverted": grouping.is_inverted(),
                "filter": filter,
            }),
            "report",
        )
    }

    pub fn compute_dominators(
        &self,
        path: &str,
    ) -> impl Future<Output = Result<u64>> + Send + 'static + use<> {
        self.0
            .field("computeDominatorTree", json!({ "path": path }), "id")
    }

    pub fn dominator_tree(
        &self,
        tree: u64,
    ) -> impl Future<Output = Result<DominatorNode>> + Send + 'static + use<> {
        self.0.field(
            "getDominatorTree",
            json!({
                "id": tree,
                "breakdown": CensusGrouping::CoarseType.breakdown(),
                "maxDepth": 4,
                "maxSiblings": 15,
                "maxRetainingPaths": 0,
            }),
            "tree",
        )
    }

    pub fn dominated(
        &self,
        tree: u64,
        node: u64,
        start: u64,
    ) -> impl Future<Output = Result<(Vec<DominatorNode>, bool)>> + Send + 'static + use<> {
        let reply = self.0.call::<Value>(
            "getImmediatelyDominated",
            json!({
                "id": tree,
                "breakdown": CensusGrouping::CoarseType.breakdown(),
                "nodeId": node,
                "startIndex": start,
                "maxCount": 50,
                "maxRetainingPaths": 0,
            }),
        );
        async move {
            let reply = reply.await?;
            Ok((
                reply
                    .get("nodes")
                    .and_then(|nodes| serde_json::from_value(nodes.clone()).ok())
                    .unwrap_or_default(),
                reply
                    .get("moreChildrenAvailable")
                    .and_then(Value::as_bool)
                    .unwrap_or_default(),
            ))
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProfilerSettings {
    pub entries: u64,
    pub interval: f64,
    pub features: Vec<String>,
    pub threads: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Perf(Front);

impl Perf {
    #[must_use]
    pub fn new(client: &Client, actor: ActorId) -> Perf {
        Perf(Front::new(client, actor))
    }

    #[must_use]
    pub fn actor(&self) -> &ActorId {
        self.0.actor()
    }

    pub fn start(
        &self,
        settings: &ProfilerSettings,
    ) -> impl Future<Output = Result<bool>> + Send + 'static + use<> {
        self.0.field(
            "startProfiler",
            json!({
                "entries": settings.entries,
                "interval": settings.interval,
                "features": settings.features,
                "threads": settings.threads,
                "duration": 0,
            }),
            "value",
        )
    }

    pub fn discard(&self) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done("stopProfilerAndDiscardProfile", json!({}))
    }

    pub fn is_active(&self) -> impl Future<Output = Result<bool>> + Send + 'static + use<> {
        self.0.field("isActive", json!({}), "value")
    }

    pub fn is_supported(&self) -> impl Future<Output = Result<bool>> + Send + 'static + use<> {
        self.0.field("isSupportedPlatform", json!({}), "value")
    }

    pub fn features(&self) -> impl Future<Output = Result<Vec<String>>> + Send + 'static + use<> {
        self.0.field("getSupportedFeatures", json!({}), "value")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Memory(Front);

impl Memory {
    #[must_use]
    pub fn new(client: &Client, actor: ActorId) -> Memory {
        Memory(Front::new(client, actor))
    }

    pub fn attach(&self) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done("attach", json!({}))
    }

    pub fn save_snapshot(&self) -> impl Future<Output = Result<String>> + Send + 'static + use<> {
        self.0.field(
            "saveHeapSnapshot",
            json!({ "boundaries": null }),
            "snapshotId",
        )
    }

    pub fn force_garbage_collection(
        &self,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done("forceGarbageCollection", json!({}))
    }

    pub fn force_cycle_collection(
        &self,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done("forceCycleCollection", json!({}))
    }

    pub fn start_allocations(&self) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done(
            "startRecordingAllocations",
            json!({ "options": { "probability": 1.0, "maxLogLength": 1, "drainAllocationsTimeout": null } }),
        )
    }

    pub fn stop_allocations(&self) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done("stopRecordingAllocations", json!({}))
    }

    pub fn measure(&self) -> impl Future<Output = Result<Value>> + Send + 'static + use<> {
        self.0.call("measure", json!({}))
    }
}
