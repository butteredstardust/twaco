//! The command policy around scaffolding and building a Java extension project.
//!
//! Both adapters call these functions and only format the outcome. The scaffold writes files
//! when `apply` is set. The build refuses a project that `ext check` faults.

use crate::core::codes::{Coded, ErrorCode};
use crate::core::{ext_build, ext_check, ext_new};
use std::path::{Path, PathBuf};

/// Runs `gradle wrapper` in a project root. Tests pass a fake.
pub type WrapperRunner<'a> = &'a dyn Fn(&Path) -> Result<String, String>;

/// Makes the plan. `scaffold` calls it once, under the lock when `apply` is set.
pub type Planner<'a> = &'a dyn Fn() -> Result<ext_new::Plan, String>;

/// A scaffold to plan, and whether to write it.
pub struct ScaffoldRequest<'a> {
    /// The project folder the plan writes into. It picks the lock.
    pub root: PathBuf,
    pub plan: Planner<'a>,
    pub apply: bool,
}

/// A scaffold after the plan ran. `wrapper` and `check` are set only when the plan was applied.
pub struct ScaffoldOutcome {
    pub plan: ext_new::Plan,
    pub applied: bool,
    /// The command run, or why it failed. Absent when no wrapper was needed.
    pub wrapper: Option<Result<String, String>>,
    pub check: Option<ext_check::Report>,
}

/// A failure while writing a scaffold.
#[derive(Debug, thiserror::Error)]
pub enum ScaffoldError {
    #[error("{0}")]
    Plan(String),
    #[error("{0}")]
    Apply(String),
    #[error(transparent)]
    Scope(#[from] ext_new::ScopeError),
}

impl Coded for ScaffoldError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::Plan(_) => ErrorCode::InvalidArguments,
            Self::Apply(_) => ErrorCode::IoError,
            Self::Scope(error) => error.code(),
        }
    }
}

/// Plan the scaffold, write it when asked, and then give a new Gradle project its wrapper so it
/// builds where Gradle is not installed. The result is checked.
///
/// WARNING: with `apply` set this holds the workspace lock while it plans and writes. A second
/// writer is refused, so two runs cannot both pass the original-content check.
///
/// WARNING: with `apply` set this writes files under the plan's root and runs `wrapper`.
pub fn scaffold(
    request: ScaffoldRequest<'_>,
    wrapper: WrapperRunner<'_>,
) -> Result<ScaffoldOutcome, ScaffoldError> {
    scaffold_observed(request, wrapper, &|| {})
}

/// `scaffold`, calling `applied` right after the plan is written, while the lock is still held.
/// A test uses it to prove the lock covers the write.
fn scaffold_observed(
    request: ScaffoldRequest<'_>,
    wrapper: WrapperRunner<'_>,
    applied: &dyn Fn(),
) -> Result<ScaffoldOutcome, ScaffoldError> {
    let ScaffoldRequest { root, plan, apply } = request;
    // Held through plan and apply, so both see one state of the project. The wrapper and check run
    // after it is released.
    let held = if apply {
        ext_new::lock_for(&root, "ext scaffold")?
    } else {
        None
    };
    let plan = plan().map_err(ScaffoldError::Plan)?;
    if apply {
        plan.apply().map_err(ScaffoldError::Apply)?;
        applied();
    }
    drop(held);
    let wrapper = (apply
        && plan.files.iter().any(|write| write.path == "build.gradle")
        && !plan.root.join("gradlew").exists())
    .then(|| wrapper(&plan.root));
    let check = apply.then(|| ext_check::check(&plan.root));
    Ok(ScaffoldOutcome {
        plan,
        applied: apply,
        wrapper,
        check,
    })
}

/// A project to build, and the root name to show in the result.
pub struct BuildRequest {
    pub root: PathBuf,
    pub shown: String,
}

/// A failure before or during a build.
#[derive(Debug, thiserror::Error)]
pub enum BuildError {
    /// `ext check` found problems. The report lets an adapter print them.
    #[error("ext check finds {} problem(s); fix them first", .0.findings.len())]
    Check(ext_check::Report),
    #[error("{0}")]
    Build(String),
}

impl Coded for BuildError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::Check(_) => ErrorCode::InvalidArguments,
            Self::Build(_) => ErrorCode::InvalidData,
        }
    }
}

