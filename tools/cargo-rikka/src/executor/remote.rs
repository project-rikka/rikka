use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use bytes::Bytes;
use futures_util::{StreamExt, TryStreamExt, stream};
use prost::Message;
use tokio::sync::Semaphore;
use tonic::metadata::{Ascii, Binary, MetadataValue};
use tonic::transport::{Channel, ClientTlsConfig, Endpoint};
use tonic::{Code, Request};

use super::{Blobbed, Finished, Origin, finish};
use crate::actions::{Action, Sealed};
use crate::protocol::asset::fetch_client::FetchClient;
use crate::protocol::asset::{FetchBlobRequest, Qualifier};
use crate::protocol::google::bytestream::byte_stream_client::ByteStreamClient;
use crate::protocol::google::bytestream::{ReadRequest, WriteRequest};
use crate::protocol::google::longrunning::operation;
use crate::protocol::reapi::action_cache_client::ActionCacheClient;
use crate::protocol::reapi::content_addressable_storage_client::ContentAddressableStorageClient;
use crate::protocol::reapi::execution_client::ExecutionClient;
use crate::protocol::reapi::{
    self, BatchUpdateBlobsRequest, ExecuteRequest, ExecuteResponse, FindMissingBlobsRequest,
    GetActionResultRequest, SplitBlobRequest, batch_update_blobs_request, chunking_function,
    compressor, digest_function,
};
use crate::settings::Key;
use crate::store::Store;
use crate::toolchain::{Image, Images};
use crate::tree::{Blobs, Digest, File, Folder, Source};

const SERVICE: &str = "https://remote.buildbuddy.io";
const KEY_HEADER: &str = "x-buildbuddy-api-key";
const SHA256: i32 = digest_function::Value::Sha256 as i32;
const ZSTD: i32 = compressor::Value::Zstd as i32;
const COMPRESSION_LEVEL: i32 = 3;
const BATCH_BYTES: usize = 3_000_000;
const EAGER_BYTES: u64 = 1_000_000;
const STREAM_CHUNK: usize = 1 << 20;
const PARALLEL_STEPS: usize = 240;
const PARALLEL_UPLOADS: usize = 16;
const PARALLEL_DOWNLOADS: usize = 24;
const CHUNKED_BYTES: u64 = 8 << 20;
const CONNECTIONS: usize = 4;
const EXECUTION_LIMIT: Duration = Duration::from_secs(1800);
const CONNECT_LIMIT: Duration = Duration::from_secs(20);
const PING_EVERY: Duration = Duration::from_secs(20);
const PING_LIMIT: Duration = Duration::from_secs(20);
const ATTEMPTS: u32 = 5;
const FIRST_PAUSE: Duration = Duration::from_millis(200);
const METADATA_HEADER: &str = "build.bazel.remote.execution.v2.requestmetadata-bin";
const TOOL: &str = "cargo-rikka";
const FRESH_RUNNERS: usize = 3;
const CANNOT_START: std::ops::RangeInclusive<i32> = 126..=127;
const TOOLCHAIN_UNREADABLE: [&str; 5] = [
    r"executable file `\/nix\/store\/",
    "unsupported builtin codegen backend",
    "can't find crate for `core`",
    "can't find crate for `std`",
    "mkdir: command not found",
];

