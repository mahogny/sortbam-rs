mod chunk;
mod merge;
mod sorter;

pub mod config;
pub mod error;

pub use config::SortConfig;
pub use error::BamSortError;
pub use sorter::sort_bam;

#[cfg(test)]
mod tests {
    use super::*;
    use rust_htslib::bam::{self, record::Record, Header, Read};
    use std::path::PathBuf;
    use tempfile::TempDir;

    // ── helpers ───────────────────────────────────────────────────────────────

    /// Build a minimal BAM header with one reference sequence of length 1 Mb.
    fn make_header() -> Header {
        let mut h = Header::new();
        let mut rec = bam::header::HeaderRecord::new(b"SQ");
        rec.push_tag(b"SN", "chr1");
        rec.push_tag(b"LN", 1_000_000_i64);
        h.push_record(&rec);
        h
    }

    /// Create a BAM record placed at (tid=0, pos).
    fn make_record(pos: i64) -> Record {
        let mut r = Record::new();
        r.set(b"read", None, b"ACGT", b"IIII");
        r.set_tid(0);
        r.set_pos(pos);
        r
    }

    // ── ChunkBuffer unit test ─────────────────────────────────────────────────

    #[test]
    fn chunk_buffer_fills_and_flushes() {
        use crate::chunk::{ChunkBuffer, SortKey};

        // Very small limit → forces at least two flushes for a handful of records.
        let mut buf = ChunkBuffer::new(1); // 1 byte → effective ~0, but always accepts one
        let r = make_record(42);
        assert!(buf.push(r.clone()), "first push must always succeed");
        // Second push should fail (buffer now non-empty and over budget).
        assert!(!buf.push(r));

        // The drained key should match pos=42.
        let drained = buf.drain();
        assert_eq!(drained.len(), 1);
        assert_eq!(drained[0].key, SortKey { tid: 0, pos: 42 });
    }

    // ── merge_chunks unit test ────────────────────────────────────────────────

    #[test]
    fn merge_produces_sorted_output() {
        use crate::merge::merge_chunks;

        let tmp = TempDir::new().unwrap();
        let header = make_header();
        let hts_pool = rust_htslib::tpool::ThreadPool::new(2).unwrap();

        // Three pre-sorted chunks: [10, 30], [20, 40], [5, 50]
        let chunk_positions = vec![vec![10i64, 30], vec![20, 40], vec![5, 50]];
        let mut chunk_files: Vec<PathBuf> = Vec::new();

        for (i, positions) in chunk_positions.iter().enumerate() {
            let path = tmp.path().join(format!("chunk{i}.bam"));
            let mut w = bam::Writer::from_path(&path, &header, bam::Format::Bam).unwrap();
            w.set_thread_pool(&hts_pool).unwrap();
            for &pos in positions {
                w.write(&make_record(pos)).unwrap();
            }
            chunk_files.push(path);
        }

        let out_path = tmp.path().join("merged.bam");
        let paths: Vec<&std::path::Path> = chunk_files.iter().map(|p| p.as_path()).collect();
        merge_chunks(&paths, &out_path, &header, &hts_pool).unwrap();

        let mut reader = bam::Reader::from_path(&out_path).unwrap();
        let mut positions: Vec<i64> = Vec::new();
        let mut record = Record::new();
        while let Some(Ok(())) = reader.read(&mut record) {
            positions.push(record.pos());
        }

        assert_eq!(positions, vec![5, 10, 20, 30, 40, 50]);
    }

    // ── integration test ──────────────────────────────────────────────────────

    #[test]
    fn sort_bam_integration() {
        use rand::{rngs::SmallRng, Rng, SeedableRng};

        let tmp = TempDir::new().unwrap();
        let header = make_header();

        // Generate 500 records with random positions.
        let mut rng = SmallRng::seed_from_u64(42u64);
        let positions: Vec<i64> = (0..500).map(|_| rng.gen_range(0..1_000_000)).collect();

        let input_path = tmp.path().join("unsorted.bam");
        {
            let mut w = bam::Writer::from_path(&input_path, &header, bam::Format::Bam).unwrap();
            for &pos in &positions {
                w.write(&make_record(pos)).unwrap();
            }
        }

        let output_path = tmp.path().join("sorted.bam");
        sort_bam(
            &input_path,
            &output_path,
            SortConfig {
                max_ram_bytes: 64 * 1024, // 64 KB → forces multiple chunks
                temp_dir: tmp.path().to_path_buf(),
                threads: 2,
            },
        )
        .unwrap();

        // Verify sorted order.
        let mut reader = bam::Reader::from_path(&output_path).unwrap();
        let mut out_positions: Vec<i64> = Vec::new();
        let mut record = Record::new();
        while let Some(Ok(())) = reader.read(&mut record) {
            out_positions.push(record.pos());
        }

        assert_eq!(out_positions.len(), 500);
        let mut expected = positions.clone();
        expected.sort_unstable();
        assert_eq!(out_positions, expected);
    }
}
