use assembly_engine::memory::{Memory, MEMORY_SIZE};
use assembly_engine::prefetch::{
    FetchEvent, FlushEvent, PipelineEvent, PrefetchQueue, QueueEntry, EVENT_HISTORY_LIMIT,
    QUEUE_CAPACITY,
};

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

#[test]
fn records_fetch_consume_and_flush_events_in_order() {
    let mut memory = Memory::new();
    for i in 0..8 {
        memory.write_byte(0, i, 0x10 + i as u8);
    }
    let mut queue = PrefetchQueue::new(0, 0);
    // Empty consume must not record an event.
    assert!(queue.consume().is_none());
    assert!(queue.events.is_empty());

    assert!(queue.fetch(&memory));
    assert!(queue.fetch(&memory));
    assert!(queue.fetch(&memory));
    // Rejected fetch when queue is full must not record an event.
    assert!(!queue.fetch(&memory));
    let entry = queue.consume().unwrap();
    queue.flush(0, 0x0040);

    let events: Vec<_> = queue.events.iter().cloned().collect();
    assert_eq!(
        events,
        vec![
            PipelineEvent::Fetch(FetchEvent {
                cs: 0,
                offset: 0,
                bytes: vec![0x10, 0x11],
            }),
            PipelineEvent::Fetch(FetchEvent {
                cs: 0,
                offset: 2,
                bytes: vec![0x12, 0x13],
            }),
            PipelineEvent::Fetch(FetchEvent {
                cs: 0,
                offset: 4,
                bytes: vec![0x14, 0x15],
            }),
            PipelineEvent::Consume(QueueEntry {
                cs: 0,
                ip: 0,
                physical_address: 0,
                byte: entry.byte,
            }),
            PipelineEvent::Flush(FlushEvent {
                cs: 0,
                target: 0x0040,
                discarded: 5,
            }),
        ]
    );
}

#[test]
fn event_history_is_bounded_to_latest_24_events() {
    let mut memory = Memory::new();
    for i in 0..64 {
        memory.write_byte(0, i, i as u8);
    }
    let mut queue = PrefetchQueue::new(0, 0);
    // Emit 31 fetch/consume events while keeping occupancy within capacity, then flush (32 total).
    assert!(queue.fetch(&memory));
    for _ in 0..10 {
        assert!(queue.fetch(&memory));
        assert!(queue.consume().is_some());
        assert!(queue.consume().is_some());
    }
    queue.flush(0, 0x0100);

    assert_eq!(queue.events.len(), EVENT_HISTORY_LIMIT);
    assert_eq!(EVENT_HISTORY_LIMIT, 24);
    // Oldest 8 events were dropped; the first retained event is event #9
    // (consume of byte 4 at offset 4).
    assert_eq!(
        queue.events.front(),
        Some(&PipelineEvent::Consume(QueueEntry {
            cs: 0,
            ip: 4,
            physical_address: 4,
            byte: 4,
        }))
    );
    assert_eq!(
        queue.events.back(),
        Some(&PipelineEvent::Flush(FlushEvent {
            cs: 0,
            target: 0x0100,
            discarded: 2,
        }))
    );
}
