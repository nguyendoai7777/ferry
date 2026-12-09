//! W-14 (ferry-gd2_03): đồng bộ thư mục một chiều máy → điện thoại, chạy khi người dùng bấm "Đồng bộ".
//!
//! Engine giữ cặp (`config.syncFolders`) + trạng thái lần chạy (RAM). Một task nền mỗi lần chạy: quét cây máy + sổ
//! (`spawn_blocking`) và cây điện thoại (`GET /dirs`), [`diff::plan`], xoá bản cũ / mục đã xoá trên máy, tạo thư mục rỗng,
//! xếp tệp cần gửi thành **một lô** của hàng đợi (đi đường gửi thường: Checking, nối tiếp, thông báo cả lô), ghi sổ mới,
//! rồi trả [`SyncMsg::Finished`]. Một cặp chỉ chạy một lượt mỗi lúc. Không xoá gì trên điện thoại mà sổ không ghi là
//! Ferry đã gửi.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ferry_core::client::{ClientError, PhoneClient};
use ferry_core::ipc::{CommandError, Outcome, SyncOp, SyncState, SyncView};
use ferry_core::protocol::feature;
use ferry_core::queue::{BatchId, BatchPlan, NewUpload, now_ms};
use ferry_core::sync::diff::{self, SyncPlan};
use ferry_core::sync::manifest::Manifest;
use ferry_core::sync::scan::{self, LocalTree, PHONE_MAX_DEPTH, ScanError};
use ferry_core::sync::{SyncFolder, join, key};
use ferry_core::transfer::{Command, SharedStore};
use tokio::sync::mpsc;

use super::{Engine, Internal, internal, lock, read_error, spawn_info_refresh};

#[derive(Default)]
pub(super) struct SyncJobs {
    running: HashSet<String>,
    state: HashMap<String, SyncState>,
    batch: HashMap<String, BatchId>,
}

pub(super) enum SyncMsg {
    Finished { id: String, result: Result<Summary, CommandError> },
}

#[derive(Debug, Default, Clone)]
pub(super) struct Summary {
    queued: u64,
    replaced: u64,
    removed: u64,
    unchanged: u64,
    skipped: u64,
    failed: u64,
    batch: Option<BatchId>,
}

impl Engine {
    pub(super) fn on_sync(&mut self, op: SyncOp) -> Result<Outcome, CommandError> {
        match op {
            SyncOp::Add { device, local, dest_dir } => {
                self.require_paired(&device)?;
                if !local.is_dir() {
                    return Err(CommandError::InvalidInput);
                }
                let folder = SyncFolder::new(device, local, &dest_dir).ok_or(CommandError::InvalidInput)?;
                let same = |f: &SyncFolder| {
                    f.device == folder.device && f.local == folder.local && key(&f.remote) == key(&folder.remote)
                };
                if self.config.sync_folders.iter().any(same) {
                    return Err(CommandError::Exists);
                }
                let id = folder.id.clone();
                log::info!("engine: sync {id}: {} ⇒ {}:{}", folder.local.display(), folder.device, folder.remote);
                self.config.sync_folders.push(folder);
                self.persist();
                if let Err(error) = self.start_sync(&id) {
                    self.sync.state.insert(id, SyncState::Failed { error });
                }
                self.dirty = true;
                Ok(Outcome::Done)
            }
            SyncOp::Remove { id } => {
                let ix = self.config.sync_folders.iter().position(|f| f.id == id).ok_or(CommandError::Missing)?;
                let folder = self.config.sync_folders.remove(ix);
                self.persist();
                self.sync.state.remove(&id);
                self.sync.batch.remove(&id);
                let manifest = folder.manifest_path(&self.sync_dir);
                tokio::task::spawn_blocking(move || {
                    let _ = std::fs::remove_file(manifest);
                });
                self.dirty = true;
                Ok(Outcome::Done)
            }
            SyncOp::Run { id } => self.start_sync(&id).map(|()| Outcome::Done),
        }
    }

    fn sync_batch_for(&self, folder: &SyncFolder) -> Option<BatchId> {
        if let Some(id) = self.sync.batch.get(&folder.id) {
            return Some(id.clone());
        }
        let store = lock(&self.store);
        let batches = store.batches().ok()?;
        let target = key(&folder.remote);
        batches
            .into_iter()
            .filter(|b| b.device_id == folder.device && key(&b.dest_dir) == target)
            .filter(|b| {
                store.batch_progress(&b.id).is_ok_and(|p| {
                    p.files > p.finished_files + p.failed_files + p.cancelled_files
                })
            })
            .max_by_key(|b| b.created)
            .map(|b| b.id)
    }

