use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use bytes::Bytes;
use futures_util::{StreamExt, TryStreamExt, stream};
use prost::Message;
use tokio::io::AsyncWriteExt;
use tokio::sync::Semaphore;
use tonic::metadata::{Ascii, MetadataValue};
use tonic::transport::{Channel, ClientTlsConfig, Endpoint};
use tonic::{Code, Request};

use crate::action::{Action, Finished, Origin, Sealed};
use crate::memory::Memory;
use crate::protocol::google::bytestream::byte_stream_client::ByteStreamClient;
use crate::protocol::google::bytestream::{ReadRequest, WriteRequest};
use crate::protocol::google::longrunning::operation;
use crate::protocol::reapi::action_cache_client::ActionCacheClient;
use crate::protocol::reapi::content_addressable_storage_client::ContentAddressableStorageClient;
use crate::protocol::reapi::execution_client::ExecutionClient;
use crate::protocol::reapi::{
    self, BatchUpdateBlobsRequest, ExecuteRequest, ExecuteResponse, FindMissingBlobsRequest,
    GetActionResultRequest, batch_update_blobs_request, compressor, digest_function,
};
use crate::tree::{Blobs, Digest, File, Folder, Source, store};

const SERVICE: &str = "https://remote.buildbuddy.io";
const KEY_HEADER: &str = "x-buildbuddy-api-key";
const BLAKE3: i32 = digest_function::Value::Blake3 as i32;
const ZSTD: i32 = compressor::Value::Zstd as i32;
const COMPRESSION_LEVEL: i32 = 3;
const BATCH_BYTES: usize = 3_000_000;
const EAGER_BYTES: u64 = 1_000_000;
const STREAM_CHUNK: usize = 1 << 20;
const PARALLEL_UPLOADS: usize = 16;
const PARALLEL_ACTIONS: usize = 240;
const CONNECTIONS: usize = 4;
const EXECUTION_LIMIT: Duration = Duration::from_secs(1800);
const ATTEMPTS: usize = 4;

#[derive(Debug)]
pub(crate) struct Remote {
    channels: Vec<Channel>,
    next: AtomicU64,
    key: MetadataValue<Ascii>,
    memory: Memory,
    platform: reapi::Platform,
    running: Semaphore,
    sent: AtomicU64,
    received: AtomicU64,
}

impl Remote {
    pub(crate) fn connect(key: &str, image: &str, memory: Memory) -> Result<Self> {
        let mut key: MetadataValue<Ascii> =
            key.parse().context("the BuildBuddy API key is not ASCII")?;
        key.set_sensitive(true);
        let channels = (0..CONNECTIONS)
            .map(|_| {
                Ok(Endpoint::from_static(SERVICE)
                    .tls_config(ClientTlsConfig::new().with_enabled_roots())?
                    .http2_adaptive_window(true)
                    .tcp_nodelay(true)
                    .connect_lazy())
            })
            .collect::<Result<_>>()?;
        let property = |name: &str, value: &str| reapi::platform::Property {
            name: name.to_owned(),
            value: value.to_owned(),
        };
        Ok(Self {
            channels,
            next: AtomicU64::new(0),
            key,
            memory,
            platform: reapi::Platform {
                properties: vec![
                    property("OSFamily", "Linux"),
                    property("container-image", &format!("docker://{image}")),
                    property("network", "off"),
                    property("recycle-runner", "true"),
                ],
            },
            running: Semaphore::new(PARALLEL_ACTIONS),
            sent: AtomicU64::new(0),
            received: AtomicU64::new(0),
        })
    }

    pub(crate) fn traffic(&self) -> (u64, u64) {
        (
            self.sent.load(Ordering::Relaxed),
            self.received.load(Ordering::Relaxed),
        )
    }

    pub(crate) async fn run(&self, action: &Action) -> Result<Finished> {
        let sealed = action.seal(&self.platform);
        if let Some(result) = self.memory.result(&sealed.digest) {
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
            self.memory.remember_result(sealed.digest, &result)?;
            return self.finish(result, Origin::Cached).await;
        }
        if !eager {
            self.provide(&missing).await?;
        }
        for attempt in 1.. {
            match self.execute(&sealed.digest).await {
                Ok(result) => {
                    let took = worker_time(&result);
                    if result.exit_code == 0 {
                        self.memory.remember_result(sealed.digest, &result)?;
                    }
                    return self.finish(result, Origin::Executed(took)).await;
                }
                Err(status) if attempt < ATTEMPTS && is_missing_input(&status) => {
                    missing = everything(&sealed, &action.lent);
                    self.send_missing(&missing).await?;
                }
                Err(status) if attempt < ATTEMPTS && is_transient(&status) => {}
                Err(status) => {
                    return Err(anyhow!(status).context(format!("failed to run {}", action.label)));
                }
            }
        }
        unreachable!("the last attempt returns")
    }

