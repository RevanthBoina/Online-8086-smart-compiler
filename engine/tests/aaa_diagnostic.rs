#[test]
fn debug_existing_execution_regressions() {
    for target in ["abi", "execution", "phase5", "machine_execution"] {
        let result = std::process::Command::new("cargo")
            .args(["test", "--test", target, "--", "--nocapture"])
            .env("CARGO_TERM_COLOR", "never")
            .output()
            .unwrap();
        let combined = format!(
            "{}\n{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
        let mut relevant = String::new();
        for line in combined.lines() {
            if line.contains("FAILED")
                || line.contains("panicked")
                || line.contains("assertion")
                || line.contains("left:")
                || line.contains("right:")
                || line.contains("error[")
                || line.contains("error:")
            {
                relevant.push_str(line);
                relevant.push('\n');
            }
        }
        println!(
            "::error title={target}::{}",
            relevant.replace('%', "%25").replace('\n', "%0A")
        );
    }
    panic!("temporary diagnostic");
}
