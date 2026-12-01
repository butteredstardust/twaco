use super::*;
use std::io::Write as _;

const METADATA: &str = r#"<Entities>
    <ExtensionPackages>
        <ExtensionPackage name="Acme" packageVersion="1.0.0" vendor="v"/>
    </ExtensionPackages>
    <Widgets>
        <Widget name="gauge">
            <UIResources>
                <FileResource type="JS" file="gauge.ide.js" isDevelopment="true" isRuntime="false"/>
                <FileResource type="JS" file="gauge.runtime.js" isDevelopment="false" isRuntime="true"/>
            </UIResources>
        </Widget>
    </Widgets>
    <Things>
        <Thing name="Acme.Settings" thingTemplate="GenericThing"/>
    </Things>
</Entities>
"#;

/// A project with no build: metadata.xml, the widget's files, one entity and one jar.
fn plain() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for (path, text) in [
        ("metadata.xml", METADATA),
        ("ui/gauge/gauge.ide.js", "ide"),
        ("ui/gauge/gauge.runtime.js", "runtime"),
        ("ui/gauge/.gitkeep", ""),
        ("Entities/Things/Acme.Settings.xml", "<Entities/>"),
        ("lib/helper.jar", "jar"),
    ] {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn names(zip: &[u8]) -> Vec<String> {
    let archive = zip::ZipArchive::new(std::io::Cursor::new(zip)).unwrap();
    let mut names: Vec<String> = archive
        .file_names()
        .filter_map(|name| name.ok().map(std::borrow::Cow::into_owned))
        .collect();
    names.sort();
    names
}

#[test]
fn a_project_with_no_build_is_packed_as_the_import_expects() {
    let dir = plain();
    let built = build(dir.path(), "acme").unwrap();
    assert_eq!(built.build, ["packed by twaco"]);
    assert_eq!(built.zip, "acme/build/distributions/Acme.zip");
    assert_eq!(built.widgets, ["gauge"]);
    assert_eq!(built.entities, ["Thing Acme.Settings"]);
    assert!(built.problems.is_empty(), "{:?}", built.problems);
    let zip = std::fs::read(dir.path().join("build/distributions/Acme.zip")).unwrap();
    assert_eq!(
        names(&zip),
        [
            "Entities/Things/Acme.Settings.xml",
            "lib/common/helper.jar",
            "metadata.xml",
            "ui/gauge/gauge.ide.js",
            "ui/gauge/gauge.runtime.js"
        ]
    );
}

#[test]
fn java_sources_without_a_build_are_refused_rather_than_packed() {
    let dir = plain();
    let java = dir.path().join("src/main/java/acme/A.java");
    std::fs::create_dir_all(java.parent().unwrap()).unwrap();
    std::fs::write(java, "class A {}").unwrap();
    let error = build(dir.path(), "acme").unwrap_err();
    assert!(
        error.contains("Java sources but no Gradle or Ant build"),
        "{error}"
    );
}

#[test]
fn files_metadata_names_and_the_zip_lacks_are_problems() {
    let mut buffer = std::io::Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut buffer);
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("metadata.xml", options).unwrap();
        zip.write_all(
            METADATA
                .replace(
                    "</Things>",
                    "</Things><JarResources><FileResource type=\"JAR\" file=\"acme.jar\"/></JarResources>",
                )
                .as_bytes(),
        )
        .unwrap();
        zip.start_file("ui/gauge/gauge.ide.js", options).unwrap();
        zip.finish().unwrap();
    }
    let contents = contents(buffer.get_ref()).unwrap();
    assert_eq!(
        contents.problems,
        [
            "widget gauge names gauge.runtime.js, which is not at ui/gauge/gauge.runtime.js",
            "JarResources names acme.jar, which is not at lib/common/acme.jar"
        ]
    );
    assert_eq!(contents.declared, ["gauge", "Acme.Settings"]);
}

#[test]
fn node_refusing_md4_is_seen_however_much_output_follows() {
    let mut output = b"start ".to_vec();
    output.extend_from_slice(OPENSSL_REFUSED.as_bytes());
    output.extend(std::iter::repeat_n(b'x', 200 * 1024));
    let (text, refused) =
        tail_of(std::io::Cursor::new(output)).text(std::time::Duration::from_secs(5), &[]);
    assert!(refused);
    assert!(
        !text.contains(OPENSSL_REFUSED),
        "only the last 64 KiB are kept"
    );
    assert_eq!(text.len(), 64 * 1024);
}

