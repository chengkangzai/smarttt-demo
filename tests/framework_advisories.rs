//! `bin/framework-advisories`, which the weekly security check runs.

use std::process::Command;

/// Runs the check on a lock file with these packages, and answers whether it passed and what it said.
fn check(name: &str, packages: &[(&str, &str)], range: &str) -> (bool, String) {
    let folder = std::env::temp_dir().join(format!("framework-advisories-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let lock: String = packages
        .iter()
        .map(|(name, version)| format!("[[package]]\nname = \"{name}\"\nversion = \"{version}\"\n\n"))
        .collect();
    let advisories = serde_json::json!([{
        "ghsa_id": "GHSA-test", "severity": "medium", "summary": "A leak", "withdrawn_at": null,
        "vulnerabilities": [
            { "package": { "ecosystem": "go", "name": "halogen" }, "vulnerable_version_range": ">= 0" },
            {
                "package": { "ecosystem": "rust", "name": "halogen" },
                "vulnerable_version_range": range, "patched_versions": "0.6.2",
            },
        ],
    }]);
    std::fs::write(folder.join("Cargo.lock"), lock).unwrap();
    std::fs::write(folder.join("advisories.json"), advisories.to_string()).unwrap();

    let output = Command::new("python3")
        .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/bin/framework-advisories"))
        .args([folder.join("Cargo.lock"), folder.join("advisories.json")])
        .output()
        .unwrap();
    std::fs::remove_dir_all(&folder).unwrap();
    assert!(output.stderr.is_empty(), "{}", String::from_utf8_lossy(&output.stderr));
    (output.status.success(), String::from_utf8(output.stdout).unwrap())
}

#[test]
fn an_installed_version_in_the_range_fails_the_check_and_is_named() {
    let (passed, said) = check("in", &[("halogen", "0.6.0")], ">= 0.3.0, < 0.6.2");

    assert!(!passed);
    assert_eq!(said, "halogen 0.6.0: A leak (medium, fixed in 0.6.2) GHSA-test\n");
}

#[test]
fn versions_outside_the_range_and_other_packages_pass() {
    for (name, packages) in [
        ("fixed", [("halogen", "0.6.2")]),
        ("newer", [("halogen", "0.10.0")]),
        ("older", [("halogen", "0.2.9")]),
        ("other", [("halogen-react", "0.6.0")]),
    ] {
        let (passed, said) = check(name, &packages, ">= 0.3.0, < 0.6.2");
        assert!(passed, "{name}: {said}");
    }
}

#[test]
fn a_pre_release_of_the_fix_and_a_range_it_cannot_read_fail_the_check() {
    assert!(!check("pre", &[("halogen", "0.6.2-beta.1")], "< 0.6.2").0);
    assert!(!check("unreadable", &[("halogen", "0.6.2")], "everything before the fix").0);
}
