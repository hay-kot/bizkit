//! Runs the compiled binary.

#[cfg(test)]
mod cli {
    use std::io::{BufRead as _, BufReader};
    use std::process::{Command as StdCommand, Stdio};

    use assert_cmd::Command;
    use predicates::str::contains;

    fn bin() -> Command {
        let mut cmd = Command::cargo_bin(env!("CARGO_PKG_NAME")).unwrap();
        cmd.env("CONFIG_FILE", "/dev/null");
        cmd
    }

    #[test]
    fn help_lists_commands() {
        bin()
            .arg("--help")
            .assert()
            .success()
            .stdout(contains("serve"))
            .stdout(contains("openapi"))
            .stdout(contains("healthcheck"));
    }

    #[test]
    fn version_prints_the_crate_version() {
        bin().arg("--version").assert().success().stdout(contains(env!("CARGO_PKG_VERSION")));
    }

    #[test]
    fn an_unknown_command_fails() {
        bin().arg("not-a-command").assert().failure();
    }

    #[test]
    fn openapi_prints_the_document() {
        let output = bin().arg("openapi").assert().success().get_output().stdout.clone();
        let spec: serde_json::Value = serde_json::from_slice(&output).unwrap();
        assert_eq!(spec["openapi"], "3.1.0", "an OpenAPI 3.1 document");
        assert!(spec["paths"]["/api/v1/meta"].is_object(), "meta.get is documented");
    }

    #[test]
    fn a_bad_config_file_fails_with_the_path_in_the_message() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.yaml");
        std::fs::write(&path, "not_a_setting: 1\n").unwrap();
        bin()
            .env("CONFIG_FILE", &path)
            .arg("healthcheck")
            .assert()
            .failure()
            .stderr(contains("config.yaml"));
    }

    #[test]
    fn healthcheck_fails_when_nothing_listens() {
        bin().args(["healthcheck", "--url", "http://127.0.0.1:1"]).assert().failure();
    }

    #[test]
    fn serve_answers_the_health_check_and_stops_on_sigterm() {
        let dir = tempfile::tempdir().unwrap();
        let mut child = StdCommand::new(assert_cmd::cargo::cargo_bin(env!("CARGO_PKG_NAME")))
            .env("CONFIG_FILE", "/dev/null")
            .env("NO_COLOR", "1")
            .arg("serve")
            .args(["--listen", "127.0.0.1:0", "--data-dir"])
            .arg(dir.path())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut first_line = String::new();
        BufReader::new(child.stdout.take().unwrap()).read_line(&mut first_line).unwrap();
        let url = first_line.trim().strip_prefix("listening on ").unwrap().to_owned();

        bin().args(["healthcheck", "--url", &url]).assert().success().stdout("ok\n");

        let killed =
            StdCommand::new("kill").args(["-TERM", &child.id().to_string()]).status().unwrap();
        assert!(killed.success(), "kill sent SIGTERM");
        let status = child.wait().unwrap();
        assert!(status.success(), "a clean exit after SIGTERM, got {status}");
    }
}
