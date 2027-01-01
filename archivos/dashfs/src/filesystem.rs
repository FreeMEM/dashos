use aes::Aes128;
use alloc::{
    collections::{BTreeMap, VecDeque},
    vec,
    vec::Vec,
};
use syscall::error::{EIO, EKEYREJECTED, ENOENT, ENOKEY, Error, Result};
use xts_mode::{Xts128, get_tweak_default};

use crate::{AllocEntry, AllocList, BlockData, BlockTrait, Node, NodeFlags, TreeList};
#[cfg(feature = "std")]
use crate::{Key, KeySlot, Salt};
use crate::{
    Allocator, BLOCK_SIZE, BlockAddr, BlockLevel, BlockMeta, Disk, HEADER_RING, Header,
    RECORD_SIZE, Transaction,
};

fn compress_cache() -> Vec<u8> {
    vec![0; lz4_flex::block::get_maximum_output_size(RECORD_SIZE as usize)]
}

/// A file system
pub struct FileSystem<D: Disk> {
    //TODO: make private
    pub disk: D,
    //TODO: make private
    pub block: u64,
    //TODO: make private
    pub header: Header,
    pub(crate) allocator: Allocator,
    pub(crate) cipher_opt: Option<Xts128<Aes128>>,
    pub(crate) compress_cache: Vec<u8>,
    /// How many times each node is open, by `Transaction::usage_key`: the volume and the node.
    pub node_usages: BTreeMap<u64, u64>,
    /// Blocks (address and hash) whose hash was checked when read from the disk, while the disk keeps them in memory
    /// (`Disk::last_read_from_memory`): read again from there, they are not checked again (DashOS, F4).
    pub(crate) verified: alloc::collections::BTreeSet<(u64, u64)>,
    /// The keys of the encrypted volumes that are unlocked, by volume (FS10c).
    pub(crate) unlocked: BTreeMap<u64, alloc::sync::Arc<crate::seal::VolumeCipher>>,
    /// Transactions are committed in memory only: their blocks go to the disk without a flush and the header is not
    /// written until `durable` (DashOS, step B of docs/MULTITAREA_LOOP.md). The disk must keep what is written until
    /// its next `flush`, which writes it out first: a crash then leaves the last durable state, never a mix.
    pub deferred: bool,
    /// The header in memory is newer than the one on disk (only while `deferred`).
    pub(crate) header_dirty: bool,
    /// Blocks freed since the last `durable`: the header on disk may still use them, so they are not reused until it
    /// is replaced.
    pub(crate) quarantine: Vec<BlockAddr>,
    /// Blocks allocated since the last `durable` (index and count): the header on disk does not use them, so when
    /// freed they are reused at once and what was written to them is forgotten.
    pub(crate) fresh: alloc::collections::BTreeSet<(u64, u64)>,
    /// DashOS, A15: while `Some`, a reader outside (the checker) may be reading any header made durable since `hold`,
    /// so the blocks they use are not reused: what `durable` would give back waits here until `release`.
    pub(crate) held: Option<Vec<BlockAddr>>,
    /// DashOS: how many reads the disk has not answered since it was opened. What it did not give is not known to be
    /// damaged: `repair` looks here before it throws anything away.
    pub(crate) unanswered: u64,
    /// DashOS (`bad`): the reads not answered, as (first block in the file system, count), up to a few.
    pub(crate) silent: Vec<(u64, u64)>,
    /// DashOS (`bad`): what fails every time it is read, as an administrator was told. Reads that touch it fail at once and
    /// do not count as not answered.
    pub(crate) bad: Vec<(u64, u64)>,
}

impl<D: Disk> FileSystem<D> {
    /// DashOS: how many reads the disk has not answered since it was opened (`repair` gives up when it grows).
    pub fn unanswered(&self) -> u64 {
        self.unanswered
    }

