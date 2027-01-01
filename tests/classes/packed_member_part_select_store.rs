//! IEEE 1800-2023 §7.4.1, §11.5.1: `obj.m[k +: 3] = v` on a packed array
//! member stored three bits, not three elements, and a part-select partly
//! below element 0 of a member or a task local took the wrong bits of `v`.

use std::path::Path;
use std::process::Command;

#[test]
fn a_part_select_stores_whole_elements_in_a_class_member() {
    let test_file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/classes/packed_member_part_select_store.sv");
    let output = Command::new(env!("CARGO_BIN_EXE_xezim"))
        .arg("--simulate")
        .arg("-s")
        .arg("tb")
        .arg("--no-cache")
        .arg(test_file.to_str().unwrap())
        .output()
        .expect("Failed to execute xezim");
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!combined.contains("CHECK_FAIL"), "{combined}");
    assert!(combined.contains("TEST_PASS"), "no TEST_PASS:\n{combined}");
}
