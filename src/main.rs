use bam_sort::{sort_bam, SortConfig};
use clap::Parser;
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "bam-sort", version, about = "Sort a BAM file by coordinate")]
struct Cli {
    input: PathBuf,
    output: PathBuf,
    #[arg(short = '@', long, default_value_t = default_threads())]
    threads: usize,
    #[arg(short = 'm', long, default_value = "512M")]
    max_ram: String,
    #[arg(short = 'T', long)]
    temp_dir: Option<PathBuf>,
}

fn default_threads() -> usize {
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1)
}

/// Parse human-friendly sizes: 512M, 2G, 1024K, or plain bytes.
fn parse_size(s: &str) -> Result<usize, String> {
    let s = s.trim();
    let (num, mult) = match s.chars().last() {
        Some('K' | 'k') => (&s[..s.len()-1], 1024usize),
        Some('M' | 'm') => (&s[..s.len()-1], 1024*1024),
        Some('G' | 'g') => (&s[..s.len()-1], 1024*1024*1024),
        _ => (s, 1),
    };
    num.parse::<usize>()
        .map(|n| n * mult)
        .map_err(|_| format!("invalid size: {s}"))
}

fn main() {
    let cli = Cli::parse();
    let max_ram_bytes = match parse_size(&cli.max_ram) {
        Ok(n) => n,
        Err(e) => { eprintln!("error: {e}"); std::process::exit(1); }
    };
    let temp_dir = cli.temp_dir.unwrap_or_else(std::env::temp_dir);
    let config = SortConfig { max_ram_bytes, temp_dir, threads: cli.threads };
    if let Err(e) = sort_bam(&cli.input, &cli.output, config) {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}
