//! DashOS: sectors the disk no longer gives back. `repair` never takes silence for damage: with one sector that always
//! fails, the disk stays read-only for ever. Here an administrator gives those sectors up, knowing what goes with them.
//!
//! Two steps. `look` finds the sectors that fail every time while the rest of the disk answers, and says what would be lost;
//! it writes nothing that counts (only free blocks, like any repair before its header). `give_up` looks again and repairs
//! only if it still finds the same: the same number (`Plan::number`).
//!
//! A sector given up is never used again: a file in the directory of lost nodes owns it (`NodeFlags::BAD_SECTORS`), and
//! nothing reads that file. At most `MAX_BAD` blocks in one repair: with more, it is the disk that is going, and what is
//! needed is a copy of what is left, not a repair.
//!
//! Limits: a bad sector in the allocation log does not let the file system open (`FileSystem::open`), so nobody gets here;
//! and a file system cannot shrink if what is cut off holds sectors given up (`resize` fails and changes nothing).

use alloc::{format, string::String, vec::Vec};
use core::fmt::Write;
use syscall::error::{EAGAIN, EINVAL, EIO, Error, Result};

use crate::check::{self, EntryFault, Options, Problem, Report};
use crate::transaction::FsCtx;
use crate::{
    BLOCK_SIZE, BlockAddr, BlockData, BlockList, BlockMeta, BlockPtr, Disk, FileSystem, HEADER_RING, Node, NodeFlags,
    NodeLevelData, RecordRaw, Transaction, TreePtr,
};

/// The most blocks given up in one repair: what a file holds without lists of its own.
pub const MAX_BAD: u64 = 128;
/// The file that owns the sectors given up.
const BAD_NAME: &str = "Bad-sectors";
/// How many times `find` looks for more behind what it found.
const ROUNDS: usize = 16;

/// What is lost, and where (`Loss::path`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Lost {
    /// A file or a directory, whole. What a directory had goes to the lost nodes.
    Node,
    /// Names of a directory: what they led to goes to the lost nodes.
    Names,
    /// Part of a file: it reads as zeros.
    Part,
    /// The attributes of a node (its comment, its icon).
    Attributes,
    /// A snapshot (`path` is its name), or all those of a volume (`path` is empty).
    Snapshot,
    /// A piece of the tree of nodes: more is lost than what the plan can name (files of lost directories, for one).
    Unnamed,
}

