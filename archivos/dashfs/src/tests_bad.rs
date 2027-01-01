//! DashOS (`bad`): giving up the sectors the disk does not give back. Every block that the check reads fails in turn: what
//! the plan says is lost is what is lost, no more and no less, and the sector is never used again.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use syscall::error::{EAGAIN, EIO, Error, Result};

use crate::bad::{self, Lost, MAX_BAD, Plan};
use crate::check::{self, Options, Problem};
use crate::{BLOCK_SIZE, Disk, FileSystem, Node, TreePtr, repair};

const SIZE: u64 = 16 * 1024 * 1024;
const FILE: u16 = Node::MODE_FILE | 0o644;
const DIR: u16 = Node::MODE_DIR | 0o755;
const LOST: &str = "Perdidos";

/// How the disk is: what fails, and what has been done to it. Blocks of the disk.
#[derive(Default)]
struct Health {
    bad: RefCell<BTreeSet<u64>>,
    /// The sectors of `bad` answer after failing this many times (0: never).
    heals_after: Cell<u32>,
    failed: Cell<u32>,
    /// Reads from the disk itself, and after how many it stops answering at all.
    reads: Cell<u32>,
    dies_at: Cell<Option<u32>>,
    /// The blocks read, and the writes (`None`, a flush), while `recording`.
    recording: Cell<bool>,
    read: RefCell<BTreeSet<u64>>,
    log: RefCell<Vec<Option<(u64, Vec<u8>)>>>,
    /// The sectors of `bad` that were written.
    over_bad: RefCell<BTreeSet<u64>>,
}

/// A disk with a cache, as the one of the service: what it has read or written is given from memory until `forget`.
struct Sick {
    data: Vec<u8>,
    cache: BTreeSet<u64>,
    health: Rc<Health>,
}

impl Disk for Sick {
    unsafe fn read_at(&mut self, block: u64, buffer: &mut [u8]) -> Result<usize> {
        let h = &self.health;
        for (b, out) in (block..).zip(buffer.chunks_mut(BLOCK_SIZE as usize)) {
            if !self.cache.contains(&b) {
                h.reads.set(h.reads.get() + 1);
                if h.dies_at.get().is_some_and(|n| h.reads.get() >= n) {
                    return Err(Error::new(EIO));
                }
                if h.bad.borrow().contains(&b) {
                    h.failed.set(h.failed.get() + 1);
                    if h.heals_after.get() == 0 || h.failed.get() <= h.heals_after.get() {
                        return Err(Error::new(EIO));
                    }
                }
                if h.recording.get() {
                    h.read.borrow_mut().insert(b);
                }
                self.cache.insert(b);
            }
            let at = (b * BLOCK_SIZE) as usize;
            out.copy_from_slice(&self.data[at..at + out.len()]);
        }
        Ok(buffer.len())
    }

    unsafe fn write_at(&mut self, block: u64, buffer: &[u8]) -> Result<usize> {
        let at = (block * BLOCK_SIZE) as usize;
        self.data[at..at + buffer.len()].copy_from_slice(buffer);
        for b in block..block + (buffer.len() as u64).div_ceil(BLOCK_SIZE) {
            self.cache.insert(b);
            if self.health.bad.borrow().contains(&b) {
                self.health.over_bad.borrow_mut().insert(b);
            }
        }
        if self.health.recording.get() {
            self.health.log.borrow_mut().push(Some((block, buffer.to_vec())));
        }
        Ok(buffer.len())
    }

    fn size(&mut self) -> Result<u64> {
        Ok(self.data.len() as u64)
    }

    fn flush(&mut self) -> Result<()> {
        if self.health.recording.get() {
            self.health.log.borrow_mut().push(None);
        }
        Ok(())
    }

    fn forget(&mut self, block: u64, count: u64) {
        for b in block..block + count {
            self.cache.remove(&b);
        }
    }
}

type Fs = FileSystem<Sick>;

fn open(data: &[u8], health: &Rc<Health>) -> Result<Fs> {
    FileSystem::open(Sick { data: data.to_vec(), cache: BTreeSet::new(), health: health.clone() }, None, Some(0), true)
}

fn letter(i: usize) -> Vec<u8> {
    let mut x = 0x9E37_79B9_7F4A_7C15u64 ^ (i as u64 + 1);
    (0..30_000)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x as u8
        })
        .collect()
}

