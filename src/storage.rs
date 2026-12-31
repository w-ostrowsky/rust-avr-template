//! Settings storage that survives power loss during a write.
//!
//! Records alternate between two slots at the start of the memory. Each one
//! holds a sequence number, the data and a checksum. If a write is
//! interrupted, its checksum is wrong and the previous record is used.

/// Byte-addressed non-volatile memory.
pub trait Memory {
    /// Returns false while a write is in progress.
    fn is_ready(&self) -> bool;
    fn read(&self, address: u16) -> u8;
    /// Start to write a byte. Call only when the memory is ready.
    fn write(&mut self, address: u16, value: u8);
}

/// Sequence number of a slot that was never written: erased EEPROM reads as
/// 0xFF. Without it, the checksum of blank memory would be correct for some
/// combinations of version and size.
const EMPTY: u8 = 0xFF;

/// Stores `N` bytes of data. Uses `2 * (N + 2)` bytes of memory.
///
/// Change `VERSION` when the meaning of the data changes. Records of another
/// version are ignored. It must not be 0, because the checksum would then
/// accept memory filled with zeros.
pub struct Store<const VERSION: u8, const N: usize> {
    /// Slot and sequence number of the current record.
    current: Option<(u8, u8)>,
    /// The rest of the current record, while it is being written.
    unwritten: Option<Unwritten<N>>,
}

struct Unwritten<const N: usize> {
    data: [u8; N],
    /// Position in the record of the next byte.
    position: u8,
    /// Checksum of the bytes before `position`.
    crc: u8,
}

impl<const VERSION: u8, const N: usize> Store<VERSION, N> {
    /// Find the most recent valid record and return its data.
    pub fn open(memory: &impl Memory) -> (Self, Option<[u8; N]>) {
        const { assert!(VERSION != 0 && N <= 253) };

        let first = Self::read_slot(memory, 0);
        let second = Self::read_slot(memory, 1);

        let (slot, (sequence, data)) = match (first, second) {
            // The newer record is one ahead, also across the wrap-around.
            (Some(a), Some(b)) if b.0 == next_sequence(a.0) => (1, b),
            (Some(a), _) => (0, a),
            (None, Some(b)) => (1, b),
            (None, None) => {
                let store = Self {
                    current: None,
                    unwritten: None,
                };
                return (store, None);
            }
        };

        let store = Self {
            current: Some((slot, sequence)),
            unwritten: None,
        };
        (store, Some(data))
    }

    /// Start to write a new record. Continue with [`Self::poll`] until
    /// [`Self::is_saving`] returns false.
    ///
    /// Call only when the data changed, because EEPROM cells wear out after
    /// about 100 000 writes, and not while still saving.
    pub fn save(&mut self, memory: &mut impl Memory, data: [u8; N]) {
        self.current = Some(match self.current {
            Some((slot, sequence)) => (slot ^ 1, next_sequence(sequence)),
            None => (0, 0),
        });
        self.unwritten = Some(Unwritten {
            data,
            position: 0,
            crc: VERSION,
        });
        self.poll(memory);
    }

    /// Returns true until the record is completely written.
    pub fn is_saving(&self) -> bool {
        self.unwritten.is_some()
    }

    /// Continue to write the record until the memory is busy.
    pub fn poll(&mut self, memory: &mut impl Memory) {
        let (Some((slot, sequence)), Some(record)) = (self.current, &mut self.unwritten) else {
            return;
        };

        while memory.is_ready() {
            let position = usize::from(record.position);
            if position == N + 2 {
                self.unwritten = None;
                return;
            }

            // The checksum comes last, so an incomplete record is invalid.
            let byte = match position {
                0 => sequence,
                _ if position <= N => record.data[position - 1],
                _ => record.crc,
            };
            memory.write(Self::slot_address(slot) + position as u16, byte);
            record.crc = crc8(record.crc, byte);
            record.position += 1;
        }
    }