#[derive(Debug)]
pub(crate) struct Remote {
    channels: Vec<Channel>,
    next: AtomicU64,
    key: MetadataValue<Ascii>,
    invocation: MetadataValue<Binary>,
    store: Arc<Store>,
    images: Images,
    running: Semaphore,
    sent: AtomicU64,
    received: AtomicU64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Runner {
    Recycled,
    Fresh,
}

impl Remote {
    pub(crate) fn connect(key: &Key, images: Images, store: Store) -> Result<Self> {
        let mut key: MetadataValue<Ascii> = key
            .as_str()
            .parse()
            .context("the BuildBuddy API key is not ASCII")?;
        key.set_sensitive(true);
        let channels = (0..CONNECTIONS)
            .map(|_| {
                Ok(Endpoint::from_static(SERVICE)
                    .tls_config(ClientTlsConfig::new().with_enabled_roots())?
                    .connect_timeout(CONNECT_LIMIT)
                    .http2_keep_alive_interval(PING_EVERY)
                    .keep_alive_timeout(PING_LIMIT)
                    .http2_adaptive_window(true)
                    .tcp_nodelay(true)
                    .connect_lazy())
            })
            .collect::<Result<_>>()?;
        let invocation = reapi::RequestMetadata {
            tool_details: Some(reapi::ToolDetails {
                tool_name: TOOL.to_owned(),
                tool_version: env!("CARGO_PKG_VERSION").to_owned(),
            }),
            tool_invocation_id: uuid::Uuid::new_v4().to_string(),
            ..Default::default()
        };
        Ok(Self {
            channels,
            next: AtomicU64::new(0),
            key,
            invocation: MetadataValue::from_bytes(&invocation.encode_to_vec()),
            store: Arc::new(store),
            images,
            running: Semaphore::new(PARALLEL_STEPS),
            sent: AtomicU64::new(0),
            received: AtomicU64::new(0),
        })
    }

    pub(crate) fn store(&self) -> &Store {
        &self.store
    }

    fn platform(&self, action: &Action, runner: Runner) -> reapi::Platform {
        let image = match action.image {
            Image::Core => &self.images.core,
            Image::Cross => &self.images.cross,
            Image::Graphics => &self.images.graphics,
        };
        let recycle = match runner {
            Runner::Recycled => "true",
            Runner::Fresh => "false",
        };
        let mut properties = vec![
            ("OSFamily", "Linux".to_owned()),
            ("container-image", format!("docker://{image}")),
            ("network", "off".to_owned()),
            ("recycle-runner", recycle.to_owned()),
        ];
        if action.cpus > 1 {
            properties.push(("EstimatedCPU", action.cpus.to_string()));
        }
        if let Some(memory) = action.memory {
            properties.push(("EstimatedMemory", memory.to_owned()));
        }
        properties.sort();
        reapi::Platform {
            properties: properties
                .into_iter()
                .map(|(name, value)| reapi::platform::Property {
                    name: name.to_owned(),
                    value,
                })
                .collect(),
        }
    }

    pub(crate) async fn run(&self, action: &Action) -> Result<Finished> {
        let mut finished = self.run_on(action, Runner::Recycled).await?;
        for _ in 0..FRESH_RUNNERS {
            if !is_runner_broken(&finished) {
                break;
            }
            finished = self.run_on(action, Runner::Fresh).await?;
        }
        Ok(finished)
    }

    pub(crate) fn traffic(&self) -> (u64, u64) {
        (
            self.sent.load(Ordering::Relaxed),
            self.received.load(Ordering::Relaxed),
        )
    }

    async fn run_on(&self, action: &Action, runner: Runner) -> Result<Finished> {
        let sealed = action.seal(&self.platform(action, runner));
        if let Some(result) = self.store.result(&sealed.digest) {
            return self.finish(result, Origin::Remembered).await;
        }
        let _permit = self.running.acquire().await?;
        let mut missing = self.unknown(&sealed, &action.lent);
        let eager = missing.keys().map(|digest| digest.size).sum::<u64>() <= EAGER_BYTES;
        let (cached, uploaded) = tokio::join!(self.cached(&sealed.digest), async {
            match eager {
                true => self.upload(&missing).await,
                false => Ok(()),
            }
        });
        uploaded?;
        if let Some(result) = cached? {
            self.store.remember(&sealed.digest, &result)?;
            return self.finish(result, Origin::Cached).await;
        }
        if !eager {
            self.provide(&missing).await?;
        }
        let mut resent = false;
        loop {
            match self.persist(|| self.execute(&sealed.digest)).await {
                Ok(result) => {
                    let took = worker_time(&result);
                    if result.exit_code == 0 {
                        self.store.remember(&sealed.digest, &result)?;
                    }
                    return self.finish(result, Origin::Executed(took)).await;
                }
                Err(status) if is_missing_blob(&status) && !resent => {
                    resent = true;
                    missing = everything(&sealed, &action.lent);
                    self.send_missing(&missing).await?;
                }
                Err(status) if is_missing_blob(&status) => {
                    bail!(LostBlobs(format!(
                        "the inputs of {}: {}",
                        action.label,
                        status.message()
                    )));
                }
                Err(status) => {
                    return Err(status).with_context(|| format!("failed to run {}", action.label));
                }
            }
        }
    }

