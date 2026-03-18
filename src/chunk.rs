use rayon::ThreadPool;
use rust_htslib::bam::{self, record::Record, Header};
use rust_htslib::tpool::ThreadPool as HtsThreadPool;
use tempfile::NamedTempFile;

use crate::error::BamSortError;

/// Sort key: (tid, pos). Unmapped reads (tid == -1) are mapped to i32::MAX
/// so they sort after all mapped reads, matching samtools behaviour.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct SortKey {
    pub tid: i32,
    pub pos: i32,
}

impl SortKey {
    pub fn from_record(record: &Record) -> Self {
        let raw_tid = record.tid();
        let tid = if raw_tid < 0 { i32::MAX } else { raw_tid };
        let pos = if raw_tid < 0 { 0 } else { record.pos() as i32 };
        SortKey { tid, pos }
    }
}

pub struct KeyedRecord {
    pub key: SortKey,
    pub record: Record,
}

/// Estimate heap bytes consumed by a BAM record.
pub fn estimate_record_bytes(record: &Record) -> usize {
    const OVERHEAD: usize = 320;
    OVERHEAD
        + record.seq_len()
        + (record.seq_len() + 1) / 2
        + record.cigar().len() * 4
        + record.qname().len()
}

pub struct ChunkBuffer {
    pub records: Vec<KeyedRecord>,
    current_bytes: usize,
    max_bytes: usize,
}

impl ChunkBuffer {
    pub fn new(max_ram_bytes: usize) -> Self {
        // 80 % safety factor
        let max_bytes = (max_ram_bytes as f64 * 0.80) as usize;
        ChunkBuffer {
            records: Vec::new(),
            current_bytes: 0,
            max_bytes,
        }
    }

    /// Try to push a record.
    /// Returns `true` if accepted, `false` if the buffer is full (record NOT added).
    /// Always accepts at least one record even when `max_bytes` is tiny.
    pub fn push(&mut self, record: Record) -> bool {
        let size = estimate_record_bytes(&record);
        // Accept if empty (must take at least one) or if within budget.
        if !self.records.is_empty() && self.current_bytes + size > self.max_bytes {
            return false;
        }
        let key = SortKey::from_record(&record);
        self.records.push(KeyedRecord { key, record });
        self.current_bytes += size;
        true
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// Drain the buffer and reset byte counter.
    pub fn drain(&mut self) -> Vec<KeyedRecord> {
        self.current_bytes = 0;
        std::mem::take(&mut self.records)
    }
}

/// Sort the records in `buf` using `rayon_pool`, then write them to a
/// `NamedTempFile` in `temp_dir` and return the file (keeps it alive).
pub fn flush_chunk(
    buf: &mut ChunkBuffer,
    header: &Header,
    temp_dir: &std::path::Path,
    rayon_pool: &ThreadPool,
    hts_pool: &HtsThreadPool,
) -> Result<NamedTempFile, BamSortError> {
    let mut records = buf.drain();

    rayon_pool.install(|| {
        records.par_sort_unstable_by_key(|kr| kr.key);
    });

    let tmp = tempfile::Builder::new()
        .suffix(".bam")
        .tempfile_in(temp_dir)?;

    let tmp_path = tmp.path().to_path_buf();
    {
        let mut writer = bam::Writer::from_path(&tmp_path, header, bam::Format::Bam)?;
        writer.set_thread_pool(hts_pool)?;
        for kr in &records {
            writer.write(&kr.record)?;
        }
    } // writer flushed & closed here

    Ok(tmp)
}

// ── need rayon par_sort in scope ──────────────────────────────────────────────
use rayon::prelude::*;
