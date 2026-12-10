use cli_testing::{TestContext, cli_test};
use std::fs;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[cli_test]
fn readme_example(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    dir.copy_input("leaf.pc", "buildins/pkg-config/tests/inputs/leaf.pc")?;
    dir.readme_cmd()?
        .assert()
        .success()
        .stdout("1.12.3\n")
        .stderr("");
    Ok(())
}

#[cli_test]
fn resolves_versioned_dependencies_flags_and_private_libraries(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    for name in ["garden.pc", "leaf.pc"] {
        dir.copy_input(name, name)?;
    }
    for (flags, expected) in [
        (
            vec!["--cflags", "--libs"],
            "-I/opt/garden/include -I/opt/leaf/include -DSHARED -L/opt/garden/lib -lgarden -L/opt/leaf/lib -lleaf\n",
        ),
        (
            vec!["--libs", "--static"],
            "-L/opt/garden/lib -lgarden -lpthread -L/opt/leaf/lib -lleaf -lm\n",
        ),
        (vec!["--modversion"], "2.4\n"),
    ] {
        cx.cmd()
            .env("PKG_CONFIG_PATH", dir.path())
            .env("PKG_CONFIG_LIBDIR", "")
            .args(flags)
            .arg("garden >= 2")
            .assert()
            .success()
            .stdout(expected)
            .stderr("");
    }
    fs::remove_file(dir.path().join("leaf.pc"))?;
    cx.cmd()
        .env("PKG_CONFIG_PATH", dir.path())
        .env("PKG_CONFIG_LIBDIR", "")
        .args(["--exists", "garden"])
        .assert()
        .code(1)
        .stdout("")
        .stderr("");
    Ok(())
}

#[cli_test]
fn selects_search_directory_and_checks_numeric_versions(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    dir.copy_input("leaf.pc", "library/leaf.pc")?;
    let root = dir.path().join("library");
    cx.cmd()
        .env("PKG_CONFIG_LIBDIR", &root)
        .env("PKG_CONFIG_PATH", "")
        .args(["--exists", "leaf > 1.8"])
        .assert()
        .success()
        .stdout("")
        .stderr("");
    cx.cmd()
        .env("PKG_CONFIG_LIBDIR", &root)
        .env("PKG_CONFIG_PATH", "")
        .args(["--exact-version=1.8", "leaf"])
        .assert()
        .code(1)
        .stdout("")
        .stderr("");
    cx.cmd()
        .env("PKG_CONFIG_LIBDIR", &root)
        .env("PKG_CONFIG_PATH", "")
        .args(["--variable=pcfiledir", "leaf"])
        .assert()
        .success()
        .stdout(format!("{}\n", root.display()));
    Ok(())
}

#[cli_test]
fn keeps_repeated_switches_with_separate_operands(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    fs::write(
        dir.path().join("headers.pc"),
        "Name: headers\nDescription: headers\nVersion: 1\nCflags: -include one.h -include two.h\n",
    )?;
    dir.cmd()
        .args(["--cflags", "./headers.pc"])
        .assert()
        .code(0)
        .stdout("-include one.h -include two.h\n")
        .stderr("");
    Ok(())
}