    async fn persist<T, F>(&self, mut call: impl FnMut() -> F) -> Result<T, tonic::Status>
    where
        F: Future<Output = Result<T, tonic::Status>>,
    {
        let mut pause = FIRST_PAUSE;
        for _ in 1..ATTEMPTS {
            match call().await {
                Err(status) if is_transient(&status) => tokio::time::sleep(pause).await,
                answer => return answer,
            }
            pause *= 2;
        }
        call().await
    }

    pub(crate) async fn provide(&self, blobs: &Blobs) -> Result<()> {
        let unknown: Blobs = blobs
            .iter()
            .filter(|(digest, _)| !self.store.is_present(digest))
            .map(|(digest, source)| (*digest, source.clone()))
            .collect();
        match unknown.is_empty() {
            true => Ok(()),
            false => self.send_missing(&unknown).await,
        }
    }

    pub(crate) async fn fetch(&self, file: &File) -> Result<()> {
        if self.store.has(file) {
            return Ok(());
        }
        let bytes = match file.digest.size > CHUNKED_BYTES {
            true => self.read_chunks(&file.digest).await?,
            false => self.read(&file.digest).await?,
        };
        let (store, file) = (self.store.clone(), *file);
        tokio::task::spawn_blocking(move || store.keep(&file, &bytes)).await?
    }

    async fn read_chunks(&self, digest: &Digest) -> Result<Vec<u8>> {
        let split = self
            .persist(async || {
                ContentAddressableStorageClient::new(self.channel())
                    .max_decoding_message_size(usize::MAX)
                    .split_blob(self.request(SplitBlobRequest {
                        blob_digest: Some(digest.to_message()),
                        digest_function: SHA256,
                        chunking_function: chunking_function::Value::FastCdc2020.into(),
                        ..Default::default()
                    }))
                    .await
            })
            .await;
        let Ok(split) = split else {
            return self.read(digest).await;
        };
        let chunks = split
            .into_inner()
            .chunk_digests
            .iter()
            .map(Digest::from_message)
            .collect::<Result<Vec<Digest>>>()?;
        let parts: Vec<Vec<u8>> = stream::iter(chunks)
            .map(|chunk| async move { self.kept(&chunk).await })
            .buffered(PARALLEL_DOWNLOADS)
            .try_collect()
            .await?;
        let bytes = parts.concat();
        if Digest::of(&bytes) != *digest {
            bail!("the service split {digest} into other bytes");
        }
        Ok(bytes)
    }

    pub(crate) async fn download(&self, url: &str, sha256: &str) -> Result<File> {
        if let Some(digest) = self
            .store
            .downloaded(sha256)
            .filter(|digest| self.store.is_present(digest))
        {
            return Ok(File::plain(digest));
        }
        let integrity = Digest::parse(sha256, 0)
            .with_context(|| format!("{sha256} is not a SHA-256 hash"))?
            .sri();
        let request = FetchBlobRequest {
            uris: vec![url.to_owned()],
            qualifiers: vec![Qualifier {
                name: "checksum.sri".to_owned(),
                value: integrity,
            }],
            digest_function: SHA256,
            ..Default::default()
        };
        let answer = self
            .persist(async || {
                FetchClient::new(self.channel())
                    .fetch_blob(self.request(request.clone()))
                    .await
            })
            .await
            .with_context(|| format!("BuildBuddy failed to download {url}"))?
            .into_inner();
        if let Some(status) = answer.status.filter(|status| status.code != 0) {
            bail!("BuildBuddy failed to download {url}: {}", status.message);
        }
        let digest =
            Digest::from_message(&answer.blob_digest.context("a download has no digest")?)?;
        if !self.missing(&[digest]).await?.is_empty() {
            let bytes = Bytes::from(self.read(&digest).await?);
            self.upload(&Blobs::from([(digest, Source::Bytes(bytes))]))
                .await?;
        }
        self.store.remember_present(&[digest])?;
        self.store.remember_download(&digest)?;
        Ok(File::plain(digest))
    }