/// A disk with drawers in drawers, comments, a file so long that it has lists of records, another volume and a snapshot.
fn healthy() -> Vec<u8> {
    let sick = Sick { data: vec![0; SIZE as usize], cache: BTreeSet::new(), health: Rc::default() };
    let mut fs = FileSystem::create(sick, None, 0, 0).unwrap();
    let root = TreePtr::root();
    let make = |fs: &mut Fs, volume: u64, dir, name: &str, data: &[u8]| {
        fs.tx_in(volume, |tx| {
            let file = tx.create_node(dir, name, FILE, 0, 0)?.ptr();
            tx.write_node(file, 0, data, 0, 0)?;
            Ok(file)
        })
        .unwrap()
    };
    let drawer = fs.tx(|tx| tx.create_node(root, "Letters", DIR, 0, 0)).unwrap().ptr();
    let inner = fs.tx(|tx| tx.create_node(drawer, "Old", DIR, 0, 0)).unwrap().ptr();
    for i in 0..12 {
        let file = make(&mut fs, 0, if i < 8 { drawer } else { inner }, &format!("letter {i}"), &letter(i));
        if i % 4 == 0 {
            fs.tx(|tx| tx.set_comment(file, &format!("comment {i}"))).unwrap();
        }
    }
    let long: Vec<u8> = (0..18 * 1024 * 1024u32).map(|i| (i / 200_000) as u8 + 1).collect();
    make(&mut fs, 0, root, "long", &long);
    fs.tx(|tx| tx.create_snapshot("before", 0, 0)).unwrap();
    // After the snapshot: the volume and it share some blocks and not others.
    let note = make(&mut fs, 0, root, "note", &letter(20));
    fs.tx(|tx| tx.write_node(note, 10, b"changed", 0, 0)).unwrap();
    let other = fs.tx(|tx| tx.create_volume("Other", 0, 0)).unwrap();
    for i in 30..33 {
        make(&mut fs, other, root, &format!("photo {i}"), &letter(i));
    }
    fs.durable().unwrap();
    assert!(clean(&mut fs, true), "the disk of the test is not well");
    fs.disk.data
}

fn clean(fs: &mut Fs, data: bool) -> bool {
    let report = fs.tx(|tx| check::check(tx, Options { data }, true)).unwrap();
    if !report.is_clean() {
        println!("{:?}", report.problems);
    }
    report.is_clean()
}

/// What there is to see: (volume, path) → contents (`None`, a directory or what cannot be read whole) and comment. The
/// snapshots are volumes with "@" and their name.
type State = BTreeMap<(String, String), (Option<Vec<u8>>, String)>;

fn see(fs: &mut Fs) -> Result<State> {
    fn go(tx: &mut crate::Transaction<Sick>, dir: TreePtr<Node>, volume: &str, at: &str, out: &mut State) -> Result<()> {
        let mut entries = Vec::new();
        tx.child_nodes(dir, &mut entries)?;
        for entry in entries {
            let path = format!("{at}/{}", entry.name().unwrap());
            let node = tx.read_tree(entry.node_ptr())?;
            let comment = tx.comment(node.ptr())?;
            let mut contents = None;
            if !node.data().is_dir() {
                let mut buffer = vec![0; node.data().size() as usize];
                let (mut done, mut whole) = (0, true);
                while whole && done < buffer.len() {
                    match tx.read_node_inner(&node, done as u64, &mut buffer[done..]) {
                        Ok(n) if n > 0 => done += n,
                        _ => whole = false,
                    }
                }
                contents = whole.then_some(buffer);
            }
            out.insert((volume.into(), path.clone()), (contents, comment));
            if node.data().is_dir() {
                go(tx, node.ptr(), volume, &path, out)?;
            }
        }
        Ok(())
    }
    let mut out = State::new();
    let mut volumes = vec![(0, String::new())];
    volumes.extend(fs.tx(|tx| tx.volumes())?.iter().map(|v| (v.id(), v.name().to_string())));
    for (id, name) in volumes {
        fs.tx_in(id, |tx| go(tx, TreePtr::root(), &name, "", &mut out))?;
        for snapshot in fs.tx_in(id, |tx| tx.snapshots())? {
            let at = format!("{name}@{}", snapshot.name());
            out.insert((at.clone(), String::new()), (None, String::new()));
            fs.snapshot_tx_in(id, snapshot.name(), |tx| go(tx, TreePtr::root(), &at, "", &mut out))?;
        }
    }
    Ok(out)
}