#[test]
fn a_credential_in_build_output_is_hidden() {
    assert_eq!(
        masked("npm ERR! //registry.example/:_authToken=abc123"),
        "npm ERR! //registry.example/:_authToken=<hidden>"
    );
    assert_eq!(masked("password: hunter2"), "password:<hidden>");
    assert_eq!(masked("BUILD FAILED"), "BUILD FAILED");
    assert_eq!(
        masked("Authorization: Bearer abc.def"),
        "Authorization:<hidden>"
    );
    assert_eq!(
        masked("fetch https://bob:s3cret@registry.example/pkg failed"),
        "fetch https://<hidden>@registry.example/pkg failed"
    );
    assert_eq!(
        masked("see https://registry.example/pkg"),
        "see https://registry.example/pkg"
    );
}

#[test]
fn a_package_name_that_is_a_path_is_not_packed() {
    let dir = plain();
    let metadata = dir.path().join("metadata.xml");
    let text = std::fs::read_to_string(&metadata).unwrap();
    std::fs::write(&metadata, text.replace("name=\"Acme\"", "name=\"../../x\"")).unwrap();
    let error = build(dir.path(), "acme").unwrap_err();
    assert!(error.contains("cannot name a zip file"), "{error}");
}

#[test]
fn a_widget_project_takes_its_zip_from_zip_before_build() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(
        root.join("package.json"),
        r#"{"packageName": "Acme", "version": "1.0.0", "scripts": {"build": "x"}}"#,
    )
    .unwrap();
    let zip_with = |path: &Path| {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        zip.start_file("metadata.xml", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(METADATA.as_bytes()).unwrap();
        zip.finish().unwrap();
    };
    zip_with(&root.join("zip/Acme-prod-v1.0.0.zip"));
    zip_with(&root.join("build/distributions/Acme.zip"));
    let found = package_zip(root, "acme", "Acme", "1.0.0").unwrap();
    assert!(found.ends_with("zip/Acme-prod-v1.0.0.zip"), "{found:?}");
}

#[test]
fn a_widget_project_is_identified_by_its_package_json() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("package.json"),
        r#"{"packageName": "AcmeDial", "version": "2.0.0", "scripts": {"build": "node build.mjs"}}"#,
    )
    .unwrap();
    let identity = identity(dir.path()).unwrap();
    assert_eq!(identity.source, Source::PackageJson);
    assert_eq!(
        (identity.package.as_str(), identity.version.as_str()),
        ("AcmeDial", "2.0.0")
    );
    assert_eq!(identity.file(), "package.json");
}

#[cfg(unix)]
#[test]
fn a_build_that_outlives_its_deadline_is_killed() {
    let root = tempfile::tempdir().unwrap();
    let started = std::time::Instant::now();
    let error = run_with(
        root.path(),
        "sleep",
        &["30"],
        None,
        Duration::from_millis(200),
    )
    .unwrap_err();
    assert!(started.elapsed() < Duration::from_secs(10));
    assert!(error.contains("sleep 30 did not finish within"), "{error}");
    assert!(error.contains("build_timeout_seconds"), "{error}");
}