    fn read_slot(memory: &impl Memory, slot: u8) -> Option<(u8, [u8; N])> {
        let mut address = Self::slot_address(slot);
        let sequence = memory.read(address);
        if sequence == EMPTY {
            return None;
        }

        let mut crc = crc8(VERSION, sequence);
        let mut data = [0; N];
        for byte in &mut data {
            address += 1;
            *byte = memory.read(address);
            crc = crc8(crc, *byte);
        }

        (memory.read(address + 1) == crc).then_some((sequence, data))
    }

    fn slot_address(slot: u8) -> u16 {
        u16::from(slot) * (N as u16 + 2)
    }
}

/// Saves data whenever it changes.
pub struct Saver<const VERSION: u8, const N: usize> {
    store: Store<VERSION, N>,
    saved: [u8; N],
}

impl<const VERSION: u8, const N: usize> Saver<VERSION, N> {
    /// `current` is the data in use, which does not need to be saved: either
    /// from the store or the defaults.
    pub fn new(store: Store<VERSION, N>, current: [u8; N]) -> Self {
        Self {
            store,
            saved: current,
        }
    }

    /// Save `data` if it changed. Call in every main loop iteration; it never
    /// waits. Changes during a save are saved after it.
    pub fn update(&mut self, memory: &mut impl Memory, data: [u8; N]) {
        self.store.poll(memory);
        if !self.store.is_saving() && data != self.saved {
            self.saved = data;
            self.store.save(memory, data);
        }
    }

    /// Returns true until the last change is completely written.
    pub fn is_saving(&self) -> bool {
        self.store.is_saving()
    }
}

/// The sequence number after `sequence`, skipping [`EMPTY`].
fn next_sequence(sequence: u8) -> u8 {
    match sequence.wrapping_add(1) {
        EMPTY => 0,
        next => next,
    }
}