/// Every difference between `before` and `after` is in the plan, every loss of the plan is a difference, and what was in a
/// lost drawer is somewhere.
fn as_said(plan: &Plan, before: &State, after: &State) -> core::result::Result<(), String> {
    let under = |path: &str, dir: &str| {
        let dir = dir.trim_end_matches('/');
        path == dir || path.strip_prefix(dir).is_some_and(|rest| rest.starts_with('/'))
    };
    let mut real = BTreeSet::new();
    // What is lost with no name left to say it by, per volume.
    let mut nameless: BTreeMap<&str, usize> = BTreeMap::new();
    for loss in plan.losses.iter().filter(|l| l.path.starts_with('#') && matches!(l.what, Lost::Node | Lost::Part)) {
        *nameless.entry(&loss.volume).or_default() += 1;
    }
    for ((volume, path), (data, comment)) in before {
        let (volume_of, snapshot) = volume.split_once('@').map_or((volume.as_str(), None), |(v, s)| (v, Some(s)));
        let now = after.get(&(volume.clone(), path.clone()));
        if now == Some(&(data.clone(), comment.clone())) {
            continue;
        }
        let loss = plan.losses.iter().enumerate().find(|(_, loss)| {
            loss.volume == volume_of
                && match (snapshot, loss.what, now) {
                    (Some(name), Lost::Snapshot, None) => loss.path.is_empty() || loss.path == name,
                    (None, Lost::Node, None) => under(path, &loss.path),
                    (None, Lost::Names, None) => under(path, &loss.path) && *path != loss.path,
                    (None, Lost::Part, Some((_, c))) => loss.path == *path && c == comment,
                    (None, Lost::Attributes, Some((d, _))) => loss.path == *path && d == data,
                    // Of a file that is lost too, or whose name is.
                    (None, Lost::Attributes, None) => loss.path == *path,
                    _ => false,
                }
        });
        let Some((i, loss)) = loss else {
            return Err(format!("{volume:?} {path} changed ({}) and the plan does not say so: {:?}", now.is_some(), plan.losses));
        };
        real.insert(i);
        // The contents of a file that is not itself what was lost, in the lost nodes of its volume.
        let itself = loss.what == Lost::Node && loss.path == *path;
        if snapshot.is_none() && now.is_none() && !itself && data.is_some() {
            let saved = |((v, p), (d, _)): (&(String, String), &(Option<Vec<u8>>, String))| {
                v == volume && under(p, &format!("/{LOST}")) && d == data
            };
            let unnamed = plan.losses.iter().any(|l| l.what == Lost::Unnamed && l.volume == volume_of);
            if !unnamed && !after.iter().any(saved) {
                if let Some(left @ 1..) = nameless.get_mut(volume_of) {
                    *left -= 1;
                    continue;
                }
                return Err(format!("{volume:?} {path} is not in the lost nodes: {:?}", plan.losses));
            }
        }
    }
    match plan.losses.iter().enumerate().find(|(i, loss)| !real.contains(i) && loss.what != Lost::Unnamed && !loss.path.starts_with('#')) {
        Some((_, loss)) => Err(format!("the plan says that {loss:?} is lost, and it is there")),
        None => Ok(()),
    }
}

/// The blocks that the check reads, and the letter of what they are is not known: all of them.
fn read_by_the_check(image: &[u8]) -> BTreeSet<u64> {
    let health = Rc::new(Health::default());
    let mut fs = open(image, &health).unwrap();
    fs.disk.cache.clear();
    health.recording.set(true);
    assert!(clean(&mut fs, false));
    let read = health.read.borrow().clone();
    read
}

fn tries() -> u32 {
    3
}

/// A repair as an administrator does it, with `bad` failing always. What is lost, and the disk after it.
fn give_up(image: &[u8], bad: &BTreeSet<u64>) -> core::result::Result<(Plan, Vec<u8>), String> {
    let health = Rc::new(Health::default());
    let mut fs = open(image, &health).map_err(|e| format!("does not open: {e}"))?;
    *health.bad.borrow_mut() = bad.clone();
    fs.disk.cache.clear();
    let look = |fs: &mut Fs| bad::look(fs, tries(), || {}, LOST).map_err(|e| format!("look: {e}"));
    let plan = look(&mut fs)?;
    if plan.clean {
        return Err("the plan says that the disk is well".into());
    }
    if look(&mut fs)?.number() != plan.number() {
        return Err("two looks, two numbers".into());
    }
    let wrong = bad::give_up(&mut fs, tries(), || {}, LOST, plan.number() ^ 1).map_err(|e| e.errno);
    if wrong.err() != Some(EAGAIN) {
        return Err("repaired with another number".into());
    }
    // So far, nothing: with the sector well, everything is there.
    let mut same = open(&fs.disk.data, &Rc::default()).map_err(|e| format!("after looking, does not open: {e}"))?;
    if !clean(&mut same, true) || see(&mut same).ok() != see(&mut open(image, &Rc::default()).unwrap()).ok() {
        return Err("looking changed the disk".into());
    }
    let done = bad::give_up(&mut fs, tries(), || {}, LOST, plan.number()).map_err(|e| format!("give up: {e}"))?;
    if done.losses != plan.losses || done.moved != plan.moved {
        return Err(format!("did {done:?}, said {plan:?}"));
    }
    // (One that fails behind another cannot be known: what led to it is lost.)
    let known: BTreeSet<u64> = plan.bad.iter().flat_map(|&(b, n)| b..b + n).collect();
    if known.is_empty() || !known.is_subset(bad) {
        return Err(format!("it takes {known:?} for bad"));
    }
    if !health.over_bad.borrow().is_disjoint(&known) {
        return Err("the bad sector was written".into());
    }
    Ok((done, fs.disk.data))
}

