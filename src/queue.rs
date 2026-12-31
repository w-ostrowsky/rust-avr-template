//! Byte queue between an interrupt handler and the main loop.

/// First-in, first-out queue for up to `N` (at most 255) bytes.
pub struct Queue<const N: usize> {
    bytes: [u8; N],
    /// Position of the oldest byte.
    first: u8,
    len: u8,
}

impl<const N: usize> Queue<N> {
    #[allow(clippy::new_without_default)]
    pub const fn new() -> Self {
        const { assert!(N >= 1 && N <= 255) };

        Self {
            bytes: [0; N],
            first: 0,
            len: 0,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn is_full(&self) -> bool {
        usize::from(self.len) == N
    }

    /// Append a byte. It is dropped if the queue is full.
    pub fn push(&mut self, byte: u8) {
        if self.is_full() {
            return;
        }

        let mut position = usize::from(self.first) + usize::from(self.len);
        if position >= N {
            position -= N;
        }
        self.bytes[position] = byte;
        self.len += 1;
    }

    /// Remove and return the oldest byte.
    pub fn pop(&mut self) -> Option<u8> {
        if self.is_empty() {
            return None;
        }

        let byte = self.bytes[usize::from(self.first)];
        self.first += 1;
        if usize::from(self.first) == N {
            self.first = 0;
        }
        self.len -= 1;
        Some(byte)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_order_across_wrap_around() {
        let mut queue = Queue::<3>::new();
        for i in 0..200 {
            queue.push(i);
            queue.push(i + 1);
            assert_eq!(queue.pop(), Some(i));
            assert_eq!(queue.pop(), Some(i + 1));
            assert_eq!(queue.pop(), None);
        }
    }

    #[test]
    fn drops_new_bytes_when_full() {
        let mut queue = Queue::<255>::new();
        for i in 0..=255 {
            assert_eq!(queue.is_full(), i == 255);
            queue.push(i);
        }

        for i in 0..255 {
            assert_eq!(queue.pop(), Some(i));
        }
        assert!(queue.is_empty());
    }

    #[test]
    fn empty_queue_returns_nothing() {
        let mut queue = Queue::<3>::new();
        assert!(queue.is_empty());
        assert!(!queue.is_full());
        assert_eq!(queue.pop(), None);
        assert_eq!(queue.pop(), None);

        // Reading an empty queue must not disturb it.
        queue.push(7);
        assert_eq!(queue.pop(), Some(7));
        assert_eq!(queue.pop(), None);
    }

    #[test]
    fn smallest_queue_holds_one_byte() {
        let mut queue = Queue::<1>::new();
        for byte in 0..=255 {
            assert!(queue.is_empty() && !queue.is_full());
            queue.push(byte);
            assert!(queue.is_full() && !queue.is_empty());
            queue.push(!byte); // Dropped.
            assert_eq!(queue.pop(), Some(byte));
            assert_eq!(queue.pop(), None);
        }
    }

    #[test]
    fn zero_is_a_normal_byte() {
        let mut queue = Queue::<3>::new();
        queue.push(0);
        assert!(!queue.is_empty());
        queue.push(255);
        queue.push(0);
        assert!(queue.is_full());

        assert_eq!(queue.pop(), Some(0));
        assert_eq!(queue.pop(), Some(255));
        assert_eq!(queue.pop(), Some(0));
        assert_eq!(queue.pop(), None);
    }

    #[test]
    fn full_queue_accepts_a_byte_after_a_pop() {
        let mut queue = Queue::<3>::new();
        for byte in [1, 2, 3, 4] {
            queue.push(byte); // 4 is dropped.
        }
        assert_eq!(queue.pop(), Some(1));
        assert!(!queue.is_full());

        queue.push(5);
        assert!(queue.is_full());
        assert_eq!(queue.pop(), Some(2));
        assert_eq!(queue.pop(), Some(3));
        assert_eq!(queue.pop(), Some(5));
        assert_eq!(queue.pop(), None);
    }

    /// Compare with the queue of the standard library, for every start
    /// position and every number of bytes, including too many.
    fn compare_with_std<const N: usize>() {
        for start in 0..N {
            for count in 0..=N + 1 {
                let mut queue = Queue::<N>::new();
                for _ in 0..start {
                    queue.push(0xAA);
                    queue.pop();
                }

                let mut expected = std::collections::VecDeque::new();
                for i in 0..count {
                    queue.push(i as u8);
                    if expected.len() < N {
                        expected.push_back(i as u8);
                    }
                    assert_eq!(queue.is_full(), expected.len() == N);
                }
                while let Some(byte) = expected.pop_front() {
                    assert_eq!(
                        queue.pop(),
                        Some(byte),
                        "N {N}, start {start}, count {count}"
                    );
                }
                assert!(queue.is_empty());
                assert_eq!(queue.pop(), None);
            }
        }
    }

    #[test]
    fn behaves_like_the_standard_queue() {
        compare_with_std::<1>();
        compare_with_std::<2>();
        compare_with_std::<3>();
        compare_with_std::<64>();
        // Position and length together do not fit in 8 bits.
        compare_with_std::<200>();
        compare_with_std::<255>();
    }
}
