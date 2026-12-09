use cli_testing::{TestContext, cli_test};

cli_testing::readme_example!(0, "2\n");

#[cli_test]
fn installed_count_ignores_openmp(cx: &TestContext) {
    let count = cx
        .cmd()
        .arg("--all")
        .env("OMP_NUM_THREADS", "1")
        .env("OMP_THREAD_LIMIT", "1")
        .assert()
        .code(0)
        .stderr("");
    let bytes = &count.get_output().stdout;
    assert!(
        std::str::from_utf8(bytes)
            .ok()
            .and_then(|v| v.trim().parse::<std::num::NonZeroUsize>().ok())
            .is_some()
    );
    cx.cmd()
        .arg("--all")
        .env("OMP_NUM_THREADS", "37")
        .env("OMP_THREAD_LIMIT", "37")
        .assert()
        .code(0)
        .stderr("")
        .stdout(bytes.clone());
}