/// `give_up` of `bad`, and everything that must be true after it.
fn all_about(image: &[u8], before: &State, bad: &BTreeSet<u64>) -> core::result::Result<Plan, String> {
    let (plan, image) = give_up(image, bad)?;
    if !plan.left.is_empty() {
        return Err(format!("left {:?}", plan.left));
    }
    let health = Rc::new(Health::default());
    *health.bad.borrow_mut() = plan.bad.iter().flat_map(|&(b, n)| b..b + n).collect();
    let mut fs = open(&image, &health).map_err(|e| format!("repaired, does not open: {e}"))?;
    // Started again, with the sector still bad: nobody asks for it, not even to read the data.
    if !clean(&mut fs, true) {
        return Err("repaired, not clean".into());
    }
    as_said(&plan, before, &see(&mut fs).map_err(|e| format!("repaired, {e}"))?)?;
    if health.failed.get() > 0 {
        return Err("repaired, and the sector is still read".into());
    }
    let (_, again) = repair::repair(&mut fs, Options { data: false }, true, LOST).map_err(|e| format!("strict: {e}"))?;
    if again.is_some() {
        return Err("repaired, and the next start repairs again".into());
    }
    // Filled up and emptied: the sector is nobody's.
    let root = TreePtr::root();
    let fill = fs.tx(|tx| tx.create_node(root, "fill", FILE, 0, 0)).unwrap().ptr();
    let mut offset = 0;
    while fs.tx(|tx| tx.write_node(fill, offset, &letter(offset as usize), 0, 0)).is_ok() {
        offset += 30_000;
    }
    fs.tx(|tx| tx.remove_node(root, "fill", Node::MODE_FILE)).unwrap();
    if offset < 30_000 || !health.over_bad.borrow().is_empty() {
        return Err(format!("the sector is used again ({offset} bytes fitted)"));
    }
    if !clean(&mut fs, true) { Err("filled up, not clean".into()) } else { Ok(plan) }
}

/// `f` of every item, in four threads; the errors.
fn in_parallel<T: Sync>(items: &[T], f: impl Fn(&T) -> core::result::Result<(), String> + Sync) -> Vec<String> {
    std::thread::scope(|s| {
        let f = &f;
        let threads: Vec<_> =
            (0..4).map(|t| s.spawn(move || items.iter().skip(t).step_by(4).filter_map(|i| f(i).err()).collect::<Vec<_>>())).collect();
        threads.into_iter().flat_map(|t| t.join().unwrap()).collect()
    })
}

#[test]
fn what_is_lost_is_what_the_plan_says() {
    let image = healthy();
    let before = see(&mut open(&image, &Rc::default()).unwrap()).unwrap();
    let blocks: Vec<u64> = read_by_the_check(&image).into_iter().collect();
    let kinds = std::sync::Mutex::new(BTreeMap::new());
    let errors = in_parallel(&blocks, |&block| {
        let plan = all_about(&image, &before, &[block].into()).map_err(|e| format!("block {block}: {e}"))?;
        for loss in &plan.losses {
            *kinds.lock().unwrap().entry(loss.what.word()).or_insert(0) += 1;
        }
        Ok(())
    });
    println!("{} blocks, lost: {:?}", blocks.len(), kinds.lock().unwrap());
    assert!(errors.is_empty(), "{} of {}\n{}", errors.len(), blocks.len(), errors.join("\n"));
    assert_eq!(kinds.lock().unwrap().len(), 6, "some kind of loss is not tested");
}

#[test]
fn two_bad_sectors_at_once() {
    let image = healthy();
    let before = see(&mut open(&image, &Rc::default()).unwrap()).unwrap();
    let blocks: Vec<u64> = read_by_the_check(&image).into_iter().collect();
    let all = (0..blocks.len()).flat_map(|i| (0..i).map(move |k| (i, k)));
    let pairs: Vec<BTreeSet<u64>> = all.filter(|(i, k)| (i + 3 * k) % 5 == 0).map(|(i, k)| [blocks[i], blocks[k]].into()).collect();
    let errors = in_parallel(&pairs, |pair| all_about(&image, &before, pair).map(|_| ()).map_err(|e| format!("blocks {pair:?}: {e}")));
    assert!(errors.is_empty(), "{} of {}\n{}", errors.len(), pairs.len(), errors.join("\n"));
}

/// A node of the disk of the test: its block.
fn block_of(image: &[u8], path: &[&str]) -> u64 {
    let mut fs = open(image, &Rc::default()).unwrap();
    let ptr = fs.tx(|tx| path.iter().try_fold(TreePtr::root(), |dir, name| Ok(tx.find_node(dir, name)?.ptr()))).unwrap();
    fs.tx(|tx| tx.read_tree_and_addr(ptr)).unwrap().1.index()
}

fn sick(image: &[u8], bad: &[u64]) -> (Fs, Rc<Health>) {
    let health = Rc::new(Health::default());
    let mut fs = open(image, &health).unwrap();
    health.bad.borrow_mut().extend(bad);
    fs.disk.cache.clear();
    health.reads.set(0);
    (fs, health)
}

