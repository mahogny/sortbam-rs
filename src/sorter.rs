use std::path::Path;

use rust_htslib::bam::{self, record::Record, Header, Read};
use rust_htslib::tpool::ThreadPool as HtsThreadPool;
use tempfile::NamedTempFile;

use crate::{
    chunk::{flush_chunk, ChunkBuffer},
    config::SortConfig,
    error::BamSortError,
    merge::merge_chunks,
};

pub fn sort_bam(input: &Path, output: &Path, config: SortConfig) -> Result<(), BamSortError> {
    // ── validate temp_dir ──────────────────────────────────────────────────────
    if !config.temp_dir.is_dir() {
        return Err(BamSortError::TempDirMissing(
            config.temp_dir.display().to_string(),
        ));
    }

    // ── build thread pools ────────────────────────────────────────────────────
    let rayon_pool = rayon::ThreadPoolBuilder::new()
        .num_threads(config.threads)
        .build()
        .map_err(|e| BamSortError::ThreadPool(e.to_string()))?;

    let hts_pool = HtsThreadPool::new(config.threads as u32)?;

    // ── open input ────────────────────────────────────────────────────────────
    let mut reader = bam::Reader::from_path(input)?;
    reader.set_thread_pool(&hts_pool)?;

    let raw_header = reader.header().clone();
    let header = Header::from_template(&raw_header);

    // ── Phase 1: chunk-sort ───────────────────────────────────────────────────
    let mut buf = ChunkBuffer::new(config.max_ram_bytes);
    let mut temp_files: Vec<NamedTempFile> = Vec::new();

    let mut pending: Option<Record> = None;

    loop {
        // Use a pending record if we had one that didn't fit in the last buffer.
        let record = if let Some(r) = pending.take() {
            r
        } else {
            let mut r = Record::new();
            match reader.read(&mut r) {
                Some(Ok(())) => r,
                Some(Err(e)) => return Err(e.into()),
                None => break,
            }
        };

        if !buf.push(record.clone()) {
            // Buffer full — flush it, then retry with this record.
            let tmp = flush_chunk(&mut buf, &header, &config.temp_dir, &rayon_pool, &hts_pool)?;
            temp_files.push(tmp);
            // buf is now empty; push must succeed.
            buf.push(record);
        }
    }

    // Flush the final (possibly only) chunk.
    if !buf.is_empty() {
        let tmp = flush_chunk(&mut buf, &header, &config.temp_dir, &rayon_pool, &hts_pool)?;
        temp_files.push(tmp);
    }

    // ── Phase 2: k-way merge ──────────────────────────────────────────────────
    let paths: Vec<&Path> = temp_files.iter().map(|f| f.path()).collect();
    merge_chunks(&paths, output, &header, &hts_pool)?;

    // temp_files drop here → NamedTempFiles delete their backing files.
    Ok(())
}