    /// Open a file system on a disk
    pub fn open(
        disk: D,
        password_opt: Option<&[u8]>,
        block_opt: Option<u64>,
        cleanup: bool,
    ) -> Result<Self> {
        Self::open_inner(disk, password_opt, block_opt, cleanup, false).map(|(fs, _)| fs)
    }

    /// Open a file system to check or repair it (`check`). An allocation log that cannot be read leaves the
    /// allocator empty instead of failing: the second value says whether it was read.
    pub fn open_to_check(
        disk: D,
        password_opt: Option<&[u8]>,
        block_opt: Option<u64>,
    ) -> Result<(Self, bool)> {
        Self::open_inner(disk, password_opt, block_opt, false, true)
    }

    fn open_inner(
        mut disk: D,
        password_opt: Option<&[u8]>,
        block_opt: Option<u64>,
        cleanup: bool,
        damaged_allocator: bool,
    ) -> Result<(Self, bool)> {
        // With a known start, any slot of its header ring will do: slot 0 may be the one torn by a power cut.
        for ring_block in block_opt.map_or(0..65536, |x| x..x + HEADER_RING) {
            let mut header = Header::default();
            unsafe { disk.read_at(ring_block, &mut header)? };

            // Skip invalid headers
            if !header.valid() {
                continue;
            }

            let block = ring_block - (header.generation() % HEADER_RING);
            // DashOS: the whole ring in one read, not one read per slot (256 reads of a block, some 25 ms at each
            // start in QEMU).
            let mut ring = vec![0u8; (HEADER_RING * BLOCK_SIZE) as usize];
            unsafe { disk.read_at(block, &mut ring)? };
            let mut newest: Vec<Header> = Vec::new();
            for slot in ring.chunks_exact(BLOCK_SIZE as usize) {
                let mut other_header = Header::default();
                other_header.copy_from_slice(slot);

                // Skip invalid headers
                if !other_header.valid() {
                    continue;
                }
                newest.push(other_header);
            }
            newest.sort_by_key(|h| core::cmp::Reverse(h.generation()));
            // The newest, unless it was written with its blocks under one flush and they did not all arrive: then
            // the one before, whose blocks were flushed before the newest was written (DashOS, step B2).
            header = newest[0];
            if !Self::committed(&mut disk, block, &newest[0])? && newest.len() > 1 {
                header = newest[1];
            }

            // DashOS (S32): una cabecera que dice más tamaño del que tiene el disco (una partición encogida sin
            // encoger antes el sistema de archivos). Usarlo así acabaría escribiendo fuera: no se abre. Para
            // comprobarlo sí, que es como se puede arreglar (`check`: `Problem::BeyondDisk`; `shrink`).
            if !damaged_allocator
                && disk.size_is_limit()
                && let Ok(size) = disk.size()
                && (block * BLOCK_SIZE).saturating_add(header.size()) > size
            {
                #[cfg(feature = "log")]
                log::error!("OPEN: EL SISTEMA DE ARCHIVOS DICE {} BYTES Y EL DISCO TIENE {}", header.size(), size);
                return Err(Error::new(syscall::error::EINVAL));
            }

            let cipher_opt = match password_opt {
                Some(password) => {
                    if !header.encrypted() {
                        // Header not encrypted but password provided
                        return Err(Error::new(EKEYREJECTED));
                    }
                    match header.cipher(password) {
                        Some(cipher) => Some(cipher),
                        None => {
                            // Header encrypted with a different password
                            return Err(Error::new(ENOKEY));
                        }
                    }
                }
                None => {
                    if header.encrypted() {
                        // Header encrypted but no password provided
                        return Err(Error::new(ENOKEY));
                    }
                    None
                }
            };

            let mut fs = FileSystem {
                disk,
                block,
                header,
                allocator: Allocator::default(),
                cipher_opt,
                compress_cache: compress_cache(),
                node_usages: BTreeMap::new(),
                unlocked: BTreeMap::new(),
                verified: alloc::collections::BTreeSet::new(),
            unanswered: 0,
            silent: Vec::new(),
            bad: Vec::new(),
                deferred: false,
                header_dirty: false,
                quarantine: Vec::new(),
                fresh: alloc::collections::BTreeSet::new(),
                held: None,
            };

            let allocator_read = match unsafe { fs.reset_allocator() } {
                Ok(()) => true,
                Err(_) if damaged_allocator => {
                    fs.allocator = Allocator::default();
                    false
                }
                Err(err) => return Err(err),
            };

            if cleanup {
                fs.cleanup()?
            }

            return Ok((fs, allocator_read));
        }

        Err(Error::new(ENOENT))
    }