fn there(image: &[u8]) -> State {
    see(&mut open(image, &Rc::default()).unwrap()).unwrap()
}

#[test]
fn a_sector_that_answers_in_the_end_is_not_bad() {
    let image = healthy();
    let letter = block_of(&image, &["Letters", "letter 2"]);
    for failures in 1..=3 {
        let (mut fs, health) = sick(&image, &[letter]);
        health.heals_after.set(failures);
        let plan = bad::look(&mut fs, tries(), || {}, LOST).unwrap();
        assert!(plan.clean && plan.losses.is_empty() && plan.bad.is_empty(), "{failures} failures: {plan:?}");
        assert_eq!(health.failed.get(), failures + 1);
    }
    // Once more, it is. And if it answers between what was said and what was accepted, nothing is done.
    let (mut fs, health) = sick(&image, &[letter]);
    let plan = bad::look(&mut fs, tries(), || {}, LOST).unwrap();
    assert!(!plan.clean);
    health.bad.borrow_mut().clear();
    assert_eq!(bad::give_up(&mut fs, tries(), || {}, LOST, plan.number()).unwrap_err().errno, EAGAIN);
    assert_eq!(there(&fs.disk.data), there(&image));
}

/// As when the service starts: a repair finds that the disk does not answer, and who asks next which sectors fail does not
/// read everything again to know.
#[test]
fn what_failed_in_a_repair_is_a_suspect() {
    let image = healthy();
    let drawer = block_of(&image, &["Letters", "Old"]);
    let reads = |h: &Health| h.reads.get();
    let (mut fs, health) = sick(&image, &[drawer]);
    let failed = repair::repair(&mut fs, Options { data: false }, true, LOST).err().map(|e| e.errno);
    assert_eq!(failed, Some(EIO));
    let before = reads(&health);
    assert_eq!(bad::find(&mut fs, 2, || ()).unwrap(), [(drawer, 1)]);
    let after_repair = reads(&health) - before;
    let (mut fs, health) = sick(&image, &[drawer]);
    assert_eq!(bad::find(&mut fs, 2, || ()).unwrap(), [(drawer, 1)]);
    assert!(after_repair < reads(&health), "{after_repair} and {}", reads(&health));
    // It was the cable: nothing is bad.
    let (mut fs, health) = sick(&image, &[drawer]);
    assert!(repair::repair(&mut fs, Options { data: false }, true, LOST).is_err());
    health.bad.borrow_mut().clear();
    assert_eq!(bad::find(&mut fs, 2, || ()).unwrap(), []);
}

#[test]
fn a_disk_that_does_not_answer_at_all_has_no_bad_sectors() {
    let image = healthy();
    let letter = block_of(&image, &["Letters", "letter 2"]);
    // At each read, dead from there on; the header is in the cache of the disk, and that does not count as an answer.
    let (mut fs, health) = sick(&image, &[letter]);
    let plan = bad::look(&mut fs, tries(), || {}, LOST).unwrap();
    bad::give_up(&mut fs, tries(), || {}, LOST, plan.number()).unwrap();
    let reads = health.reads.get();
    let before = there(&image);
    let moments: Vec<u32> = (1..=reads).collect();
    let errors = in_parallel(&moments, |&moment| {
        let (mut fs, health) = sick(&image, &[letter]);
        health.dies_at.set(Some(moment));
        let done = bad::look(&mut fs, tries(), || {}, LOST)
            .and_then(|plan| bad::give_up(&mut fs, tries(), || {}, LOST, plan.number()));
        let now = there(&fs.disk.data);
        match done {
            Ok(done) => as_said(&done, &before, &now).map_err(|e| format!("read {moment}: {e}")),
            // It may die after the header is written: then it is repaired, and nobody could say how it was left.
            Err(_) if now == before || as_said(&plan, &before, &now).is_ok() => Ok(()),
            Err(e) => Err(format!("read {moment}: {e}, and something is missing")),
        }
    });
    assert!(reads > 50 && errors.is_empty(), "{} of {reads}\n{}", errors.len(), errors.join("\n"));
}

#[test]
fn with_too_many_bad_sectors_nothing_is_repaired() {
    let image = healthy();
    let (mut fs, _) = sick(&image, &[]);
    let base = fs.tx(|tx| check::check(tx, Options { data: false }, true)).unwrap();
    let nodes: Vec<u64> = (1..200).filter_map(|id| base.node_block(id)).collect();
    // More nodes than `MAX_BAD` allows.
    let many: Vec<String> = (0..MAX_BAD + 2).map(|i| format!("small {i}")).collect();
    for name in &many {
        fs.tx(|tx| tx.create_node(TreePtr::root(), name, FILE, 0, 0)).unwrap();
    }
    fs.durable().unwrap();
    let image = fs.disk.data;
    let blocks: Vec<u64> = many.iter().map(|name| block_of(&image, &[name])).collect();
    assert!(nodes.iter().all(|n| !blocks.contains(n)));
    let (mut fs, _) = sick(&image, &blocks[..MAX_BAD as usize]);
    assert_eq!(bad::look(&mut fs, 1, || {}, LOST).unwrap().losses.len() as u64, MAX_BAD);
    let (mut fs, _) = sick(&image, &blocks);
    assert_eq!(bad::look(&mut fs, 1, || {}, LOST).unwrap_err().errno, EIO);
    assert_eq!(there(&fs.disk.data), there(&image));
}