/// Check the project, then build its package zip.
pub fn build(request: &BuildRequest) -> Result<ext_build::Built, BuildError> {
    let check = ext_check::check(&request.root);
    if !check.findings.is_empty() {
        return Err(BuildError::Check(check));
    }
    ext_build::build(&request.root, &request.shown).map_err(BuildError::Build)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::ext_new::{AddOptions, Kind};
    use crate::core::lock;
    use std::cell::Cell;

    fn gradle_plan(root: &Path) -> Result<ext_new::Plan, String> {
        let options = ext_new::NewOptions {
            name: "Acme",
            package: None,
            vendor: Some("Acme"),
            version: None,
            min_thingworx: None,
            description: None,
            sdk: None,
        };
        ext_new::new_extension(root, &options)
    }

    fn add_resource(root: &Path, name: &str) -> Result<ext_new::Plan, String> {
        ext_new::add(
            root,
            &AddOptions {
                kind: Kind::Resource,
                name,
                package: None,
                base: None,
                description: None,
            },
        )
    }

    #[test]
    fn a_scaffold_plans_and_applies_under_the_workspace_lock() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("p");
        scaffold(
            ScaffoldRequest {
                root: root.clone(),
                plan: &|| gradle_plan(&root),
                apply: true,
            },
            &|_: &Path| Ok(String::new()),
        )
        .unwrap();
        let held = lock::acquire(&root, "other writer", &[]).unwrap();
        let planned = Cell::new(0);
        let error = scaffold(
            ScaffoldRequest {
                root: root.clone(),
                plan: &|| {
                    planned.set(planned.get() + 1);
                    add_resource(&root, "Helper")
                },
                apply: true,
            },
            &|_: &Path| Ok(String::new()),
        )
        .err()
        .unwrap();
        assert_eq!(error.code(), ErrorCode::WorkspaceLocked);
        assert_eq!(planned.get(), 0, "planning waits for the lock");
        let metadata = std::fs::read(root.join("configfiles/metadata.xml")).unwrap();
        drop(held);
        scaffold(
            ScaffoldRequest {
                root: root.clone(),
                plan: &|| {
                    planned.set(planned.get() + 1);
                    add_resource(&root, "Helper")
                },
                apply: true,
            },
            &|_: &Path| Ok(String::new()),
        )
        .unwrap();
        assert_eq!(planned.get(), 1);
        assert_ne!(
            std::fs::read(root.join("configfiles/metadata.xml")).unwrap(),
            metadata
        );
    }

    /// A solution at `dir` with an extension project in `dir/ext`, written without a lock.
    fn solution_with_project(dir: &Path) -> (crate::core::config::Solution, PathBuf) {
        std::fs::write(dir.join("twaco.toml"), "[[project]]\nname = \"P\"\n").unwrap();
        let root = dir.join("ext");
        gradle_plan(&root).unwrap().apply().unwrap();
        let solution = crate::core::config::Solution::load(&dir.join("twaco.toml")).unwrap();
        (solution, root)
    }

    fn scaffold_resource(
        root: &Path,
        planned: &Cell<u32>,
    ) -> Result<ScaffoldOutcome, ScaffoldError> {
        scaffold(
            ScaffoldRequest {
                root: root.to_path_buf(),
                plan: &|| {
                    planned.set(planned.get() + 1);
                    add_resource(root, "Helper")
                },
                apply: true,
            },
            &|_: &Path| Ok(String::new()),
        )
    }

    #[test]
    fn the_enclosing_solution_lock_is_taken_not_the_projects() {
        let dir = tempfile::tempdir().unwrap();
        let (solution, root) = solution_with_project(dir.path());
        let _held = lock::acquire_for(&solution, "other writer").unwrap();
        let planned = Cell::new(0);
        let error = scaffold_resource(&root, &planned).err().unwrap();
        assert_eq!(error.code(), ErrorCode::WorkspaceLocked);
        assert_eq!(planned.get(), 0, "planning waits for the lock");
    }

    #[test]
    fn a_malformed_twaco_toml_above_the_project_refuses_the_scaffold() {
        let dir = tempfile::tempdir().unwrap();
        let (_, root) = solution_with_project(dir.path());
        std::fs::write(dir.path().join("twaco.toml"), "[[project\n").unwrap();
        let planned = Cell::new(0);
        let error = scaffold_resource(&root, &planned).err().unwrap();
        assert_eq!(error.code(), ErrorCode::InvalidData, "{error}");
        assert!(matches!(error, ScaffoldError::Scope(_)), "{error}");
        assert_eq!(planned.get(), 0);
        assert!(!root.join("src/main/java").join("Helper.java").exists());
    }

    #[test]
    fn the_lock_covers_planning_and_the_write() {
        let dir = tempfile::tempdir().unwrap();
        let (solution, root) = solution_with_project(dir.path());
        let refused = |what: &Cell<u32>| {
            let error = lock::acquire_for(&solution, "probe").err();
            if matches!(error, Some(lock::LockError::Held { .. })) {
                what.set(what.get() + 1);
            }
        };
        let while_planning = Cell::new(0);
        let after_write = Cell::new(0);
        let metadata = std::fs::read(root.join("configfiles/metadata.xml")).unwrap();
        scaffold_observed(
            ScaffoldRequest {
                root: root.clone(),
                plan: &|| {
                    refused(&while_planning);
                    add_resource(&root, "Helper")
                },
                apply: true,
            },
            &|_: &Path| Ok(String::new()),
            &|| {
                assert_ne!(
                    std::fs::read(root.join("configfiles/metadata.xml")).unwrap(),
                    metadata,
                    "the write is done"
                );
                refused(&after_write);
            },
        )
        .unwrap();
        assert_eq!(while_planning.get(), 1, "the lock is held while planning");
        assert_eq!(after_write.get(), 1, "the lock is held after the write");
        lock::acquire_for(&solution, "after").unwrap();
    }

    #[test]
    fn a_dry_run_plans_without_the_lock() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("p");
        scaffold(
            ScaffoldRequest {
                root: root.clone(),
                plan: &|| gradle_plan(&root),
                apply: true,
            },
            &|_: &Path| Ok(String::new()),
        )
        .unwrap();
        let _held = lock::acquire(&root, "other writer", &[]).unwrap();
        let outcome = scaffold(
            ScaffoldRequest {
                root: root.clone(),
                plan: &|| add_resource(&root, "Helper"),
                apply: false,
            },
            &|_: &Path| Ok(String::new()),
        )
        .unwrap();
        assert!(!outcome.applied);
    }

    #[test]
    fn a_plan_that_fails_is_an_invalid_arguments_error() {
        let dir = tempfile::tempdir().unwrap();
        let error = scaffold(
            ScaffoldRequest {
                root: dir.path().to_path_buf(),
                plan: &|| Err("no".to_string()),
                apply: true,
            },
            &|_: &Path| Ok(String::new()),
        )
        .err()
        .unwrap();
        assert_eq!(error.code(), ErrorCode::InvalidArguments);
    }

    #[test]
    fn a_plan_is_not_written_without_apply() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("p");
        let calls = Cell::new(0);
        let fake = |_: &Path| {
            calls.set(calls.get() + 1);
            Ok("gradle wrapper".to_string())
        };
        let outcome = scaffold(
            ScaffoldRequest {
                root: root.clone(),
                plan: &|| gradle_plan(&root),
                apply: false,
            },
            &fake,
        )
        .unwrap();
        assert!(!outcome.applied);
        assert!(outcome.wrapper.is_none() && outcome.check.is_none());
        assert_eq!(calls.get(), 0);
        assert!(!root.exists());
    }

    #[test]
    fn an_applied_gradle_project_gets_a_wrapper_and_a_check() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("p");
        let fake = |_: &Path| Ok("gradle wrapper --no-daemon".to_string());
        let outcome = scaffold(
            ScaffoldRequest {
                root: root.clone(),
                plan: &|| gradle_plan(&root),
                apply: true,
            },
            &fake,
        )
        .unwrap();
        assert_eq!(
            outcome.wrapper,
            Some(Ok("gradle wrapper --no-daemon".to_string()))
        );
        assert!(outcome.check.unwrap().findings.is_empty());
        assert!(root.join("build.gradle").exists());
    }

    #[test]
    fn a_failed_wrapper_is_reported_not_raised() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("p");
        let fake = |_: &Path| Err("gradle: not found".to_string());
        let outcome = scaffold(
            ScaffoldRequest {
                root: root.clone(),
                plan: &|| gradle_plan(&root),
                apply: true,
            },
            &fake,
        )
        .unwrap();
        assert_eq!(outcome.wrapper, Some(Err("gradle: not found".to_string())));
        assert!(root.join("build.gradle").exists());
    }

    #[test]
    fn an_existing_wrapper_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("p");
        let plan = Cell::new(Some(gradle_plan(&root).unwrap()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("gradlew"), "#!/bin/sh\n").unwrap();
        let calls = Cell::new(0);
        let fake = |_: &Path| {
            calls.set(calls.get() + 1);
            Ok(String::new())
        };
        let outcome = scaffold(
            ScaffoldRequest {
                root: root.clone(),
                plan: &|| Ok(plan.take().unwrap()),
                apply: true,
            },
            &fake,
        )
        .unwrap();
        assert!(outcome.wrapper.is_none());
        assert_eq!(calls.get(), 0);
    }

    #[test]
    fn a_plan_without_build_gradle_gets_no_wrapper() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("p");
        scaffold(
            ScaffoldRequest {
                root: root.clone(),
                plan: &|| gradle_plan(&root),
                apply: true,
            },
            &|_: &Path| Ok(String::new()),
        )
        .unwrap();
        let outcome = scaffold(
            ScaffoldRequest {
                root: root.clone(),
                plan: &|| add_resource(&root, "Helper"),
                apply: true,
            },
            &|_: &Path| panic!("no wrapper is needed"),
        )
        .unwrap();
        assert!(outcome
            .plan
            .files
            .iter()
            .all(|write| write.path != "build.gradle"));
        assert!(outcome.wrapper.is_none());
        assert!(outcome.check.is_some());
    }

    #[test]
    fn an_unwritable_plan_is_an_io_error() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("p");
        let plan = Cell::new(Some(gradle_plan(&root).unwrap()));
        std::fs::write(&root, "a file where the project folder goes").unwrap();
        let error = scaffold(
            ScaffoldRequest {
                root: root.clone(),
                plan: &|| Ok(plan.take().unwrap()),
                apply: true,
            },
            &|_: &Path| Ok(String::new()),
        )
        .err()
        .unwrap();
        assert_eq!(error.code(), ErrorCode::IoError);
    }

    #[test]
    fn a_build_stops_when_the_check_finds_problems() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("p");
        let error = build(&BuildRequest {
            root,
            shown: "p".to_string(),
        })
        .err()
        .unwrap();
        assert_eq!(error.code(), ErrorCode::InvalidArguments);
        assert!(matches!(&error, BuildError::Check(report) if !report.findings.is_empty()));
    }

    /// A project with no build tool and no Java: `ext check` passes and twaco packs it.
    fn packable(root: &Path) {
        std::fs::create_dir_all(root.join("Entities/Things")).unwrap();
        std::fs::write(
            root.join("metadata.xml"),
            r#"<Entities>
    <ExtensionPackages>
        <ExtensionPackage name="Acme" packageVersion="1.0.0" vendor="v"/>
    </ExtensionPackages>
</Entities>
"#,
        )
        .unwrap();
    }

    #[test]
    fn a_build_that_passes_its_check_builds() {
        let dir = tempfile::tempdir().unwrap();
        packable(dir.path());
        let built = build(&BuildRequest {
            root: dir.path().to_path_buf(),
            shown: "p".to_string(),
        })
        .unwrap();
        assert_eq!(built.build, ["packed by twaco"]);
        assert_eq!(built.zip, "p/build/distributions/Acme.zip");
        assert!(dir.path().join("build/distributions/Acme.zip").is_file());
    }

    #[cfg(unix)]
    #[test]
    fn a_build_keeps_the_deadline_from_twaco_toml() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("twaco.toml"),
            "[[project]]\nname = \"P\"\n[package]\nbuild_timeout_seconds = 1\n",
        )
        .unwrap();
        let root = dir.path().join("ext");
        packable(&root);
        std::fs::write(root.join("gradlew"), "sleep 30\n").unwrap();
        let started = std::time::Instant::now();
        let error = build(&BuildRequest {
            root,
            shown: "ext".to_string(),
        })
        .err()
        .unwrap();
        assert!(started.elapsed() < std::time::Duration::from_secs(15));
        assert_eq!(error.code(), ErrorCode::InvalidData);
        assert!(
            matches!(&error, BuildError::Build(text) if text.contains("did not finish within 1 seconds")),
            "{error}"
        );
    }
}
