//! DashOS (rama `reparar-disco-falla`): a disk that fails to read for a moment is not a damaged disk. The repair at boot
//! must not throw away what it could not read then: when the disk answers again, everything has to be there.

use std::cell::Cell;
use std::rc::Rc;

use syscall::error::{EIO, Error, Result};

use crate::check::{self, Options};
use crate::repair;
use crate::{BLOCK_SIZE, Disk, DiskMemory, FileSystem, Node, TreePtr};

const SIZE: u64 = 16 * 1024 * 1024;
const FILE: u16 = Node::MODE_FILE | 0o644;
const DIR: u16 = Node::MODE_DIR | 0o755;

/// Which reads fail: those that touch block `block` (all, without it), the next `times` times.
#[derive(Default)]
struct Fault {
    block: Cell<Option<u64>>,
    times: Cell<u32>,
    /// Reads that go well before the first that fails, and all the reads there have been.
    skip: Cell<u32>,
    reads: Cell<u32>,
    failed: Cell<u32>,
}

struct Failing {
    disk: DiskMemory,
    fault: Rc<Fault>,
}

impl Disk for Failing {
    unsafe fn read_at(&mut self, block: u64, buffer: &mut [u8]) -> Result<usize> {
        let end = block + (buffer.len() as u64).div_ceil(BLOCK_SIZE);
        let hit = self.fault.block.get().is_none_or(|b| (block..end).contains(&b));
        self.fault.reads.set(self.fault.reads.get() + 1);
        if hit && self.fault.skip.get() > 0 {
            self.fault.skip.set(self.fault.skip.get() - 1);
        } else if hit && self.fault.times.get() > 0 {
            self.fault.times.set(self.fault.times.get() - 1);
            self.fault.failed.set(self.fault.failed.get() + 1);
            return Err(Error::new(EIO));
        }
        unsafe { self.disk.read_at(block, buffer) }
    }

    unsafe fn write_at(&mut self, block: u64, buffer: &[u8]) -> Result<usize> {
        unsafe { self.disk.write_at(block, buffer) }
    }

    fn size(&mut self) -> Result<u64> {
        self.disk.size()
    }
}

type Fs = FileSystem<Failing>;

fn data(i: usize) -> Vec<u8> {
    (0..200_000).map(|k| (k * 31 + i * 7 + k / 251) as u8).collect()
}

