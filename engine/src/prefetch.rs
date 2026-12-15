//! Event-driven 8086 six-byte instruction prefetch FIFO.
//!
//! This models fetch/consume/flush events, not clock cycles or bus T-states.
use crate::memory::Memory;
use std::collections::VecDeque;

pub const QUEUE_CAPACITY: usize = 6;
pub const EVENT_HISTORY_LIMIT: usize = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueueEntry {
    pub cs: u16,
    pub ip: u16,
    pub physical_address: u32,
    pub byte: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchEvent {
    pub cs: u16,
    pub offset: u16,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlushEvent {
    pub cs: u16,
    pub target: u16,
    pub discarded: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PipelineEvent {
    Fetch(FetchEvent),
    Consume(QueueEntry),
    Flush(FlushEvent),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrefetchQueue {
    pub fetch_segment: u16,
    pub next_fetch_offset: u16,
    pub entries: VecDeque<QueueEntry>,
    pub fetch_count: u64,
    pub fetched_bytes: u64,
    pub consumed_bytes: u64,
    pub flush_count: u64,
    pub empty_wait_count: u64,
    pub last_fetch: Option<FetchEvent>,
    pub last_flush: Option<FlushEvent>,
    pub last_consumed: Option<QueueEntry>,
    pub events: VecDeque<PipelineEvent>,
}

impl PrefetchQueue {
    pub fn new(cs: u16, ip: u16) -> Self {
        Self {
            fetch_segment: cs,
            next_fetch_offset: ip,
            entries: VecDeque::with_capacity(QUEUE_CAPACITY),
            fetch_count: 0,
            fetched_bytes: 0,
            consumed_bytes: 0,
            flush_count: 0,
            empty_wait_count: 0,
            last_fetch: None,
            last_flush: None,
            last_consumed: None,
            events: VecDeque::with_capacity(EVENT_HISTORY_LIMIT),
        }
    }

    fn record_event(&mut self, event: PipelineEvent) {
        if self.events.len() == EVENT_HISTORY_LIMIT {
            self.events.pop_front();
        }
        self.events.push_back(event);
    }

    /// Perform at most one BIU fetch. Only fetch when two slots are free; an
    /// odd starting offset fetches one byte before subsequent aligned words.
    pub fn fetch(&mut self, memory: &Memory) -> bool {
        if self.entries.len() > QUEUE_CAPACITY - 2 {
            return false;
        }
        let offset = self.next_fetch_offset;
        let count = if Memory::physical(self.fetch_segment, offset) & 1 == 1 {
            1
        } else {
            2
        };
        let mut bytes = Vec::with_capacity(count);
        for _ in 0..count {
            let ip = self.next_fetch_offset;
            let physical_address = Memory::physical(self.fetch_segment, ip);
            let byte = memory.read_physical_byte(physical_address);
            self.entries.push_back(QueueEntry {
                cs: self.fetch_segment,
                ip,
                physical_address,
                byte,
            });
            bytes.push(byte);
            self.next_fetch_offset = ip.wrapping_add(1);
        }
        self.fetch_count = self.fetch_count.saturating_add(1);
        self.fetched_bytes = self.fetched_bytes.saturating_add(count as u64);
        let event = FetchEvent {
            cs: self.fetch_segment,
            offset,
            bytes,
        };
        self.last_fetch = Some(event.clone());
        self.record_event(PipelineEvent::Fetch(event));
        true
    }
    pub fn consume(&mut self) -> Option<QueueEntry> {
        match self.entries.pop_front() {
            Some(entry) => {
                self.consumed_bytes = self.consumed_bytes.saturating_add(1);
                self.last_consumed = Some(entry);
                self.record_event(PipelineEvent::Consume(entry));
                Some(entry)
            }
            None => {
                self.empty_wait_count = self.empty_wait_count.saturating_add(1);
                None
            }
        }
    }
    pub fn flush(&mut self, cs: u16, target: u16) {
        let discarded = self.entries.len();
        self.entries.clear();
        self.fetch_segment = cs;
        self.next_fetch_offset = target;
        self.flush_count = self.flush_count.saturating_add(1);
        let event = FlushEvent {
            cs,
            target,
            discarded,
        };
        self.last_flush = Some(event.clone());
        self.record_event(PipelineEvent::Flush(event));
    }
}