    /// Create a file system on a disk
    #[cfg(feature = "std")]
    pub fn create(
        disk: D,
        password_opt: Option<&[u8]>,
        ctime: u64,
        ctime_nsec: u32,
    ) -> Result<Self> {
        Self::create_reserved(disk, password_opt, &[], ctime, ctime_nsec)
    }

    /// Create a file system on a disk, with reserved data at the beginning
    /// Reserved data will be zero padded up to the nearest block
    /// We need to pass ctime and ctime_nsec in order to initialize the unix timestamps
    #[cfg(feature = "std")]
    pub fn create_reserved(
        mut disk: D,
        password_opt: Option<&[u8]>,
        reserved: &[u8],
        ctime: u64,
        ctime_nsec: u32,
    ) -> Result<Self> {
        let disk_size = disk.size()?;
        let disk_blocks = disk_size / BLOCK_SIZE;
        let block_offset = (reserved.len() as u64).div_ceil(BLOCK_SIZE);
        if disk_blocks < (block_offset + HEADER_RING + 4) {
            return Err(Error::new(syscall::error::ENOSPC));
        }
        let fs_blocks = disk_blocks - block_offset;

        // Fill reserved data, pad with zeroes
        for block in 0..block_offset as usize {
            let mut data = [0; BLOCK_SIZE as usize];

            let mut i = 0;
            while i < data.len() && block * BLOCK_SIZE as usize + i < reserved.len() {
                data[i] = reserved[block * BLOCK_SIZE as usize + i];
                i += 1;
            }

            unsafe {
                disk.write_at(block as u64, &data)?;
            }
        }

        let mut header = Header::new(fs_blocks * BLOCK_SIZE);

        let cipher_opt = match password_opt {
            Some(password) => {
                //TODO: handle errors
                header.key_slots[0] = KeySlot::new(
                    password,
                    Salt::new().unwrap(),
                    (Key::new().unwrap(), Key::new().unwrap()),
                )
                .unwrap();
                Some(header.key_slots[0].cipher(password).unwrap())
            }
            None => None,
        };

        Self::create_with(disk, block_offset, header, cipher_opt, ctime, ctime_nsec, false)
    }

    /// Create a file system without encryption on the whole of a disk, with the UUID given (DashOS: it needs no
    /// `std`, so the file service can make one on a disk of memory, the `RAM:` of a session).
    ///
    /// It is made and returned `deferred`, already durable: the blocks that making it frees are told to the disk
    /// (`Disk::discard`, `Disk::forget`), which a disk of memory needs to give them back. Whoever uses it calls
    /// `durable` after its transactions.
    pub fn create_plain(mut disk: D, uuid: [u8; 16], ctime: u64, ctime_nsec: u32) -> Result<Self> {
        let disk_blocks = disk.size()? / BLOCK_SIZE;
        if disk_blocks < HEADER_RING + 4 {
            return Err(Error::new(syscall::error::ENOSPC));
        }
        let header = Header::with_uuid(disk_blocks * BLOCK_SIZE, uuid);
        Self::create_with(disk, 0, header, None, ctime, ctime_nsec, true)
    }

