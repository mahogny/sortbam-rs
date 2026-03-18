use thiserror::Error;

#[derive(Debug, Error)]
pub enum BamSortError {
    #[error("htslib error: {0}")]
    Htslib(#[from] rust_htslib::errors::Error),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("temp directory does not exist: {0}")]
    TempDirMissing(String),

    #[error("failed to build thread pool: {0}")]
    ThreadPool(String),
}