    fn unknown(&self, sealed: &Sealed, lent: &[Arc<Folder>]) -> Blobs {
        sealed
            .blobs
            .iter()
            .chain(lent.iter().flat_map(|folder| &folder.blobs))
            .filter(|(digest, _)| !self.store.is_present(digest))
            .map(|(digest, source)| (*digest, source.clone()))
            .collect()
    }

    async fn cached(&self, action: &Digest) -> Result<Option<reapi::ActionResult>> {
        let request = GetActionResultRequest {
            action_digest: Some(action.to_message()),
            inline_stdout: true,
            inline_stderr: true,
            digest_function: SHA256,
            ..Default::default()
        };
        let answer = self
            .persist(async || {
                ActionCacheClient::new(self.channel())
                    .max_decoding_message_size(usize::MAX)
                    .get_action_result(self.request(request.clone()))
                    .await
            })
            .await;
        match answer {
            Ok(result) => Ok(Some(result.into_inner())),
            Err(status) if status.code() == Code::NotFound => Ok(None),
            Err(status) => Err(status).context("failed to ask for a cached result"),
        }
    }

    async fn execute(&self, action: &Digest) -> Result<reapi::ActionResult, tonic::Status> {
        let mut request = self.request(ExecuteRequest {
            action_digest: Some(action.to_message()),
            skip_cache_lookup: false,
            digest_function: SHA256,
            inline_stdout: true,
            inline_stderr: true,
            ..Default::default()
        });
        request.set_timeout(EXECUTION_LIMIT);
        let mut updates = ExecutionClient::new(self.channel())
            .max_decoding_message_size(usize::MAX)
            .execute(request)
            .await?
            .into_inner();
        while let Some(update) = updates.message().await? {
            let Some(outcome) = update.result.filter(|_| update.done) else {
                continue;
            };
            let response = match outcome {
                operation::Result::Error(error) => {
                    return Err(tonic::Status::new(Code::from(error.code), error.message));
                }
                operation::Result::Response(response) => response,
            };
            let response = ExecuteResponse::decode(response.value.as_slice())
                .map_err(|error| tonic::Status::internal(error.to_string()))?;
            if let Some(status) = response.status.filter(|status| status.code != 0) {
                return Err(tonic::Status::new(Code::from(status.code), status.message));
            }
            return response
                .result
                .ok_or_else(|| tonic::Status::internal("an execution ended without a result"));
        }
        Err(tonic::Status::unavailable(
            "an execution ended without an answer",
        ))
    }

    async fn finish(&self, result: reapi::ActionResult, origin: Origin) -> Result<Finished> {
        finish(result, origin, self).await
    }

    pub(crate) async fn kept(&self, digest: &Digest) -> Result<Vec<u8>> {
        if let Some(bytes) = self.store.read(digest) {
            return Ok(bytes);
        }
        let bytes = self.read(digest).await?;
        self.store.write(&bytes)?;
        Ok(bytes)
    }

    async fn read(&self, digest: &Digest) -> Result<Vec<u8>> {
        if digest.size == 0 {
            return Ok(Vec::new());
        }
        let name = format!("compressed-blobs/zstd/{}/{}", digest.hash(), digest.size);
        let received = self
            .persist(async || {
                ByteStreamClient::new(self.channel())
                    .max_decoding_message_size(usize::MAX)
                    .read(self.request(ReadRequest {
                        resource_name: name.clone(),
                        read_offset: 0,
                        read_limit: 0,
                    }))
                    .await?
                    .into_inner()
                    .map_ok(|part| part.data)
                    .try_collect::<Vec<Bytes>>()
                    .await
            })
            .await;
        let parts = match received {
            Err(status) if is_missing_blob(&status) => {
                bail!(LostBlobs(format!("{digest}: {}", status.message())))
            }
            received => received.with_context(|| format!("failed to fetch {digest}"))?,
        };
        let size = parts.iter().map(Bytes::len).sum::<usize>();
        self.received.fetch_add(size as u64, Ordering::Relaxed);
        let digest = *digest;
        tokio::task::spawn_blocking(move || {
            let bytes = zstd::decode_all(parts.concat().as_slice())
                .with_context(|| format!("failed to unpack {digest}"))?;
            if Digest::of(&bytes) != digest {
                bail!("the service answered other bytes for {digest}");
            }
            Ok(bytes)
        })
        .await?
    }