/// Sets a credential variable and removes it again when the test ends.
#[cfg(unix)]
struct Credential(&'static str);

#[cfg(unix)]
impl Credential {
    fn set(name: &'static str, value: &str) -> Self {
        std::env::set_var(name, value);
        Credential(name)
    }
}

#[cfg(unix)]
impl Drop for Credential {
    fn drop(&mut self) {
        std::env::remove_var(self.0);
    }
}

#[cfg(unix)]
#[test]
fn a_build_does_not_inherit_the_credential_environment() {
    let _credential = Credential::set("TWACO_EXT_BUILD_STRIP_PASSWORD", "strip-me-9f3a");
    let root = tempfile::tempdir().unwrap();
    let error = run_with(
        root.path(),
        "sh",
        &[
            "-c",
            "echo \"seen=[$TWACO_EXT_BUILD_STRIP_PASSWORD]\"; exit 1",
        ],
        None,
        Duration::from_secs(20),
    )
    .unwrap_err();
    // Redaction alone would print `seen=[<redacted>]`. An empty value proves the child never got it.
    assert!(error.contains("seen=[]"), "{error}");
}

#[cfg(unix)]
#[test]
fn a_failing_build_never_prints_a_credential_value() {
    let _credential = Credential::set("TWACO_EXT_BUILD_ECHO_PASSWORD", "echo-me-7c41");
    let root = tempfile::tempdir().unwrap();
    let error = run_with(
        root.path(),
        "sh",
        &["-c", "echo 'cannot sign with echo-me-7c41'; exit 1"],
        None,
        Duration::from_secs(20),
    )
    .unwrap_err();
    assert!(!error.contains("echo-me-7c41"), "{error}");
    assert!(error.contains("<redacted>"), "{error}");
}

#[cfg(unix)]
#[test]
fn a_password_that_contains_a_keyword_is_redacted_whole() {
    let _credential = Credential::set("TWACO_EXT_BUILD_KEYWORD_PASSWORD", "opaque-token:suffix");
    let root = tempfile::tempdir().unwrap();
    let error = run_with(
        root.path(),
        "sh",
        &["-c", "echo 'cannot sign with opaque-token:suffix'; exit 1"],
        None,
        Duration::from_secs(20),
    )
    .unwrap_err();
    assert!(!error.contains("opaque"), "{error}");
    assert!(!error.contains("suffix"), "{error}");
    assert!(error.contains("<redacted>"), "{error}");
}

#[cfg(unix)]
#[test]
fn a_credential_cut_by_the_output_limit_is_still_hidden() {
    let _credential = Credential::set("TWACO_EXT_BUILD_CUT_PASSWORD", "sk-live-ABCDEFGHIJKLMN");
    let root = tempfile::tempdir().unwrap();
    // The credential comes first. The filler then pushes its first 10 bytes out of the 64 KiB
    // that are kept, so only `CDEFGHIJKLMN` is left to match.
    let error = run_with(
        root.path(),
        "sh",
        &[
            "-c",
            "printf sk-live-ABCDEFGHIJKLMN; head -c 65524 /dev/zero | tr '\\0' x; exit 1",
        ],
        None,
        Duration::from_secs(20),
    )
    .unwrap_err();
    assert!(!error.contains("CDEFGHIJKLMN"), "{}", &error[..200]);
    assert!(error.contains("<redacted>"), "{}", &error[..200]);
}

#[cfg(unix)]
#[test]
fn a_timed_out_build_kills_the_processes_it_started() {
    let root = tempfile::tempdir().unwrap();
    let pid_file = root.path().join("pid");
    let script = format!("sleep 30 & echo $! > '{}'; sleep 30", pid_file.display());
    let error = run_with(
        root.path(),
        "sh",
        &["-c", &script],
        None,
        Duration::from_millis(800),
    )
    .unwrap_err();
    assert!(error.contains("did not finish within"), "{error}");
    let pid: i32 = std::fs::read_to_string(&pid_file)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    // A killed orphan stays a zombie until init reaps it, so ask `ps` for its state too.
    let gone = (0..100).any(|_| {
        // SAFETY: signal 0 only tests whether the process exists.
        let exists = unsafe { libc::kill(pid, 0) } == 0;
        let state = std::process::Command::new("ps")
            .args(["-o", "stat=", "-p", &pid.to_string()])
            .output()
            .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
            .unwrap_or_default();
        let alive = exists && !state.is_empty() && !state.starts_with('Z');
        if alive {
            std::thread::sleep(Duration::from_millis(50));
        }
        !alive
    });
    assert!(gone, "build descendant {pid} survived");
}

#[test]
fn a_relative_root_finds_the_twaco_toml_above_it() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("twaco.toml"),
        "[[project]]\nname = \"P\"\n[package]\nbuild_timeout_seconds = 90\n",
    )
    .unwrap();
    let sub = dir.path().join("ext");
    std::fs::create_dir(&sub).unwrap();
    assert_eq!(
        build_timeout_from(&sub, Path::new(".")).unwrap(),
        Duration::from_secs(90)
    );
    assert_eq!(
        build_timeout_from(dir.path(), Path::new("ext")).unwrap(),
        Duration::from_secs(90)
    );
}

#[test]
fn only_a_missing_twaco_toml_falls_back_to_the_default_deadline() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        build_timeout_from(dir.path(), Path::new(".")).unwrap(),
        Duration::from_secs(super::super::config::DEFAULT_BUILD_TIMEOUT_SECONDS)
    );
    std::fs::write(dir.path().join("twaco.toml"), "not [valid").unwrap();
    let error = build_timeout_from(dir.path(), Path::new(".")).unwrap_err();
    assert!(error.contains("twaco.toml"), "{error}");
}
