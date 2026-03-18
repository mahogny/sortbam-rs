# bam-sort

A Rust library and CLI for sorting BAM files by coordinate, using a parallel
external-sort approach (chunk-sort + k-way merge) backed by
[rust-htslib](https://github.com/rust-bio/rust-htslib).

## How it works

1. **Chunk-sort** — reads the input BAM into RAM-bounded buffers, sorts each
   buffer in parallel with rayon, and writes sorted temporary chunk files.
2. **k-way merge** — merges all chunk files into the final output using a
   min-heap, streaming records without loading the full file into memory.

BGZF compression for both I/O stages is parallelised via an htslib thread pool.

---

## CLI

### Install

```sh
git clone <repo>
cd bam-sort
cargo build --release
# binary is at target/release/bam-sort
```

Requires: Rust 1.70+, htslib (system library).

### Usage

```
bam-sort [OPTIONS] <INPUT> <OUTPUT>

Arguments:
  <INPUT>   Input BAM file
  <OUTPUT>  Output BAM file (sorted by coordinate)

Options:
  -@, --threads <N>       Number of threads [default: available CPUs]
  -m, --max-ram <SIZE>    Max RAM for sort buffers, e.g. 512M, 2G [default: 512M]
  -T, --temp-dir <DIR>    Temp directory for chunk files [default: system temp]
  -h, --help              Print help
  -V, --version           Print version
```

Short flags match `samtools sort` conventions.

### Examples

```sh
# Basic sort
bam-sort input.bam sorted.bam

# Use 8 threads and 2 GB RAM buffer
bam-sort -@ 8 -m 2G input.bam sorted.bam

# Custom temp directory
bam-sort -@ 4 -m 1G -T /scratch/tmp input.bam sorted.bam
```

---

## Library

Add to `Cargo.toml`:

```toml
[dependencies]
bam-sort = { path = "path/to/bam-sort" }
```

### API

```rust
use bam_sort::{sort_bam, SortConfig};
use std::path::PathBuf;

sort_bam(
    "input.bam".as_ref(),
    "sorted.bam".as_ref(),
    SortConfig {
        max_ram_bytes: 512 * 1024 * 1024,   // 512 MB
        temp_dir: std::env::temp_dir(),
        threads: 4,
    },
)?;
```

#### `SortConfig`

| Field | Type | Description |
|-------|------|-------------|
| `max_ram_bytes` | `usize` | RAM budget for in-memory sort buffers |
| `temp_dir` | `PathBuf` | Directory for temporary chunk files (must exist) |
| `threads` | `usize` | Thread count for rayon (CPU) and htslib (BGZF I/O) |

#### Errors

`sort_bam` returns `Result<(), BamSortError>`:

| Variant | Cause |
|---------|-------|
| `Htslib(e)` | htslib read/write failure |
| `Io(e)` | Filesystem error |
| `TempDirMissing(path)` | `temp_dir` does not exist |
| `ThreadPool(msg)` | Failed to build rayon thread pool |

---

## Benchmarking

A benchmark script compares `bam-sort` against `samtools sort`:

```sh
./benchmark.sh input.bam          # all available CPUs
./benchmark.sh input.bam 8        # 8 threads
```

Both tools write to a temporary directory that is cleaned up automatically.
Wall-clock time (ms) and output file sizes are reported.

---

## Development

```sh
cargo test       # unit + integration tests
cargo build      # debug build
cargo build --release
```

Tests cover chunk buffer behaviour, the k-way merge, and an end-to-end sort of
500 randomly-positioned records with a small RAM budget to exercise multi-chunk
paths.


## Notes

Code generated using LLM. Limited amount of testing

--- Running bam-sort ---
bam-sort             1470625 ms

--- Running samtools sort ---
[bam_sort_core] merging from 180 files...
samtools sort        1145964 ms


so 28% slower than samtools. this library does more work than needed.
samtools made more 180 chunks while this tool made one big chunk.
performance difference may be different for a bigger input file. 22gb was tested, already sorted