    async fn missing(&self, digests: &[Digest]) -> Result<Vec<Digest>> {
        let request = FindMissingBlobsRequest {
            blob_digests: digests.iter().map(|digest| digest.to_message()).collect(),
            digest_function: SHA256,
            ..Default::default()
        };
        self.persist(async || {
            ContentAddressableStorageClient::new(self.channel())
                .max_decoding_message_size(usize::MAX)
                .find_missing_blobs(self.request(request.clone()))
                .await
        })
        .await
        .context("failed to ask which inputs are missing")?
        .into_inner()
        .missing_blob_digests
        .iter()
        .map(Digest::from_message)
        .collect()
    }

    async fn send_missing(&self, blobs: &Blobs) -> Result<()> {
        let digests: Vec<Digest> = blobs.keys().copied().collect();
        let missing = self.missing(&digests).await?;
        let mut wanted = Blobs::new();
        for digest in missing {
            let source = blobs
                .get(&digest)
                .context("the service misses a blob it was not asked about")?;
            wanted.insert(digest, source.clone());
        }
        self.upload(&wanted).await?;
        self.store.remember_present(&digests)
    }

    async fn upload(&self, blobs: &Blobs) -> Result<()> {
        let mut batches: Vec<Vec<(Digest, Source)>> = Vec::new();
        let mut filled = usize::MAX;
        let mut large = Vec::new();
        for (digest, source) in blobs {
            let size = digest.size as usize;
            if size > BATCH_BYTES {
                large.push((*digest, source.clone()));
                continue;
            }
            if filled.saturating_add(size) > BATCH_BYTES {
                batches.push(Vec::new());
                filled = 0;
            }
            filled += size;
            batches
                .last_mut()
                .context("a batch was just opened")?
                .push((*digest, source.clone()));
        }
        stream::iter(batches)
            .map(|batch| self.upload_batch(batch))
            .buffer_unordered(PARALLEL_UPLOADS)
            .try_collect::<()>()
            .await?;
        stream::iter(large)
            .map(|(digest, source)| self.upload_stream(digest, source))
            .buffer_unordered(PARALLEL_UPLOADS)
            .try_collect::<()>()
            .await
    }

    async fn upload_batch(&self, batch: Vec<(Digest, Source)>) -> Result<()> {
        let digests: Vec<Digest> = batch.iter().map(|(digest, _)| *digest).collect();
        let requests = tokio::task::spawn_blocking(move || {
            batch
                .iter()
                .map(|(digest, source)| {
                    Ok(batch_update_blobs_request::Request {
                        digest: Some(digest.to_message()),
                        data: pack(digest, source)?,
                        compressor: ZSTD,
                    })
                })
                .collect::<Result<Vec<_>>>()
        })
        .await??;
        let size = requests
            .iter()
            .map(|request| request.data.len())
            .sum::<usize>();
        self.sent.fetch_add(size as u64, Ordering::Relaxed);
        let request = BatchUpdateBlobsRequest {
            requests,
            digest_function: SHA256,
            ..Default::default()
        };
        let answer = self
            .persist(async || {
                ContentAddressableStorageClient::new(self.channel())
                    .batch_update_blobs(self.request(request.clone()))
                    .await
            })
            .await
            .context("failed to upload inputs")?;
        for response in answer.into_inner().responses {
            if let Some(status) = response.status.filter(|status| status.code != 0) {
                bail!("failed to upload an input: {}", status.message);
            }
        }
        self.store.remember_present(&digests)
    }