    fn sync_batch_active(&self, folder: &SyncFolder) -> bool {
        let Some(batch) = self.sync_batch_for(folder) else { return false };
        let Ok(p) = lock(&self.store).batch_progress(&batch) else { return false };
        p.files > p.finished_files + p.failed_files + p.cancelled_files
    }

    fn start_sync(&mut self, id: &str) -> Result<(), CommandError> {
        let folder = self.config.sync_folders.iter().find(|f| f.id == id).cloned().ok_or(CommandError::Missing)?;
        if self.sync.running.contains(id) || self.sync_batch_active(&folder) {
            return Ok(());
        }
        let client = self.online_client(&folder.device)?;
        let has = |f: &str| self.devices.get(&folder.device).is_some_and(|d| d.features.iter().any(|x| x == f));
        if !has(feature::BROWSE) || !has(feature::EDIT) {
            return Err(CommandError::Forbidden);
        }
        self.sync.running.insert(id.to_owned());
        self.sync.batch.remove(id);
        self.sync.state.insert(id.to_owned(), SyncState::Scanning);
        self.dirty = true;
        let ctx = Ctx {
            manifest: folder.manifest_path(&self.sync_dir),
            folder,
            client,
            store: self.store.clone(),
            tx: self.internal_tx.clone(),
        };
        tokio::spawn(async move {
            let result = run(&ctx).await;
            let id = ctx.folder.id.clone();
            let _ = ctx.tx.send(Internal::Sync(SyncMsg::Finished { id, result }));
        });
        Ok(())
    }

    pub(super) fn on_sync_msg(&mut self, msg: SyncMsg) {
        let SyncMsg::Finished { id, result } = msg;
        self.sync.running.remove(&id);
        let Some(folder) = self.config.sync_folders.iter_mut().find(|f| f.id == id) else { return };
        let state = match result {
            Ok(s) => {
                log::info!("engine: sync {id} done: {s:?}");
                folder.last_sync = Some(now_ms());
                let device = folder.device.clone();
                self.persist();
                if let Some(batch) = s.batch {
                    self.sync.batch.insert(id.clone(), batch);
                } else {
                    self.sync.batch.remove(&id);
                }
                if s.queued > 0
                    && let Some(r) = self.runners.get(&device)
                {
                    r.handle.send(Command::Wake);
                }
                SyncState::Done {
                    queued: s.queued,
                    replaced: s.replaced,
                    removed: s.removed,
                    unchanged: s.unchanged,
                    skipped: s.skipped,
                    failed: s.failed,
                }
            }
            Err(error) => {
                log::info!("engine: sync {id} failed: {error:?}");
                self.sync.batch.remove(&id);
                SyncState::Failed { error }
            }
        };
        self.sync.state.insert(id, state);
        self.dirty = true;
    }

    pub(super) fn sync_views(&self) -> Vec<SyncView> {
        self.config
            .sync_folders
            .iter()
            .map(|f| SyncView {
                id: f.id.clone(),
                device: f.device.clone(),
                local: f.local.clone(),
                remote: f.remote.clone(),
                last_sync: f.last_sync,
                state: self.sync.state.get(&f.id).cloned().unwrap_or_default(),
                batch: self.sync_batch_for(f),
            })
            .collect()
    }
}

struct Ctx {
    folder: SyncFolder,
    manifest: PathBuf,
    client: Arc<PhoneClient>,
    store: SharedStore,
    tx: mpsc::UnboundedSender<Internal>,
}

impl Ctx {
    fn error(&self, e: ScanError) -> CommandError {
        match e {
            ScanError::Local(e) => {
                log::info!("engine: sync {}: {e}", self.folder.id);
                CommandError::Missing
            }
            ScanError::TooMany => CommandError::TooMany,
            ScanError::Client(e) => self.client_error(e),
        }
    }

    fn client_error(&self, e: ClientError) -> CommandError {
        match e {
            ClientError::WrongPin => {
                spawn_info_refresh(&self.tx, &self.folder.device, &self.client);
                CommandError::Forbidden
            }
            ClientError::BadRequest => CommandError::InvalidInput,
            e => read_error(&self.tx, &self.folder.device, &self.client, "sync", e),
        }
    }
}