/// The power goes at each write of the repair, whole, torn, or with the writes since the last flush lost but one: the disk
/// is as it was (and the sector, if it answered, would give all back) or repaired.
#[test]
fn a_power_cut_while_giving_up_leaves_one_or_the_other() {
    let image = healthy();
    let before = there(&image);
    let places = [&["Letters", "letter 2"][..], &["Letters"][..], &[][..], &["long"][..]];
    let errors = in_parallel(&places, |path| {
        let block = block_of(&image, path);
        let (mut fs, health) = sick(&image, &[block]);
        let plan = bad::look(&mut fs, tries(), || {}, LOST).unwrap();
        let start = fs.disk.data.clone();
        health.recording.set(true);
        bad::give_up(&mut fs, tries(), || {}, LOST, plan.number()).unwrap();
        let log = health.log.borrow().clone();
        let after = there(&fs.disk.data);
        let (mut old, mut new) = (0, 0);
        let mut look = |data: &[u8], when: String| {
            let now = open(data, &Rc::default()).and_then(|mut fs| see(&mut fs)).map_err(|e| format!("{path:?}, {when}: {e}"))?;
            if now == before {
                old += 1;
            } else if now == after {
                new += 1;
            } else {
                return Err(format!("{path:?}, {when}: neither as it was nor repaired"));
            }
            // And it can be started, or repaired from there, with the sector still bad.
            let (mut fs, _) = sick(data, &[block]);
            let plan = bad::look(&mut fs, tries(), || {}, LOST).map_err(|e| format!("{path:?}, {when}: {e}"))?;
            if plan.clean != (now == after) { Err(format!("{path:?}, {when}: {plan:?}")) } else { Ok(()) }
        };
        let write = |data: &mut [u8], (b, bytes): &(u64, Vec<u8>), len: usize| {
            let at = (b * BLOCK_SIZE) as usize;
            data[at..at + len.min(bytes.len())].copy_from_slice(&bytes[..len.min(bytes.len())]);
        };
        // What is surely on the disk, and the writes since.
        let (mut durable, mut since) = (start, Vec::new());
        for (i, op) in log.iter().enumerate() {
            let Some(op) = op else {
                since.drain(..).for_each(|op| write(&mut durable, op, usize::MAX));
                continue;
            };
            let mut all = durable.clone();
            since.iter().for_each(|op| write(&mut all, op, usize::MAX));
            write(&mut all, op, 512);
            look(&all, format!("write {i} torn"))?;
            write(&mut all, op, usize::MAX);
            look(&all, format!("write {i}"))?;
            let mut alone = durable.clone();
            write(&mut alone, op, usize::MAX);
            look(&alone, format!("write {i} alone"))?;
            since.push(op);
        }
        println!("{path:?}: {} writes; {old} as it was, {new} repaired", log.iter().flatten().count());
        if old == 0 || new == 0 { Err(format!("{path:?}: {old} old, {new} new: it proves nothing")) } else { Ok(()) }
    });
    assert!(errors.is_empty(), "\n{}", errors.join("\n"));
}

/// Shrinking moves what is in the part cut off, and a sector given up cannot be moved: it fails and leaves all as it was.
/// With the sector in the part that stays, it shrinks.
#[test]
fn shrinking_with_sectors_given_up() {
    let (mut fs, _) = sick(&healthy(), &[]);
    let root = TreePtr::root();
    // A file far into the disk, behind a big one that goes.
    let fill = fs.tx(|tx| tx.create_node(root, "fill", FILE, 0, 0)).unwrap().ptr();
    for i in 0..300 {
        fs.tx(|tx| tx.write_node(fill, i * 30_000, &letter(i as usize), 0, 0)).unwrap();
    }
    // The small ones go to the holes that there are; the last, no longer.
    for i in 0..100 {
        fs.tx(|tx| tx.create_node(root, &format!("far {i}"), FILE, 0, 0)).unwrap();
    }
    fs.tx(|tx| tx.remove_node(root, "fill", Node::MODE_FILE)).unwrap();
    fs.durable().unwrap();
    let image = fs.disk.data;
    let (near, far) = (block_of(&image, &["Letters", "letter 2"]), block_of(&image, &["far 99"]));
    let target = 8 * 1024 * 1024;
    assert!(near * BLOCK_SIZE < target && far * BLOCK_SIZE > target, "{near} {far}");
    for (block, fits) in [(near, true), (far, false)] {
        let (mut fs, health) = sick(&image, &[block]);
        let plan = bad::look(&mut fs, tries(), || {}, LOST).unwrap();
        bad::give_up(&mut fs, tries(), || {}, LOST, plan.number()).unwrap();
        let before = see(&mut fs).unwrap();
        let data = fs.disk.data;
        // As `dashfs_resize` opens it: nothing deferred.
        let mut fs = open(&data, &health).unwrap();
        fs.disk.cache.clear();
        assert_eq!(fs.shrink(target).is_ok(), fits, "block {block}");
        assert_eq!(fs.header.size() == target, fits);
        assert!(clean(&mut fs, true));
        assert!(see(&mut fs).unwrap() == before, "block {block}: something changed");
    }
}

