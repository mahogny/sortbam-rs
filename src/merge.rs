use std::{
    cmp::Reverse,
    collections::BinaryHeap,
    path::Path,
};

use rust_htslib::bam::{self, record::Record, Header, Read};
use rust_htslib::tpool::ThreadPool as HtsThreadPool;

use crate::{chunk::SortKey, error::BamSortError};

// ─── HeapEntry ────────────────────────────────────────────────────────────────

struct HeapEntry {
    key: SortKey,
    chunk_idx: usize,
    record: Record,
}

// Manual Ord so BinaryHeap (max-heap) wrapped in Reverse becomes a min-heap.
impl PartialEq for HeapEntry {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key && self.chunk_idx == other.chunk_idx
    }
}
impl Eq for HeapEntry {}
impl PartialOrd for HeapEntry {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for HeapEntry {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.key
            .cmp(&other.key)
            .then_with(|| self.chunk_idx.cmp(&other.chunk_idx))
    }
}

// ─── ChunkReader ─────────────────────────────────────────────────────────────

struct ChunkReader {
    reader: bam::Reader,
}

impl ChunkReader {
    fn new(path: &Path, hts_pool: &HtsThreadPool) -> Result<Self, BamSortError> {
        let mut reader = bam::Reader::from_path(path)?;
        reader.set_thread_pool(hts_pool)?;
        Ok(ChunkReader { reader })
    }

    /// Read the next record. Returns `None` on EOF, propagates other errors.
    fn next_record(&mut self) -> Result<Option<Record>, BamSortError> {
        let mut record = Record::new();
        match self.reader.read(&mut record) {
            Some(Ok(())) => Ok(Some(record)),
            Some(Err(e)) => Err(e.into()),
            None => Ok(None),
        }
    }
}

// ─── merge_chunks ─────────────────────────────────────────────────────────────

/// K-way merge of sorted chunk files into `output`.
pub fn merge_chunks(
    chunk_paths: &[&Path],
    output: &Path,
    header: &Header,
    hts_pool: &HtsThreadPool,
) -> Result<(), BamSortError> {
    // Open all readers.
    let mut readers: Vec<ChunkReader> = chunk_paths
        .iter()
        .map(|p| ChunkReader::new(p, hts_pool))
        .collect::<Result<_, _>>()?;

    let mut writer = bam::Writer::from_path(output, header, bam::Format::Bam)?;
    writer.set_thread_pool(hts_pool)?;

    // Seed the heap.
    let mut heap: BinaryHeap<Reverse<HeapEntry>> = BinaryHeap::new();
    for (idx, reader) in readers.iter_mut().enumerate() {
        if let Some(record) = reader.next_record()? {
            let key = SortKey::from_record(&record);
            heap.push(Reverse(HeapEntry {
                key,
                chunk_idx: idx,
                record,
            }));
        }
    }

    // Drain.
    while let Some(Reverse(entry)) = heap.pop() {
        writer.write(&entry.record)?;
        if let Some(record) = readers[entry.chunk_idx].next_record()? {
            let key = SortKey::from_record(&record);
            heap.push(Reverse(HeapEntry {
                key,
                chunk_idx: entry.chunk_idx,
                record,
            }));
        }
    }

    Ok(())
}