async fn run(ctx: &Ctx) -> Result<Summary, CommandError> {
    let depth = PHONE_MAX_DEPTH.saturating_sub(ctx.folder.remote.split('/').count());
    let (root, manifest_path) = (ctx.folder.local.clone(), ctx.manifest.clone());
    let (local, old) = tokio::task::spawn_blocking(move || {
        scan::scan_local(&root, depth).map(|tree| (tree, Manifest::load(&manifest_path)))
    })
    .await
    .map_err(internal)?
    .map_err(|e| ctx.error(e))?;
    let remote = scan::scan_remote(&ctx.client, &ctx.folder.remote).await.map_err(|e| ctx.error(e))?;
    let plan = diff::plan(&local, &remote, &old);
    let mut sum = Summary { unchanged: plan.unchanged as u64, skipped: local.skipped as u64, ..Summary::default() };
    let kept_old = apply_phone_changes(ctx, &plan, &mut sum).await?;

    let batch = batch_plan(&ctx.folder, &local, &plan, &kept_old);
    sum.queued = batch.files.len() as u64;
    sum.replaced = plan.replace.iter().filter(|(i, _)| !kept_old.contains(i)).count() as u64;
    let (store, device, path) = (ctx.store.clone(), ctx.folder.device.clone(), ctx.manifest.clone());
    let next = diff::next_manifest(&local, &old, &kept_old);
    sum.batch = tokio::task::spawn_blocking(move || -> Result<Option<BatchId>, CommandError> {
        let batch_id = if !batch.files.is_empty() {
            Some(lock(&store).add_batch(&device, &batch, now_ms()).map_err(internal)?.0)
        } else {
            None
        };
        next.save(&path).map_err(internal)?;
        Ok(batch_id)
    })
    .await
    .map_err(internal)??;
    Ok(sum)
}

/// Xoá bản cũ của tệp sẽ gửi lại + mục đã xoá trên máy, tạo thư mục rỗng. Trả chỉ số tệp máy mà bản cũ không xoá được
/// (không gửi lần này, giữ sổ cũ). Mất kết nối ⇒ dừng cả lượt (chưa xếp gì vào hàng).
async fn apply_phone_changes(ctx: &Ctx, plan: &SyncPlan, sum: &mut Summary) -> Result<HashSet<usize>, CommandError> {
    let root = &ctx.folder.remote;
    let mut kept_old = HashSet::new();
    for (i, rel) in &plan.replace {
        match ctx.client.delete_entry(&join(root, rel)).await {
            Ok(()) | Err(ClientError::NotFound) => {}
            Err(ClientError::Network(e)) => return Err(ctx.client_error(ClientError::Network(e))),
            Err(e) => {
                log::info!("engine: sync {}: delete old {rel}: {e}", ctx.folder.id);
                kept_old.insert(*i);
                sum.failed += 1;
            }
        }
    }
    for rel in &plan.remove {
        match ctx.client.delete_entry(&join(root, rel)).await {
            Ok(()) => sum.removed += 1,
            Err(ClientError::NotFound) => {}
            Err(ClientError::Network(e)) => return Err(ctx.client_error(ClientError::Network(e))),
            Err(e) => {
                log::info!("engine: sync {}: delete {rel}: {e}", ctx.folder.id);
                sum.failed += 1;
            }
        }
    }
    for rel in &plan.make_dirs {
        match ctx.client.make_dir(&join(root, rel)).await {
            Ok(_) | Err(ClientError::Conflict) => {}
            Err(ClientError::Network(e)) => return Err(ctx.client_error(ClientError::Network(e))),
            Err(e) => {
                log::info!("engine: sync {}: make dir {rel}: {e}", ctx.folder.id);
                sum.failed += 1;
            }
        }
    }
    Ok(kept_old)
}

/// Lô gửi của lượt này: nhãn = tên thư mục gốc, `dir` mỗi tệp = gốc điện thoại + thư mục con.
fn batch_plan(folder: &SyncFolder, local: &LocalTree, plan: &SyncPlan, kept_old: &HashSet<usize>) -> BatchPlan {
    let files = plan
        .send
        .iter()
        .filter(|i| !kept_old.contains(i))
        .map(|&i| {
            let f = &local.files[i];
            let (sub, name) = f.rel.rsplit_once('/').unwrap_or(("", &f.rel));
            NewUpload {
                path: f.path.clone(),
                name: name.to_owned(),
                dir: join(&folder.remote, sub),
                size: f.size,
                mtime: f.mtime,
            }
        })
        .collect();
    let label = Path::new(&folder.remote).file_name().and_then(|n| n.to_str()).map(str::to_owned);
    BatchPlan { dest_dir: folder.remote.clone(), label, files, unreadable: 0 }
}