/// A disk with things of everybody and the encrypted volume of a person; the number of the volume.
fn with_an_encrypted_volume() -> (Vec<u8>, u64) {
    let sick = Sick { data: vec![0; SIZE as usize], cache: BTreeSet::new(), health: Rc::default() };
    let mut fs = FileSystem::create(sick, None, 0, 0).unwrap();
    let root = TreePtr::root();
    let hers = fs
        .tx(|tx| tx.create_encrypted_volume("Hers", 0, 0, PASSWORD, &[7; 32], [7; 16], crate::seal::Cost::CHEAP))
        .unwrap();
    for (volume, first) in [(0, 0), (hers, 40)] {
        for d in 0..3 {
            let drawer = fs.tx_in(volume, |tx| tx.create_node(root, &format!("drawer {d}"), DIR, 0, 0)).unwrap().ptr();
            for i in 0..4 {
                fs.tx_in(volume, |tx| {
                    let file = tx.create_node(drawer, &format!("letter {i}"), FILE, 0, 0)?.ptr();
                    tx.write_node(file, 0, &letter(first + d * 4 + i), 0, 0)?;
                    if i == 0 { tx.set_comment(file, "comment") } else { Ok(()) }
                })
                .unwrap();
            }
        }
    }
    fs.durable().unwrap();
    assert!(clean(&mut fs, true), "the disk of the test is not well");
    (fs.disk.data, hers)
}

const PASSWORD: &[u8] = b"a password";

/// The checker never has the key of an encrypted volume, and the service has it only while its person is in. Without it,
/// nothing of the volume may be lost, whatever fails; with it, what fails in it is repaired like the rest.
#[test]
fn a_sector_of_an_encrypted_volume() {
    let (image, hers) = with_an_encrypted_volume();
    let with_key = |image: &[u8], health: &Rc<Health>| {
        let mut fs = open(image, health)?;
        fs.tx(|tx| tx.unlock_volume(hers, PASSWORD))?;
        fs.disk.cache.clear();
        Ok::<Fs, Error>(fs)
    };
    let before = see(&mut with_key(&image, &Rc::default()).unwrap()).unwrap();
    let health = Rc::new(Health::default());
    let mut fs = with_key(&image, &health).unwrap();
    health.recording.set(true);
    assert!(clean(&mut fs, false));
    let blocks: Vec<u64> = health.read.borrow().iter().copied().collect();
    let count = std::sync::Mutex::new(BTreeMap::<&str, u32>::new());
    let failures = in_parallel(&blocks, |&block| {
        let say = |what: &'static str| *count.lock().unwrap().entry(what).or_default() += 1;
        let text = |what: &'static str| move |e: Error| format!("block {block}, {what}: {e}");
        let bad = Rc::new(Health::default());
        let mut checker = open(&image, &bad).map_err(text("open"))?;
        checker.disk.cache.clear();
        let mut closed = open(&image, &bad).map_err(text("open"))?;
        closed.disk.cache.clear();
        let mut opened = with_key(&image, &bad).map_err(text("open"))?;
        bad.bad.borrow_mut().insert(block);
        let found = bad::find(&mut checker, tries(), || {}).map_err(text("find"))?;
        if found != [(block, 1)] {
            say("not seen without the key");
        }
        // Without the key.
        let plan = bad::look_without(&mut closed, &found, LOST).map_err(text("look, closed"))?;
        if !plan.clean {
            let done = bad::give_up_without(&mut closed, &found, LOST, plan.number()).map_err(text("give up, closed"))?;
            say(if done.left.is_empty() { "repaired without the key" } else { "left without the key" });
            let mut after = with_key(&closed.disk.data, &Rc::default()).map_err(text("after, closed"))?;
            let seen = see(&mut after).map_err(text("see, closed"))?;
            as_said(&done, &before, &seen).map_err(|e| format!("block {block}, closed: {e}"))?;
        }
        // With it. What the checker cannot see, the service does, and the checker makes sure.
        let mut found = found;
        let mut looked = bad::look_without(&mut opened, &found, LOST);
        let suspects = bad::suspects(&mut opened);
        if looked.as_ref().is_err_and(|e| e.errno == EIO) && !suspects.is_empty() {
            found = bad::find_also(&mut checker, &suspects, tries(), || {}).map_err(text("find also"))?;
            if found != [(block, 1)] {
                return Err(format!("block {block}: found {found:?}"));
            }
            looked = bad::look_without(&mut opened, &found, LOST);
        }
        let plan = looked.map_err(text("look, open"))?;
        if !plan.clean {
            let done = bad::give_up_without(&mut opened, &found, LOST, plan.number()).map_err(text("give up, open"))?;
            if !done.left.is_empty() {
                return Err(format!("block {block}, open: left {:?}", done.left));
            }
            say("repaired with the key");
            let again = Rc::new(Health::default());
            again.bad.borrow_mut().insert(block);
            let mut after = with_key(&opened.disk.data, &again).map_err(text("after, open"))?;
            if !clean(&mut after, true) {
                return Err(format!("block {block}, open: repaired, not clean"));
            }
            let seen = see(&mut after).map_err(text("see, open"))?;
            as_said(&done, &before, &seen).map_err(|e| format!("block {block}, open: {e}"))?;
        }
        Ok(())
    });
    println!("{} blocks: {:?}", blocks.len(), count.lock().unwrap());
    assert!(failures.is_empty(), "{} of {}\n{}", failures.len(), blocks.len(), failures.join("\n"));
}