    /// The rest of creating a file system: the first headers, the allocator and the root. With `deferred`, its
    /// transactions are committed in memory and made durable at the end (see `create_plain`).
    fn create_with(
        disk: D,
        block_offset: u64,
        header: Header,
        cipher_opt: Option<Xts128<Aes128>>,
        ctime: u64,
        ctime_nsec: u32,
        deferred: bool,
    ) -> Result<Self> {
        let fs_blocks = header.size() / BLOCK_SIZE;
        let mut fs = FileSystem {
            disk,
            block: block_offset,
            header,
            allocator: Allocator::default(),
            cipher_opt,
            compress_cache: compress_cache(),
            node_usages: BTreeMap::new(),
            unlocked: BTreeMap::new(),
            verified: alloc::collections::BTreeSet::new(),
            unanswered: 0,
            silent: Vec::new(),
            bad: Vec::new(),
            deferred: false,
            header_dirty: false,
            quarantine: Vec::new(),
            fresh: alloc::collections::BTreeSet::new(),
            held: None,
        };

        // Write header generation zero
        let count = unsafe { fs.disk.write_at(fs.block, &fs.header)? };
        if count != core::mem::size_of_val(&fs.header) {
            // Wrote wrong number of bytes
            #[cfg(feature = "log")]
            log::error!("CREATE: WRONG NUMBER OF BYTES");
            return Err(Error::new(syscall::error::EIO));
        }

        fs.deferred = deferred;

        // Set tree and alloc pointers and write header generation one
        fs.tx(|tx| unsafe {
            let tree = BlockData::new(
                BlockAddr::new(HEADER_RING + 1, BlockMeta::default()),
                TreeList::empty(BlockLevel::default()).unwrap(),
            );

            let mut alloc = BlockData::new(
                BlockAddr::new(HEADER_RING + 2, BlockMeta::default()),
                AllocList::empty(BlockLevel::default()).unwrap(),
            );

            let alloc_free = fs_blocks - (HEADER_RING + 4);
            alloc.data_mut().entries[0] = AllocEntry::new(HEADER_RING + 4, alloc_free as i64);

            tx.header.tree = tx.write_block(tree)?;
            tx.header.alloc = tx.write_block(alloc)?;
            tx.header_changed = true;

            Ok(())
        })?;

        unsafe {
            fs.reset_allocator()?;
        }

        fs.tx(|tx| unsafe {
            let mut root = BlockData::new(
                BlockAddr::new(HEADER_RING + 3, BlockMeta::default()),
                Node::new(Node::MODE_DIR | 0o755, 0, 0, ctime, ctime_nsec),
            );
            root.data_mut().set_links(1);
            // DashFS 2: the root and what is made under it compare names without case, as in AmigaOS. Trees
            // that need case (the Linux box) start from an empty directory with `set_casefold(dir, false)`.
            let flags = root.data().flags() | NodeFlags::CASEFOLD;
            root.data_mut().set_flags(flags);
            let root_ptr = tx.write_block(root)?;
            assert_eq!(tx.insert_tree(root_ptr)?.id(), 1);
            Ok(())
        })?;

        fs.cleanup()?;
        if deferred {
            fs.durable()?;
        }

        Ok(fs)
    }

    /// Release unused nodes and squash allocation log, happens on mount (with cleanup) and unmount
    pub fn cleanup(&mut self) -> Result<()> {
        let mut tx = Transaction::new(self);
        tx.release_unused_nodes()?;
        for volume in tx.volumes()? {
            tx.enter_volume(volume.id())?;
            tx.release_unused_nodes()?;
            tx.leave_volume()?;
        }
        tx.commit(true)
    }

