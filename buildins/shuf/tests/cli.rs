cli_testing::readme_example!(0, "red\nred\nred\n");

use cli_testing::{TestContext, cli_test};

#[cli_test]
fn every_operand_occurs_exactly_once(cx: &TestContext) {
    let output = cx.cmd().args(["-e", "z", "a", "a", "b"]).assert().success();
    let mut records: Vec<_> = output
        .get_output()
        .stdout
        .split_inclusive(|&byte| byte == b'\n')
        .collect();
    records.sort_unstable();
    assert_eq!(records, [b"a\n", b"a\n", b"b\n", b"z\n"]);
}

#[cli_test]
fn range_samples_are_unique_and_inside_the_requested_interval(cx: &TestContext) {
    let output = cx
        .cmd()
        .args(["-n", "32", "-i", "18000000000-19000000000"])
        .assert()
        .success();
    let text = String::from_utf8_lossy(&output.get_output().stdout);
    assert_eq!(text.lines().count(), 32);
    let values = text
        .lines()
        .filter_map(|line| line.parse::<u64>().ok())
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(values.len(), 32);
    assert!(
        values
            .iter()
            .all(|value| (18_000_000_000..=19_000_000_000).contains(value))
    );
}