/// A drawer with 20 files, and where the nodes of the root, the drawer and one file are.
fn disk() -> (Fs, Rc<Fault>, Vec<(&'static str, u64)>) {
    let fault = Rc::new(Fault::default());
    let disk = Failing { disk: DiskMemory::new(SIZE), fault: fault.clone() };
    let mut fs = FileSystem::create(disk, None, 0, 0).unwrap();
    let drawer = fs.tx(|tx| tx.create_node(TreePtr::root(), "Cartas", DIR, 0, 0)).unwrap().ptr();
    let mut one = TreePtr::root();
    for i in 0..20 {
        let f = fs.tx(|tx| tx.create_node(drawer, &format!("carta {i}"), FILE, 0, 0)).unwrap().ptr();
        fs.tx(|tx| tx.write_node(f, 0, &data(i), 0, 0)).unwrap();
        if i == 7 {
            one = f;
        }
    }
    let base = fs.block;
    let mut at = |node| base + fs.tx(|tx| tx.read_tree_and_addr(node)).unwrap().1.index();
    let places = vec![("the root", at(TreePtr::root())), ("the drawer", at(drawer)), ("a file", at(one))];
    (fs, fault, places)
}

fn all_there(fs: &mut Fs) -> core::result::Result<(), String> {
    let drawer = fs.tx(|tx| tx.find_node(TreePtr::root(), "Cartas")).map_err(|e| format!("no drawer: {e}"))?.ptr();
    for i in 0..20 {
        let node = fs.tx(|tx| tx.find_node(drawer, &format!("carta {i}"))).map_err(|e| format!("letter {i} lost: {e}"))?;
        let mut buf = vec![0; node.data().size() as usize];
        fs.tx(|tx| tx.read_node(node.ptr(), 0, &mut buf, 0, 0)).map_err(|e| format!("letter {i}: {e}"))?;
        if buf != data(i) {
            return Err(format!("letter {i} changed"));
        }
    }
    let report = fs.tx(|tx| check::check(tx, Options { data: true }, true)).map_err(|e| format!("check: {e}"))?;
    if report.is_clean() { Ok(()) } else { Err(format!("{:?}", report.problems)) }
}

/// Opens the disk, repairs it while the reads fail as `block` and `times` say, and looks at it with the disk well again.
fn after_failing(what: &str, block: Option<u64>, times: u32) -> core::result::Result<(), String> {
    let (fs, fault, _) = disk();
    let (disk, base) = (fs.disk, fs.block);
    let mut fs = FileSystem::open(disk, None, Some(base), true).unwrap();
    fault.block.set(block);
    fault.times.set(times);
    let repaired = repair::repair(&mut fs, Options { data: false }, true, "Perdidos");
    assert!(fault.failed.get() > 0, "{what}: no read failed, this proves nothing");
    fault.times.set(0);
    let said = match &repaired {
        Ok((before, after)) => format!("{} problems, left {:?}", before.problems.len(), after.as_ref().map(|a| a.problems.len())),
        Err(e) => format!("not repaired: {e}"),
    };
    let mut fs = FileSystem::open(fs.disk, None, Some(base), true).map_err(|e| format!("{what} ({said}): does not open: {e}"))?;
    all_there(&mut fs).map_err(|e| format!("{what}, {times} times ({said}): {e}"))
}

#[test]
fn a_read_that_fails_for_a_moment_loses_nothing() {
    let places = disk().2;
    let mut lost = Vec::new();
    for (what, block) in places {
        for times in [1, 2, 5, u32::MAX] {
            lost.extend(after_failing(what, Some(block), times).err());
        }
    }
    for times in [1, 3, 20] {
        lost.extend(after_failing("any block", None, times).err());
    }
    assert!(lost.is_empty(), "\n{}", lost.join("\n"));
}

/// The image of a disk with one letter (the seventh) really damaged, and the block of its header.
fn damaged() -> (Vec<u8>, u64) {
    let (mut fs, _, places) = disk();
    let mut image = vec![0; SIZE as usize];
    unsafe { fs.disk.disk.read_at(0, &mut image).unwrap() };
    image[(places[2].1 * BLOCK_SIZE) as usize + 100] ^= 0x5A;
    (image, fs.block)
}

/// Repairs `image` with the reads failing from number `skip` on, `times` times. The disk after it, how many reads there
/// were, how many failed, and whether it said that it went well.
fn repair_failing(image: &[u8], base: u64, skip: u32, times: u32) -> (Fs, u32, u32, bool) {
    let mut disk = DiskMemory::new(SIZE);
    unsafe { disk.write_at(0, image).unwrap() };
    let fault = Rc::new(Fault::default());
    let mut fs = FileSystem::open(Failing { disk, fault: fault.clone() }, None, Some(base), true).unwrap();
    fault.reads.set(0);
    fault.skip.set(skip);
    fault.times.set(times);
    let done = repair::repair(&mut fs, Options { data: false }, true, "Perdidos").is_ok();
    let (reads, failed) = (fault.reads.get(), fault.failed.get());
    fault.times.set(0);
    (FileSystem::open(fs.disk, None, Some(base), true).unwrap(), reads, failed, done)
}

#[test]
fn a_repair_cut_short_by_the_disk_loses_nothing_more() {
    let (image, base) = damaged();
    let (_, reads, _, done) = repair_failing(&image, base, 0, 0);
    assert!(done && reads > 50, "{reads} reads");
    let one = |skip: u32, times: u32| -> bool {
        let (mut fs, _, failed, done) = repair_failing(&image, base, skip, times);
        assert!(failed > 0, "read {skip}: none failed");
        assert!(!done, "read {skip}, {times} times: it says that it went well");
        // Tried again with the disk well: repaired, and only the damaged letter is missing.
        let (before, after) = repair::repair(&mut fs, Options { data: false }, true, "Perdidos").unwrap();
        assert!(before.is_clean() || after.as_ref().is_some_and(|a| a.is_clean()), "read {skip}: not clean");
        let drawer = fs.tx(|tx| tx.find_node(TreePtr::root(), "Cartas")).unwrap().ptr();
        for i in (0..20).filter(|&i| i != 7) {
            let node = fs.tx(|tx| tx.find_node(drawer, &format!("carta {i}"))).unwrap_or_else(|e| panic!("read {skip}: letter {i}: {e}"));
            let mut buf = vec![0; node.data().size() as usize];
            fs.tx(|tx| tx.read_node(node.ptr(), 0, &mut buf, 0, 0)).unwrap();
            assert!(buf == data(i), "read {skip}: letter {i} changed");
        }
        after.is_some()
    };
    let before_writing: usize = std::thread::scope(|s| {
        let one = &one;
        let threads: Vec<_> = (0..4)
            .map(|t| s.spawn(move || (t..reads).step_by(4).flat_map(|k| [one(k, 1), one(k, u32::MAX)]).filter(|&b| b).count()))
            .collect();
        threads.into_iter().map(|t| t.join().unwrap()).sum()
    });
    println!("{reads} reads, each failing once and for ever: {before_writing} times nothing was repaired yet");
    assert!(before_writing > 0 && before_writing < 2 * reads as usize);
}