/// Add one byte to a CRC-8 (polynomial 0x07).
fn crc8(crc: u8, byte: u8) -> u8 {
    let mut crc = crc ^ byte;
    for _ in 0..8 {
        crc = if crc & 0x80 != 0 {
            crc << 1 ^ 0x07
        } else {
            crc << 1
        };
    }
    crc
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Memory that is busy after each write, like an EEPROM, and that loses
    /// power after a number of writes.
    struct Ram {
        bytes: [u8; 16],
        busy: bool,
        writes_left: usize,
    }

    impl Ram {
        fn filled(value: u8) -> Self {
            Self {
                bytes: [value; 16],
                busy: false,
                writes_left: usize::MAX,
            }
        }
    }

    impl Memory for Ram {
        fn is_ready(&self) -> bool {
            !self.busy
        }

        fn read(&self, address: u16) -> u8 {
            self.bytes[address as usize]
        }

        fn write(&mut self, address: u16, value: u8) {
            assert!(!self.busy);
            self.busy = true;
            if self.writes_left > 0 {
                self.writes_left -= 1;
                self.bytes[address as usize] = value;
            }
        }
    }

    fn save<const V: u8>(store: &mut Store<V, 2>, memory: &mut Ram, data: [u8; 2]) {
        store.save(memory, data);
        finish(store, memory);
    }

    /// Let the memory complete its writes. Returns the number of polls.
    fn finish<const V: u8>(store: &mut Store<V, 2>, memory: &mut Ram) -> usize {
        let mut polls = 0;
        while store.is_saving() {
            memory.busy = false;
            store.poll(memory);
            polls += 1;
        }
        polls
    }

    fn load(memory: &Ram) -> Option<[u8; 2]> {
        Store::<1, 2>::open(memory).1
    }

    #[test]
    fn blank_memory_has_no_data() {
        assert_eq!(load(&Ram::filled(0xFF)), None);
        assert_eq!(load(&Ram::filled(0x00)), None);
    }

    #[test]
    fn blank_memory_with_a_matching_checksum_has_no_data() {
        const VERSION: u8 = 198;
        // The checksum alone would accept two bytes of blank data.
        let crc = [0xFF; 3].into_iter().fold(VERSION, crc8);
        assert_eq!(crc, 0xFF);

        let memory = Ram::filled(0xFF);
        assert_eq!(Store::<VERSION, 2>::open(&memory).1, None);
    }

    #[test]
    fn returns_latest_data_across_sequence_wrap_around() {
        let mut memory = Ram::filled(0xFF);
        for i in 0..600_u16 {
            let (mut store, _) = Store::<1, 2>::open(&memory);
            save(&mut store, &mut memory, i.to_le_bytes());
            assert_eq!(load(&memory), Some(i.to_le_bytes()));
        }
    }

    #[test]
    fn interrupted_write_keeps_previous_data() {
        for writes in 0..4 {
            let mut memory = Ram::filled(0xFF);
            let (mut store, _) = Store::<1, 2>::open(&memory);
            save(&mut store, &mut memory, [1, 2]);
            save(&mut store, &mut memory, [3, 4]);

            memory.writes_left = writes;
            save(&mut store, &mut memory, [5, 6]);
            assert_eq!(load(&memory), Some([3, 4]), "after {writes} writes");
        }
    }

    #[test]
    fn saving_does_not_wait_for_the_memory() {
        let mut memory = Ram::filled(0xFF);
        let (mut store, _) = Store::<1, 2>::open(&memory);
        assert!(!store.is_saving());

        // `Ram` panics when written while busy.
        store.save(&mut memory, [1, 2]);
        store.poll(&mut memory);
        store.poll(&mut memory);
        assert!(store.is_saving());
        assert_eq!(load(&memory), None);

        // Four bytes: `save` wrote the first one, and the last poll sees the
        // end of the last write.
        assert_eq!(finish(&mut store, &mut memory), 4);
        assert_eq!(load(&memory), Some([1, 2]));
    }

    #[test]
    fn ignores_other_versions() {
        let mut memory = Ram::filled(0xFF);
        let (mut store, _) = Store::<2, 2>::open(&memory);
        save(&mut store, &mut memory, [1, 2]);
        assert_eq!(load(&memory), None);
    }

    fn saver(memory: &Ram, current: [u8; 2]) -> Saver<1, 2> {
        Saver::new(Store::open(memory).0, current)
    }

    /// Update with the same data until it is saved.
    fn finish_saver(saver: &mut Saver<1, 2>, memory: &mut Ram, data: [u8; 2]) {
        for _ in 0..20 {
            memory.busy = false;
            saver.update(memory, data);
        }
        assert!(!saver.is_saving());
    }

    #[test]
    fn saver_writes_only_changes() {
        let mut memory = Ram::filled(0xFF);
        let mut saver = saver(&memory, [1, 2]);

        finish_saver(&mut saver, &mut memory, [1, 2]);
        assert_eq!(load(&memory), None);

        finish_saver(&mut saver, &mut memory, [3, 4]);
        assert_eq!(load(&memory), Some([3, 4]));

        let before = memory.bytes;
        finish_saver(&mut saver, &mut memory, [3, 4]);
        assert_eq!(memory.bytes, before);
    }

    #[test]
    fn saver_saves_a_change_during_a_save_after_it() {
        let mut memory = Ram::filled(0xFF);
        let mut saver = saver(&memory, [0, 0]);

        saver.update(&mut memory, [1, 2]);
        assert!(saver.is_saving());

        // The first record is completed with its own data.
        while load(&memory).is_none() {
            assert!(saver.is_saving());
            memory.busy = false;
            saver.update(&mut memory, [3, 4]);
        }
        assert_eq!(load(&memory), Some([1, 2]));
        assert!(saver.is_saving());

        finish_saver(&mut saver, &mut memory, [3, 4]);
        assert_eq!(load(&memory), Some([3, 4]));
    }
}
