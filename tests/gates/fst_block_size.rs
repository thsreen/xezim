//! Size and readability of an FST written in many blocks.
//!
//! Every value-change block repeats the value of every signal at its start. A
//! block was written every 2 seconds, however little had changed, and those
//! values were not compressed, so a quiet design made a file of mostly
//! repeated values. Between two blocks the dump also needs some padding at
//! times: it was a block of type 255, which readers take for the end of the
//! data, so a wave stopped there with no error.

use std::io::BufReader;
use std::path::Path;

use fst_reader::{FstFilter, FstReader, FstSignalValue};

const REGS: usize = 3000;

/// A quiet design that takes about `naps` * 20 ms of wall time.
fn source(naps: usize) -> String {
    format!(
        "`timescale 1ns/1ns
module top; reg clk = 0; reg [31:0] n = 0;
  for (genvar i = 0; i < {REGS}; i++) begin : g reg [31:0] q = i * 32'h9E3779B1; end
  always #5 clk = ~clk; always @(posedge clk) n <= n + 1;
  always @(posedge clk) if (n % 10 == 0) $system(\"sleep 0.02\");
  initial #{} $finish;
endmodule\n",
        naps * 100
    )
}

struct Block {
    kind: u8,
    len: u64,
    /// Bytes of the start values, as they are and as stored.
    frame: Option<(u64, u64)>,
}

fn varint(bytes: &[u8]) -> (u64, usize) {
    let mut v = 0;
    for (i, b) in bytes.iter().enumerate() {
        v |= u64::from(b & 0x7f) << (7 * i);
        if b & 0x80 == 0 {
            return (v, i + 1);
        }
    }
    panic!("varint does not end");
}

fn blocks(path: &Path) -> Vec<Block> {
    let b = std::fs::read(path).unwrap();
    let mut found = Vec::new();
    let mut at = 0;
    while at + 9 <= b.len() {
        let kind = b[at];
        let len = u64::from_be_bytes(b[at + 1..at + 9].try_into().unwrap());
        assert!(
            len >= 8,
            "block {} of type {kind} has length {len}",
            found.len()
        );
        // Start time, end time, memory, then the start values' sizes.
        let frame = matches!(kind, 1 | 5 | 8).then(|| {
            let (raw, used) = varint(&b[at + 33..]);
            (raw, varint(&b[at + 33 + used..]).0)
        });
        found.push(Block { kind, len, frame });
        at += 1 + len as usize;
    }
    assert_eq!(at, b.len());
    found
}

/// Run the design and return the dump's blocks, after checking that a reader
/// gets every change of `n`.
fn dump(name: &str, naps: usize, flush: Option<&str>) -> Vec<Block> {
    let dir = std::env::temp_dir().join(format!("xezim_{name}_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("t.sv"), source(naps)).unwrap();
    let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_xezim"));
    cmd.current_dir(&dir)
        .args(["--no-cache", "-s", "top", "--fst", "t.fst", "t.sv"])
        .env_remove("XEZIM_FST_FLUSH_SECS");
    if let Some(secs) = flush {
        cmd.env("XEZIM_FST_FLUSH_SECS", secs);
    }
    let out = cmd.output().unwrap();
    assert!(out.status.success(), "{out:?}");

    let file = std::fs::File::open(dir.join("t.fst")).unwrap();
    let mut r = FstReader::open_and_read_time_table(BufReader::new(file)).unwrap();
    let mut n = None;
    let mut regs = std::collections::HashSet::new();
    r.read_hierarchy(|e| {
        if let fst_reader::FstHierarchyEntry::Var { name, handle, .. } = e {
            if name.starts_with('n') {
                n = Some(handle);
            } else if name.starts_with('q') {
                regs.insert(handle.get_index());
            }
        }
    })
    .unwrap();
    let n = n.expect("n");
    let (mut counts, mut values) = (Vec::new(), std::collections::HashMap::new());
    r.read_signals(&FstFilter::all(), |_, h, v| {
        if let FstSignalValue::String(bits) = v {
            let value = u64::from_str_radix(std::str::from_utf8(bits).unwrap(), 2).ok();
            if h == n {
                counts.extend(value);
            } else if regs.contains(&h.get_index()) {
                values.insert(h.get_index(), value);
            }
        }
        Ok::<(), ()>(())
    })
    .unwrap();
    counts.dedup();
    assert_eq!(
        counts,
        (0..=naps as u64 * 10).collect::<Vec<_>>(),
        "changes of n are missing"
    );
    let mut values: Vec<_> = values.into_values().collect();
    let mut expected: Vec<_> = (0..REGS as u32)
        .map(|i| Some(u64::from(i.wrapping_mul(0x9E37_79B1))))
        .collect();
    values.sort_unstable();
    expected.sort_unstable();
    assert!(values == expected, "register values are wrong");
    let found = blocks(&dir.join("t.fst"));
    std::fs::remove_dir_all(&dir).ok();
    found
}

#[test]
fn a_file_of_many_blocks_reads_to_its_end() {
    let found = dump("fst_many_blocks", 100, Some("0.05"));
    let data: Vec<_> = found.iter().filter_map(|b| b.frame).collect();
    assert!(data.len() >= 10, "only {} blocks", data.len());
    assert!(
        found.iter().all(|b| b.kind != 255),
        "a block of type 255 ends the data"
    );
    for (raw, stored) in data {
        assert!(raw >= REGS as u64 * 32, "{raw}");
        assert!(
            stored * 3 < raw,
            "start values stored in {stored} of {raw} bytes"
        );
    }
}

/// By default the changes have to be worth another copy of every value.
#[test]
fn a_quiet_design_is_not_written_every_two_seconds() {
    let found = dump("fst_quiet", 250, None);
    let data = found.iter().filter(|b| b.frame.is_some()).count();
    assert!(data <= 3, "{data} blocks");
    let size: u64 = found.iter().map(|b| b.len + 1).sum();
    assert!(size < 200_000, "{size} bytes");
}