    pub(crate) async fn provide(&self, blobs: &Blobs) -> Result<()> {
        let unknown: Blobs = blobs
            .iter()
            .filter(|(digest, _)| !self.memory.has(digest))
            .map(|(digest, source)| (*digest, source.clone()))
            .collect();
        match unknown.is_empty() {
            true => Ok(()),
            false => self.send_missing(&unknown).await,
        }
    }

    pub(crate) async fn download(&self, file: &File, path: &Path) -> Result<()> {
        use std::os::unix::fs::PermissionsExt;

        let staged = path.with_extension("part");
        let mut target = tokio::fs::File::create(&staged)
            .await
            .with_context(|| format!("failed to create {}", staged.display()))?;
        let bytes = self.read(&file.digest).await?;
        target.write_all(&bytes).await?;
        target.flush().await?;
        if file.executable {
            std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755))?;
        }
        std::fs::rename(&staged, path)
            .with_context(|| format!("failed to place {}", path.display()))
    }

    fn unknown(&self, sealed: &Sealed, lent: &[Arc<Folder>]) -> Blobs {
        sealed
            .blobs
            .iter()
            .chain(lent.iter().flat_map(|folder| &folder.blobs))
            .filter(|(digest, _)| !self.memory.has(digest))
            .map(|(digest, source)| (*digest, source.clone()))
            .collect()
    }

    async fn cached(&self, action: &Digest) -> Result<Option<reapi::ActionResult>> {
        let request = GetActionResultRequest {
            action_digest: Some(action.to_message()),
            inline_stdout: true,
            inline_stderr: true,
            digest_function: BLAKE3,
            ..Default::default()
        };
        for attempt in 1.. {
            let answer = ActionCacheClient::new(self.channel())
                .max_decoding_message_size(usize::MAX)
                .get_action_result(self.request(request.clone()))
                .await;
            match answer {
                Ok(result) => return Ok(Some(result.into_inner())),
                Err(status) if status.code() == Code::NotFound => return Ok(None),
                Err(status) if attempt < ATTEMPTS && is_transient(&status) => {}
                Err(status) => {
                    return Err(anyhow!(status).context("failed to ask for a cached result"));
                }
            }
        }
        unreachable!("the last attempt returns")
    }

    async fn execute(&self, action: &Digest) -> Result<reapi::ActionResult, tonic::Status> {
        let mut request = self.request(ExecuteRequest {
            action_digest: Some(action.to_message()),
            skip_cache_lookup: false,
            digest_function: BLAKE3,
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
        let mut files = BTreeMap::new();
        for file in &result.output_files {
            let digest = file.digest.as_ref().context("an output has no digest")?;
            files.insert(
                file.path.clone(),
                File {
                    digest: Digest::from_message(digest)?,
                    executable: file.is_executable,
                },
            );
        }
        let mut folders = BTreeMap::new();
        for folder in &result.output_directories {
            let digest = folder
                .tree_digest
                .as_ref()
                .context("an output folder has no digest")?;
            let folder_tree = self.kept(&Digest::from_message(digest)?).await?;
            folders.insert(folder.path.clone(), Arc::new(unpack(&folder_tree)?));
        }
        let stdout = self
            .text(&result.stdout_raw, result.stdout_digest.as_ref())
            .await?;
        let stderr = self
            .text(&result.stderr_raw, result.stderr_digest.as_ref())
            .await?;
        Ok(Finished {
            origin,
            exit_code: result.exit_code,
            stdout,
            stderr,
            files,
            folders,
        })
    }

    async fn text(&self, inline: &Bytes, stored: Option<&reapi::Digest>) -> Result<String> {
        let bytes = match stored {
            Some(digest) if inline.is_empty() && digest.size_bytes > 0 => {
                self.kept(&Digest::from_message(digest)?).await?
            }
            _ => inline.to_vec(),
        };
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    async fn kept(&self, digest: &Digest) -> Result<Vec<u8>> {
        if let Some(bytes) = self.memory.blob(digest) {
            return Ok(bytes);
        }
        let bytes = self.read(digest).await?;
        self.memory.keep_blob(digest, &bytes)?;
        Ok(bytes)
    }

    async fn read(&self, digest: &Digest) -> Result<Vec<u8>> {
        if digest.size == 0 {
            return Ok(Vec::new());
        }
        let name = format!(
            "compressed-blobs/zstd/blake3/{}/{}",
            digest.hash(),
            digest.size
        );
        let parts: Vec<Bytes> = ByteStreamClient::new(self.channel())
            .max_decoding_message_size(usize::MAX)
            .read(self.request(ReadRequest {
                resource_name: name,
                read_offset: 0,
                read_limit: 0,
            }))
            .await
            .with_context(|| format!("failed to fetch {digest}"))?
            .into_inner()
            .map_ok(|part| part.data)
            .try_collect()
            .await
            .with_context(|| format!("failed to fetch {digest}"))?;
        let packed = parts.concat();
        self.received
            .fetch_add(packed.len() as u64, Ordering::Relaxed);
        let bytes = zstd::decode_all(packed.as_slice())
            .with_context(|| format!("failed to unpack {digest}"))?;
        if Digest::of(&bytes) != *digest {
            bail!("the service answered other bytes for {digest}");
        }
        Ok(bytes)
    }

    async fn send_missing(&self, blobs: &Blobs) -> Result<()> {
        let digests: Vec<Digest> = blobs.keys().copied().collect();
        let missing = ContentAddressableStorageClient::new(self.channel())
            .max_decoding_message_size(usize::MAX)
            .find_missing_blobs(self.request(FindMissingBlobsRequest {
                blob_digests: digests.iter().map(|digest| digest.to_message()).collect(),
                digest_function: BLAKE3,
                ..Default::default()
            }))
            .await
            .context("failed to ask which inputs are missing")?
            .into_inner()
            .missing_blob_digests;
        let mut wanted = Blobs::new();
        for digest in &missing {
            let digest = Digest::from_message(digest)?;
            let source = blobs
                .get(&digest)
                .context("the service misses a blob it was not asked about")?;
            wanted.insert(digest, source.clone());
        }
        self.upload(&wanted).await?;
        self.memory.remember_present(&digests)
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
        let mut requests = Vec::with_capacity(batch.len());
        for (digest, source) in &batch {
            let packed = pack(digest, source)?;
            self.sent.fetch_add(packed.len() as u64, Ordering::Relaxed);
            requests.push(batch_update_blobs_request::Request {
                digest: Some(digest.to_message()),
                data: packed,
                compressor: ZSTD,
            });
        }
        let request = BatchUpdateBlobsRequest {
            requests,
            digest_function: BLAKE3,
            ..Default::default()
        };
        for attempt in 1.. {
            let answer = ContentAddressableStorageClient::new(self.channel())
                .batch_update_blobs(self.request(request.clone()))
                .await;
            match answer {
                Ok(answer) => {
                    for response in answer.into_inner().responses {
                        if let Some(status) = response.status.filter(|status| status.code != 0) {
                            bail!("failed to upload an input: {}", status.message);
                        }
                    }
                    let digests: Vec<Digest> = batch.iter().map(|(digest, _)| *digest).collect();
                    return self.memory.remember_present(&digests);
                }
                Err(status) if attempt < ATTEMPTS && is_transient(&status) => {}
                Err(status) => return Err(anyhow!(status).context("failed to upload inputs")),
            }
        }
        unreachable!("the last attempt returns")
    }

    async fn upload_stream(&self, digest: Digest, source: Source) -> Result<()> {
        let packed = pack(&digest, &source)?;
        self.sent.fetch_add(packed.len() as u64, Ordering::Relaxed);
        let name = format!(
            "uploads/{}/compressed-blobs/zstd/blake3/{}/{}",
            uuid::Uuid::new_v4(),
            digest.hash(),
            digest.size
        );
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
            .with_context(|| format!("failed to upload {digest}"))?;
        self.memory.remember_present(&[digest])
    }

    fn channel(&self) -> Channel {
        let next = self.next.fetch_add(1, Ordering::Relaxed) as usize;
        self.channels[next % self.channels.len()].clone()
    }

    fn request<T>(&self, message: T) -> Request<T> {
        let mut request = Request::new(message);
        request.metadata_mut().insert(KEY_HEADER, self.key.clone());
        request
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

fn unpack(tree: &[u8]) -> Result<Folder> {
    let tree = reapi::Tree::decode(tree).context("an output folder is malformed")?;
    let mut blobs = Blobs::new();
    for child in &tree.children {
        store(child, &mut blobs);
    }
    let digest = store(&tree.root.unwrap_or_default(), &mut blobs);
    Ok(Folder { digest, blobs })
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

fn is_missing_input(status: &tonic::Status) -> bool {
    status.code() == Code::FailedPrecondition || status.code() == Code::NotFound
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