    /// Whether every block that `header` lists as written with it (`Header::commit`) is on the disk as written.
    fn committed(disk: &mut D, block: u64, header: &Header) -> Result<bool> {
        let commit = header.commit;
        for entry in commit.iter().take((header.commit_count.to_ne() as usize).min(crate::COMMIT_MAX)) {
            let (at, hash) = (entry[0].to_ne(), entry[1].to_ne());
            let count = (at >> 56) as usize;
            let mut data = alloc::vec![0; count * BLOCK_SIZE as usize];
            unsafe { disk.read_at(block + (at & ((1 << 56) - 1)), &mut data)? };
            if seahash::hash(&data) != hash {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Whether there are committed changes that are not yet durable (see `deferred`).
    pub fn pending(&self) -> bool {
        self.header_dirty
    }

    /// Make every committed transaction durable: their blocks first, then the header that points to them, each
    /// followed by a flush. Only then are the blocks they freed given back to the allocator.
    pub fn durable(&mut self) -> Result<()> {
        if !self.header_dirty {
            return Ok(());
        }
        // Few new blocks: they go in the header, with a hash of each, and blocks and header reach the disk under one
        // flush; opening checks them (`committed`). Many: the blocks are flushed before the header is written.
        let few = self.fresh.len() <= crate::COMMIT_MAX;
        let mut count = 0;
        if few {
            let fresh: Vec<(u64, u64)> = self.fresh.iter().copied().collect();
            for (index, blocks) in fresh {
                let mut data = alloc::vec![0; (blocks * BLOCK_SIZE) as usize];
                unsafe { self.disk.read_at(self.block + index, &mut data)? };
                self.header.commit[count] = [(index | blocks << 56).into(), seahash::hash(&data).into()];
                count += 1;
            }
        } else {
            self.disk.flush()?;
        }
        self.header.commit_count = (count as u64).into();
        let generation = self.header.update(self.cipher_opt.as_ref());
        let count = unsafe {
            self.disk
                .write_at(self.block + generation % HEADER_RING, &self.header)?
        };
        if count != core::mem::size_of_val(&self.header) {
            return Err(Error::new(syscall::error::EIO));
        }
        self.disk.flush()?;
        self.header_dirty = false;
        // A15: someone reads a photo of the disk; nothing it may use goes back to the allocator yet.
        if let Some(held) = self.held.as_mut() {
            held.append(&mut self.quarantine);
            self.fresh.clear();
            return Ok(());
        }
        // DashOS, A14: the disk may drop them now (TRIM), runs of neighbours together.
        let quarantine = core::mem::take(&mut self.quarantine);
        self.discard_blocks(&quarantine);
        for addr in quarantine {
            self.allocator.deallocate(addr);
        }
        self.fresh.clear();
        Ok(())
    }

    /// DashOS, A15: make everything durable and keep, until `release`, every block that a header on the disk uses from
    /// now on, so that a reader outside can open the disk and walk it while this file system goes on writing. Only
    /// while `deferred` (otherwise freed blocks are reused at once). Holding twice is an error (EBUSY).
    pub fn hold(&mut self) -> Result<()> {
        if !self.deferred {
            return Err(Error::new(syscall::error::EINVAL));
        }
        if self.held.is_some() {
            return Err(Error::new(syscall::error::EBUSY));
        }
        self.durable()?;
        self.held = Some(Vec::new());
        Ok(())
    }

    /// Whether a photo is held (`hold`).
    pub fn holding(&self) -> bool {
        self.held.is_some()
    }

    /// End `hold`: the blocks kept go back to the allocator (and the disk may drop them). They had already been freed
    /// in the log on the disk, so nothing is written.
    pub fn release(&mut self) {
        let Some(held) = self.held.take() else {
            return;
        };
        self.discard_blocks(&held);
        for addr in held {
            self.allocator.deallocate(addr);
        }
    }

    /// The disk may drop these blocks (A14), runs of neighbours together.
    fn discard_blocks(&mut self, addrs: &[BlockAddr]) {
        if addrs.is_empty() {
            return;
        }
        let mut runs: Vec<(u64, u64)> = addrs.iter().map(|a| (a.index(), a.level().blocks::<u64>())).collect();
        runs.sort_unstable();
        let mut ranges: Vec<(u64, u64)> = Vec::with_capacity(runs.len());
        for (start, count) in runs {
            match ranges.last_mut() {
                Some((s, c)) if *s + *c >= start => *c = (*c).max(start + count - *s),
                _ => ranges.push((start, count)),
            }
        }
        self.disk.discard(&ranges);
    }

    /// start a filesystem transaction, required for making any changes
    pub fn tx<F: FnOnce(&mut Transaction<D>) -> Result<T>, T>(&mut self, f: F) -> Result<T> {
        let mut tx = Transaction::new(self);
        let t = f(&mut tx)?;
        tx.commit(false)?;
        Ok(t)
    }

    /// A transaction in volume `volume` (0 is the main one): it sees that volume as if it were the only one (FS10).
    pub fn tx_in<F: FnOnce(&mut Transaction<D>) -> Result<T>, T>(
        &mut self,
        volume: u64,
        f: F,
    ) -> Result<T> {
        let mut tx = Transaction::new(self);
        tx.enter_volume(volume)?;
        let t = f(&mut tx)?;
        tx.commit(false)?;
        Ok(t)
    }

    pub fn allocator(&self) -> &Allocator {
        &self.allocator
    }

    /// Unsafe as it can corrupt the filesystem
    pub unsafe fn allocator_mut(&mut self) -> &mut Allocator {
        &mut self.allocator
    }

    /// Reset allocator to state stored on disk
    ///
    /// # Safety
    /// Unsafe, it must only be called when opening the filesystem
    pub(crate) unsafe fn reset_allocator(&mut self) -> Result<()> {
        self.allocator = Allocator::default();

        // To avoid having to update all prior alloc blocks, there is only a previous pointer
        // This means we need to roll back all allocations. Currently we do this by reading the
        // alloc log into a buffer to reverse it.
        let mut allocs = VecDeque::new();
        self.tx(|tx| {
            let mut alloc_ptr = tx.header.alloc;
            while !alloc_ptr.is_null() {
                let alloc = tx.read_block(alloc_ptr)?;
                alloc_ptr = alloc.data().prev;
                allocs.push_front(alloc);
            }
            Ok(())
        })?;

        for alloc in allocs {
            for entry in alloc.data().entries.iter() {
                let index = entry.index();
                let count = entry.count();
                if count < 0 {
                    for i in 0..-count {
                        let addr =
                            unsafe { BlockAddr::new(index + i as u64, BlockMeta::default()) };
                        // A log that allocates a block that is not free is damaged.
                        if self.allocator.allocate_exact(addr) != Some(addr) {
                            #[cfg(feature = "log")]
                            log::error!("RESET_ALLOCATOR: BLOCK 0x{:X} IS NOT FREE", addr.index());
                            return Err(Error::new(EIO));
                        }
                    }
                } else {
                    // DashOS: el tramo entero de una vez (lo mismo que bloque a bloque): la entrada de un disco
                    // recién hecho o recién crecido puede ser de millones de bloques.
                    self.allocator.free_run(index, count as u64);
                }
            }
        }

        Ok(())
    }

    pub(crate) fn decrypt(&mut self, data: &mut [u8], addr: BlockAddr) -> bool {
        if let Some(ref cipher) = self.cipher_opt {
            cipher.decrypt_area(
                data,
                BLOCK_SIZE as usize,
                addr.index().into(),
                get_tweak_default,
            );
            true
        } else {
            // Do nothing if encryption is disabled
            false
        }
    }

    pub(crate) fn encrypt(&mut self, data: &mut [u8], addr: BlockAddr) -> bool {
        if let Some(ref cipher) = self.cipher_opt {
            cipher.encrypt_area(
                data,
                BLOCK_SIZE as usize,
                addr.index().into(),
                get_tweak_default,
            );
            true
        } else {
            // Do nothing if encryption is disabled
            false
        }
    }
}