/// The same with a block that is read and is not what it was, in the repair of every start: the volumes of the people are
/// closed then. With the block as it was, everything is there.
#[test]
fn a_start_with_an_encrypted_volume_damaged_loses_nothing_of_it() {
    let (image, hers) = with_an_encrypted_volume();
    let with_key = |image: &[u8], health: &Rc<Health>| {
        let mut fs = open(image, health)?;
        fs.tx(|tx| tx.unlock_volume(hers, PASSWORD))?;
        Ok::<Fs, Error>(fs)
    };
    let before = see(&mut with_key(&image, &Rc::default()).unwrap()).unwrap();
    // The blocks of the volume: those that the check reads with the key and not without the volume.
    let read = |fs: &mut Fs, health: &Health| {
        fs.disk.cache.clear();
        health.recording.set(true);
        assert!(clean(fs, false));
        health.read.take()
    };
    let health = Rc::new(Health::default());
    let all = read(&mut with_key(&image, &health).unwrap(), &health);
    let health = Rc::new(Health::default());
    let mut without = with_key(&image, &health).unwrap();
    without.tx(|tx| tx.lock_volume(hers)).unwrap();
    without.tx(|tx| tx.delete_volume(hers)).unwrap();
    without.durable().unwrap();
    let others = read(&mut without, &health);
    let blocks: Vec<u64> = all.difference(&others).copied().collect();
    let failures = in_parallel(&blocks, |&block| {
        let at = (block * BLOCK_SIZE) as usize..((block + 1) * BLOCK_SIZE) as usize;
        let mut damaged = image.clone();
        damaged[at.clone()].iter_mut().for_each(|b| *b ^= 0x5a);
        let mut fs = open(&damaged, &Rc::default()).map_err(|e| format!("block {block}, open: {e}"))?;
        let left = match repair::repair(&mut fs, Options { data: false }, true, LOST) {
            // One of the two copies of its keys: written anew from the other.
            Ok((first, Some(after))) if matches!(first.problems[..], [Problem::KeysCopy { .. }]) && after.is_clean() => {
                let mut fs = with_key(&fs.disk.data, &Rc::default()).map_err(|e| format!("block {block}, keys: {e}"))?;
                let same = see(&mut fs).is_ok_and(|now| now == before);
                return if same { Ok(()) } else { Err(format!("block {block}: a copy of the keys, and something is lost")) };
            }
            // The list of free blocks, written anew when opening: it is not of the volume.
            Ok((first, None)) if first.is_clean() => return Ok(()),
            Ok((first, after)) => after.unwrap_or(first).problems,
            Err(e) => return Err(format!("block {block}, repair: {e}")),
        };
        fs.durable().unwrap();
        if fs.disk.data[at.clone()] != damaged[at.clone()] {
            return Err(format!("block {block}: written over; left {left:?}"));
        }
        let mut healed = fs.disk.data.clone();
        healed[at.clone()].copy_from_slice(&image[at]);
        let mut fs = with_key(&healed, &Rc::default()).map_err(|e| format!("block {block}, healed: {e}"))?;
        if see(&mut fs).map_err(|e| e.errno) != Ok(before.clone()) {
            return Err(format!("block {block}: something is lost; left {left:?}"));
        }
        if !clean(&mut fs, true) {
            let report = fs.tx(|tx| check::check(tx, Options { data: true }, true)).unwrap();
            return Err(format!("block {block}: not clean: {:?}; left {left:?}", report.problems));
        }
        Ok(())
    });
    assert!(failures.is_empty(), "{} of {}\n{}", failures.len(), blocks.len(), failures.join("\n"));
}
