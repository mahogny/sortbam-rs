use std::path::PathBuf;

/// Configuration for the BAM sorter.
pub struct SortConfig {
    /// Maximum RAM to use for in-memory sort buffers (bytes).
    pub max_ram_bytes: usize,
    /// Directory where temporary chunk files will be written.
    pub temp_dir: PathBuf,
    /// Number of threads for both rayon (CPU) and htslib (BGZF I/O) pools.
    pub threads: usize,
}