    async fn upload_stream(&self, digest: Digest, source: Source) -> Result<()> {
        let packed = tokio::task::spawn_blocking(move || pack(&digest, &source)).await??;
        self.sent.fetch_add(packed.len() as u64, Ordering::Relaxed);
        self.persist(async || {
            let name = format!(
                "uploads/{}/compressed-blobs/zstd/{}/{}",
                uuid::Uuid::new_v4(),
                digest.hash(),
                digest.size
            );
            let packed = packed.clone();
            let starts: Vec<usize> = (0..packed.len()).step_by(STREAM_CHUNK).collect();
            let parts = stream::iter(starts.into_iter().map(move |start| {
                let end = packed.len().min(start + STREAM_CHUNK);
                WriteRequest {
                    resource_name: name.clone(),
                    write_offset: start as i64,
                    finish_write: end == packed.len(),
                    data: packed.slice(start..end),
                }
            }));
            ByteStreamClient::new(self.channel())
                .write(self.request(parts))
                .await
        })
        .await
        .with_context(|| format!("failed to upload {digest}"))?;
        self.store.remember_present(&[digest])
    }

    fn channel(&self) -> Channel {
        let next = self.next.fetch_add(1, Ordering::Relaxed) as usize;
        self.channels[next % self.channels.len()].clone()
    }

    fn request<T>(&self, message: T) -> Request<T> {
        let mut request = Request::new(message);
        request.metadata_mut().insert(KEY_HEADER, self.key.clone());
        request
            .metadata_mut()
            .insert_bin(METADATA_HEADER, self.invocation.clone());
        request
    }
}

impl Blobbed for Remote {
    async fn blob(&self, digest: &Digest) -> Result<Vec<u8>> {
        self.kept(digest).await
    }
}

fn pack(digest: &Digest, source: &Source) -> Result<Bytes> {
    let bytes = match source {
        Source::Bytes(bytes) => bytes.clone(),
        Source::File(path) => {
            let bytes = std::fs::read(path)
                .with_context(|| format!("failed to read {}", path.display()))?;
            if Digest::of(&bytes) != *digest {
                bail!("{} changed during the build", path.display());
            }
            Bytes::from(bytes)
        }
    };
    let packed = zstd::encode_all(bytes.as_ref(), COMPRESSION_LEVEL)
        .with_context(|| format!("failed to pack {digest}"))?;
    Ok(Bytes::from(packed))
}

fn everything(sealed: &Sealed, lent: &[Arc<Folder>]) -> Blobs {
    sealed
        .blobs
        .iter()
        .chain(lent.iter().flat_map(|folder| &folder.blobs))
        .map(|(digest, source)| (*digest, source.clone()))
        .collect()
}

fn worker_time(result: &reapi::ActionResult) -> Duration {
    let Some(metadata) = &result.execution_metadata else {
        return Duration::ZERO;
    };
    let (Some(start), Some(end)) = (
        &metadata.execution_start_timestamp,
        &metadata.execution_completed_timestamp,
    ) else {
        return Duration::ZERO;
    };
    let nanoseconds =
        (end.seconds - start.seconds) * 1_000_000_000 + i64::from(end.nanos - start.nanos);
    Duration::from_nanos(nanoseconds.max(0) as u64)
}

fn is_missing_blob(status: &tonic::Status) -> bool {
    status.code() == Code::FailedPrecondition || status.code() == Code::NotFound
}

fn is_runner_broken(finished: &Finished) -> bool {
    CANNOT_START.contains(&finished.exit_code)
        || finished.exit_code != 0
            && TOOLCHAIN_UNREADABLE
                .iter()
                .any(|sign| finished.stderr.contains(sign))
}

fn is_transient(status: &tonic::Status) -> bool {
    matches!(
        status.code(),
        Code::Unavailable
            | Code::Aborted
            | Code::Internal
            | Code::ResourceExhausted
            | Code::Unknown
            | Code::Cancelled
    )
}

#[derive(Clone, Debug)]
pub(crate) struct LostBlobs(String);

impl LostBlobs {
    pub(crate) fn of(error: &anyhow::Error) -> Option<&Self> {
        error.downcast_ref()
    }
}

impl std::fmt::Display for LostBlobs {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "BuildBuddy no longer holds {}", self.0)
    }
}

impl std::error::Error for LostBlobs {}
