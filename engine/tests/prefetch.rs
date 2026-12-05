use assembly_engine::memory::{Memory, MEMORY_SIZE};
use assembly_engine::prefetch::{PrefetchQueue, QUEUE_CAPACITY};

#[test]
fn fetches_aligned_words_and_enforces_six_byte_limit() {
    let mut memory = Memory::new();
    for i in 0..10 {
        memory.write_byte(0, i, i as u8);
    }
    let mut queue = PrefetchQueue::new(0, 0);
    assert!(queue.fetch(&memory));
    assert_eq!(queue.last_fetch.as_ref().unwrap().bytes, [0, 1]);
    assert!(queue.fetch(&memory));
    assert!(queue.fetch(&memory));
    assert_eq!(queue.entries.len(), QUEUE_CAPACITY);
    assert!(!queue.fetch(&memory));
    assert_eq!(queue.consume().unwrap().byte, 0);
    assert!(!queue.fetch(&memory));
    assert_eq!(queue.consume().unwrap().byte, 1);
    assert!(queue.fetch(&memory));
    assert_eq!(queue.entries.len(), QUEUE_CAPACITY);
}

#[test]
fn odd_fetch_wait_flush_and_address_wrap() {
    let mut memory = Memory::new();
    memory.write_byte(0xffff, 0x000f, 0xaa);
    memory.write_byte(0xffff, 0x0010, 0xbb);
    let mut queue = PrefetchQueue::new(0xffff, 0x000f);
    assert!(queue.consume().is_none());
    assert_eq!(queue.empty_wait_count, 1);
    assert!(queue.fetch(&memory));
    assert_eq!(queue.entries[0].physical_address, (MEMORY_SIZE - 1) as u32);
    assert_eq!(queue.entries[0].byte, 0xaa);
    assert_eq!(queue.last_fetch.as_ref().unwrap().bytes.len(), 1);
    assert!(queue.fetch(&memory));
    assert_eq!(queue.entries[1].physical_address, 0);
    assert_eq!(queue.entries[1].byte, 0xbb);
    queue.flush(0, 0x1234);
    assert!(queue.entries.is_empty());
    assert_eq!(queue.next_fetch_offset, 0x1234);
    assert_eq!(queue.last_flush.unwrap().discarded, 3);
}