impl Lost {
    /// The word for it in `Plan::text`.
    pub fn word(self) -> &'static str {
        match self {
            Lost::Node => "gone",
            Lost::Names => "names",
            Lost::Part => "part",
            Lost::Attributes => "attributes",
            Lost::Snapshot => "snapshot",
            Lost::Unnamed => "unnamed",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Loss {
    pub what: Lost,
    /// The volume, empty for the main one.
    pub volume: String,
    pub path: String,
}

/// What a repair that gives up the sectors that fail loses.
#[derive(Debug, Default)]
pub struct Plan {
    pub losses: Vec<Loss>,
    /// Nodes that will be (or are now) in the directory of lost nodes, besides those that were.
    pub moved: u64,
    /// The sectors that fail: first block in the file system, and how many.
    pub bad: Vec<(u64, u64)>,
    /// What it cannot repair: the disk stays read-only.
    pub left: Vec<Problem>,
    /// Nothing to repair: the disk is well.
    pub clean: bool,
}

impl Plan {
    /// One loss per line: the word, the volume and the path, with tabs between them (a name can have none: control
    /// characters are written as `?`).
    pub fn text(&self) -> String {
        let clean = |s: &str| -> String { s.chars().map(|c| if c.is_control() { '?' } else { c }).collect() };
        let mut text = String::new();
        for loss in &self.losses {
            let _ = writeln!(text, "{}\t{}\t{}", loss.what.word(), clean(&loss.volume), clean(&loss.path));
        }
        text
    }

    /// What `give_up` must be told: another number, and what would be lost is not what was shown. Never 0.
    pub fn number(&self) -> u32 {
        let mut all = self.text();
        for loss in &self.losses {
            let _ = write!(all, "{loss:?}");
        }
        let _ = write!(all, "{:?} {} {}", self.bad, self.moved, self.left.len());
        (seahash::hash(all.as_bytes()) as u32).max(1)
    }
}

/// How the repair treats what the disk does not give.
pub(crate) enum Mode {
    /// Silence is not damage: nothing is lost for it.
    Strict,
    /// Up to the header, and nothing else.
    Look,
    GiveUp,
}

fn overlap(a: (u64, u64), b: (u64, u64)) -> bool {
    a.0 < b.0 + b.1 && b.0 < a.0 + a.1
}

impl<D: Disk> FileSystem<D> {
    /// Whether a read of `count` blocks from `block` (of the disk) touches a sector known to fail.
    pub(crate) fn is_bad(&self, block: u64, count: u64) -> bool {
        !self.bad.is_empty() && self.bad.iter().any(|&b| overlap(b, (block.wrapping_sub(self.block), count)))
    }

    /// A read the disk did not answer.
    pub(crate) fn not_answered(&mut self, block: u64, count: u64) {
        self.unanswered += 1;
        let at = (block.wrapping_sub(self.block), count);
        if self.silent.len() as u64 <= MAX_BAD && !self.silent.contains(&at) {
            self.silent.push(at);
        }
    }

    /// Whether the disk, and not the memory it keeps, gives these blocks.
    fn answers(&mut self, (start, count): (u64, u64)) -> bool {
        self.disk.forget(self.block + start, count);
        let mut buffer = alloc::vec![0; (count * BLOCK_SIZE) as usize];
        let read = unsafe { self.disk.read_at(self.block + start, &mut buffer) };
        matches!(read, Ok(n) if n == buffer.len())
    }

    /// The disk must answer somewhere else, or nothing is known about the sector that fails.
    fn disk_alive(&mut self) -> Result<()> {
        let slot = self.header.generation() % HEADER_RING;
        if self.answers((slot, 1)) { Ok(()) } else { Err(Error::new(EIO)) }
    }

    /// Finds the sectors that fail every time, `tries` more after the first, with `wait` before each, while the disk
    /// answers before and after. Afterwards they are in `bad`, and reads that touch them fail without asking the disk.
    /// An error if the disk does not answer at all, if it does not settle, or if too much fails.
    pub(crate) fn find(&mut self, tries: u32, wait: &mut dyn FnMut()) -> Result<()> {
        // Nothing pending: `answers` makes the disk forget what it keeps.
        self.durable()?;
        // Those known from before, once more: it may have been the cable.
        for known in core::mem::take(&mut self.bad) {
            self.disk_alive()?;
            if !self.answers(known) {
                self.bad.push(known);
            }
            self.disk_alive()?;
        }
        for _ in 0..ROUNDS {
            // What failed in a check before this is already a suspect: each read of a sector that fails can take seconds.
            if self.silent.is_empty() {
                self.tx(|tx| check::check(tx, Options { data: false }, true))?;
            }
            if self.silent.is_empty() {
                return Ok(());
            }
            let mut suspects = core::mem::take(&mut self.silent);
            let blocks: u64 = suspects.iter().chain(&self.bad).map(|s| s.1).sum();
            if blocks > MAX_BAD {
                break;
            }
            for _ in 0..tries {
                wait();
                self.disk_alive()?;
                suspects.retain(|&s| !self.answers(s));
                self.disk_alive()?;
            }
            self.bad.extend(suspects);
        }
        Err(Error::new(EIO))
    }

    /// Forgets which sectors fail: the next read asks the disk again.
    pub fn forget_bad(&mut self) {
        self.bad.clear();
    }
}

/// The sectors that fail every time (see `FileSystem::find`). Only reads: whoever has the disk just to read can look for
/// them, while the file system goes on, and hand them to the one that repairs.
pub fn find<D: Disk>(fs: &mut FileSystem<D>, tries: u32, mut wait: impl FnMut()) -> Result<Vec<(u64, u64)>> {
    fs.find(tries, &mut wait)?;
    Ok(fs.bad.clone())
}

/// What the disk has not answered since the last time this was asked, or `find` was: the sectors that may be bad.
pub fn suspects<D: Disk>(fs: &mut FileSystem<D>) -> Vec<(u64, u64)> {
    core::mem::take(&mut fs.silent)
}

/// `find`, and also whether `suspects` are bad: who repairs sees inside the encrypted volumes that are unlocked there, and
/// who looks for bad sectors does not.
pub fn find_also<D: Disk>(
    fs: &mut FileSystem<D>,
    suspects: &[(u64, u64)],
    tries: u32,
    wait: impl FnMut(),
) -> Result<Vec<(u64, u64)>> {
    let total = fs.header.size() / BLOCK_SIZE;
    for &(start, count) in suspects {
        if count == 0 || start.checked_add(count).is_none_or(|end| end > total) {
            return Err(Error::new(EINVAL));
        }
        if !fs.silent.contains(&(start, count)) {
            fs.silent.push((start, count));
        }
    }
    find(fs, tries, wait)
}

/// Says what a repair would lose without the sectors `bad`, which `find` gave. `lost` is the directory for the nodes no
/// directory leads to, as in `repair`. From here on, until `forget_bad`, a read that touches them fails at once. An error
/// if something else does not answer either.
pub fn look_without<D: Disk>(fs: &mut FileSystem<D>, bad: &[(u64, u64)], lost: &str) -> Result<Plan> {
    let total = fs.header.size() / BLOCK_SIZE;
    let good = |&(start, count): &(u64, u64)| count > 0 && start.checked_add(count).is_some_and(|end| end <= total);
    if !bad.iter().all(good) || bad.iter().map(|b| b.1).sum::<u64>() > MAX_BAD {
        return Err(Error::new(EINVAL));
    }
    fs.bad = bad.to_vec();
    Ok(crate::repair::run(fs, Options { data: false }, true, lost, Mode::Look)?.2)
}

/// Repairs, giving up the sectors `bad`, if what is lost is what `number` says (`Plan::number`): `EAGAIN` if not, and
/// nothing is changed. A power cut leaves the disk as it was or repaired.
pub fn give_up_without<D: Disk>(fs: &mut FileSystem<D>, bad: &[(u64, u64)], lost: &str, number: u32) -> Result<Plan> {
    let plan = look_without(fs, bad, lost)?;
    if plan.number() != number {
        return Err(Error::new(EAGAIN));
    }
    let (_, after, mut done) = crate::repair::run(fs, Options { data: false }, true, lost, Mode::GiveUp)?;
    fs.durable()?;
    // Nothing leads to them any more; what still does (a locked volume) is for the disk to say.
    fs.forget_bad();
    if let Some(after) = after {
        done.left = after.problems;
    }
    Ok(done)
}

/// `find` and `look_without`, for whoever has the disk alone.
pub fn look<D: Disk>(fs: &mut FileSystem<D>, tries: u32, wait: impl FnMut(), lost: &str) -> Result<Plan> {
    let bad = find(fs, tries, wait)?;
    look_without(fs, &bad, lost)
}

/// `find` and `give_up_without`.
pub fn give_up<D: Disk>(fs: &mut FileSystem<D>, tries: u32, wait: impl FnMut(), lost: &str, number: u32) -> Result<Plan> {
    let bad = find(fs, tries, wait)?;
    give_up_without(fs, &bad, lost, number)
}

/// What `report`, the first check of a volume, says that the repair loses.
pub(crate) fn losses(report: &Report, volume: &str, out: &mut Vec<Loss>) {
    let path = |id: u32| report.path(id).unwrap_or_else(|| format!("#{id}"));
    let mut add = |what, path| out.push(Loss { what, volume: volume.into(), path });
    for problem in &report.problems {
        match problem {
            Problem::NodeUnreadable { id } => add(Lost::Node, path(*id)),
            Problem::NodeBad { id: 1, what: "no root directory" } => add(Lost::Node, "/".into()),
            Problem::TreeBlock { .. } => add(Lost::Unnamed, String::new()),
            Problem::Entry { dir, name, fault: EntryFault::Dangling } => {
                let dir = path(*dir);
                add(Lost::Node, format!("{}/{name}", dir.trim_end_matches('/')));
            }
            Problem::DirBlock { id }
            | Problem::NodeBad {
                id,
                what: "directory with inline data" | "directory index without its mark" | "directory index missing",
            } => add(Lost::Names, path(*id)),
            Problem::Data { id } => add(Lost::Part, path(*id)),
            Problem::Attributes { id } => add(Lost::Attributes, path(*id)),
            Problem::Snapshots => add(Lost::Snapshot, String::new()),
            _ => {}
        }
    }
}

/// Problems that the end of a repair settles by itself: the counts of free and used blocks.
pub(crate) fn settles(problem: &Problem) -> bool {
    matches!(
        problem,
        Problem::AllocLog
            | Problem::UsedButFree { .. }
            | Problem::Leaked { .. }
            | Problem::QuarantineFree { .. }
            | Problem::VolumeUsed { .. }
    )
}

/// Drops the snapshots of the volume that need a bad sector, or whose tree cannot be read: a sector that a snapshot keeps
/// would be used again when the snapshot goes. If their lists cannot be read either, all those of the volume.
pub(crate) fn drop_bad_snapshots<D: Disk>(tx: &mut Transaction<D>, volume: &str, out: &mut Vec<Loss>) {
    // Without one of their lists, all of them (`Problem::Snapshots`), and without reading more of them: the check stopped
    // there, and another sector that fails behind it would be news.
    if tx.snapshot_list_blocks().is_err() {
        return drop_snapshots(tx);
    }
    let Ok(snapshots) = tx.snapshots() else { return drop_snapshots(tx) };
    let bad = tx.fs.bad.clone();
    for snapshot in snapshots {
        let mut touched = false;
        let read = tx.tree_blocks(snapshot.tree, &mut |addr| {
            touched |= bad.iter().any(|&b| overlap(b, (addr.index(), addr.level().blocks::<u64>())));
            true
        });
        if read.is_ok() && !touched {
            continue;
        }
        let mut lose = |path: &str| out.push(Loss { what: Lost::Snapshot, volume: volume.into(), path: path.into() });
        if tx.delete_snapshot(snapshot.name()).is_err() {
            lose("");
            return drop_snapshots(tx);
        }
        lose(snapshot.name());
    }
}

/// Forgets every snapshot of the volume, with their dead lists: what only they saw is freed at the end of the repair.
pub(crate) fn drop_snapshots<D: Disk>(tx: &mut Transaction<D>) {
    tx.header.snapshots = BlockPtr::default();
    tx.header.dead = BlockPtr::default();
    tx.header.latest = 0.into();
    tx.header_changed = true;
    // What this transaction let go and they still saw: nobody sees it now.
    tx.dead.clear();
}

/// Leaves a hole in a file where a list of its records cannot be read.
pub(crate) fn cut_lists<D: Disk>(tx: &mut Transaction<D>, id: u32) -> Result<()> {
    type List = BlockList<RecordRaw>;
    /// The list without what cannot be read under it, and whether it is another.
    fn readable<D: Disk>(tx: &mut Transaction<D>, ptr: BlockPtr<List>, depth: u32) -> Result<(BlockPtr<List>, bool)> {
        if ptr.is_null() {
            return Ok((ptr, false));
        }
        let Ok(block) = tx.read_block(ptr) else {
            return Ok((BlockPtr::default(), true));
        };
        if depth == 1 {
            return Ok((ptr, false));
        }
        let (_, mut list) = unsafe { block.into_parts() };
        let mut changed = false;
        for child in list.ptrs.iter_mut() {
            let (new, other) = readable(tx, unsafe { child.cast() }, depth - 1)?;
            if other {
                *child = unsafe { new.cast() };
                changed = true;
            }
        }
        if !changed {
            return Ok((ptr, false));
        }
        // The old one is freed with the rest of what only the old header uses.
        Ok((tx.sync_block(&mut FsCtx, BlockData::new(BlockAddr::default(), list))?, true))
    }

    let mut node = tx.read_tree(TreePtr::<Node>::new(id))?;
    let Some(data) = node.data().level_data() else { return Ok(()) };
    let mut lists: Vec<(u32, usize, BlockPtr<List>)> = Vec::new();
    unsafe {
        lists.extend(data.level1.iter().enumerate().map(|(i, p)| (1, i, p.cast())));
        lists.extend(data.level2.iter().enumerate().map(|(i, p)| (2, i, p.cast())));
        lists.extend(data.level3.iter().enumerate().map(|(i, p)| (3, i, p.cast())));
        lists.extend(data.level4.iter().enumerate().map(|(i, p)| (4, i, p.cast())));
    }
    for (depth, i, ptr) in lists {
        let (new, changed) = readable(tx, ptr, depth)?;
        if !changed {
            continue;
        }
        let data = node.data_mut().level_data_mut().unwrap();
        unsafe {
            match depth {
                1 => data.level1[i] = new.cast(),
                2 => data.level2[i] = new.cast(),
                3 => data.level3[i] = new.cast(),
                _ => data.level4[i] = new.cast(),
            }
        }
    }
    tx.sync_tree(node)
}

/// Puts the bad sectors that nothing uses now in a file of the directory of lost nodes, so that nothing uses them again.
/// True if there was any. Not those that are `kept`: they may be of a locked volume.
pub(crate) fn set_aside<D: Disk>(tx: &mut Transaction<D>, report: &Report, lost: &str, kept: impl Fn(u64) -> bool) -> Result<bool> {
    let total = tx.header.size() / BLOCK_SIZE;
    let mut blocks: Vec<u64> = tx.fs.bad.iter().flat_map(|&(start, count)| start..start + count).collect();
    blocks.sort();
    blocks.dedup();
    blocks.retain(|&b| b < total && !report.is_used(b) && !kept(b));
    if blocks.is_empty() {
        return Ok(false);
    }
    let dir = crate::repair::lost_directory(tx, lost)?;
    let name = crate::repair::free_name(tx, dir, BAD_NAME);
    let mut node = tx.create_node(dir, &name, Node::MODE_FILE | 0o400, 0, 0)?;
    let data = node.data_mut();
    let mut flags = data.flags();
    flags.remove(NodeFlags::INLINE_DATA);
    flags.insert(NodeFlags::BAD_SECTORS);
    data.set_flags(flags);
    data.level_data = NodeLevelData::default();
    data.record_level = 0.into();
    data.set_size(blocks.len() as u64 * BLOCK_SIZE);
    data.set_blocks(1 + blocks.len() as u64);
    let level = data.level_data_mut().unwrap();
    for (slot, &block) in level.level0.iter_mut().zip(&blocks) {
        let addr = unsafe { BlockAddr::new(block, BlockMeta::default()) };
        // The sum is never looked at.
        *slot = BlockData::<RecordRaw>::empty(addr).unwrap().create_ptr();
    }
    tx.sync_tree(node)?;
    Ok(true)
}
