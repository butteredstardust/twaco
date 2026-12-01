//! The command policy around the gate list: which gates run, and when the live parse joins them.

use crate::core::check::{self, CheckReport, ScriptChecker};
use crate::core::config::Solution;
use crate::core::profile::{self, Profile};
use crate::core::progress::Progress;

/// The arguments that affect which gates run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckRequest {
    /// `Some(true)` adds the live parse. `Some(false)` and `None` leave it to the solution.
    pub live: Option<bool>,
    /// The profile the live parse reads. No other gate reads it.
    pub profile: String,
}

impl CheckRequest {
    /// Whether the live parse runs.
    ///
    /// `[gates] live = true` is a gate: no request switches it off.
    pub fn live_for(&self, solution: &Solution) -> bool {
        self.live == Some(true) || solution.gates.live
    }
}

/// Run every gate, and the live parse when the policy asks for it.
///
/// WARNING: the live parse contacts the server. A missing profile or an unreachable server fails
/// that gate and so fails the run.
pub fn execute<R, F>(
    solution: &Solution,
    request: &CheckRequest,
    make_checker: F,
    progress: &dyn Progress,
) -> CheckReport
where
    R: ScriptChecker,
    F: FnOnce(Profile) -> R,
{
    let mut report = check::run(solution);
    if request.live_for(solution) {
        // The offline gates never need a profile, so it loads only here.
        let checker = profile::load(&solution.root, &request.profile)
            .map(make_checker)
            .map_err(|error| error.to_string());
        let checker = checker
            .as_ref()
            .map(|checker| checker as &dyn ScriptChecker)
            .map_err(Clone::clone);
        report
            .gates
            .push(check::live_parse_with_progress(solution, checker, progress));
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::progress::NONE;
    use crate::core::server::{Method, ScriptCheck, ServerError};
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Counting<'a>(&'a AtomicUsize);

    impl ScriptChecker for Counting<'_> {
        fn check_script(&self, _: &str) -> Result<ScriptCheck, ServerError> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Err(ServerError::Transport {
                method: Method::Post,
                url: "http://server/Thingworx".to_string(),
                why: "connection refused".to_string(),
            })
        }
    }

    fn solution(gates: &str, with_profile: bool) -> (tempfile::TempDir, Solution) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(
            root.join("twaco.toml"),
            format!("[[project]]\nname = \"P\"\n{gates}"),
        )
        .unwrap();
        if with_profile {
            std::fs::create_dir_all(root.join(".twaco/profiles")).unwrap();
            std::fs::write(
                root.join(".twaco/profiles/default.toml"),
                "url = \"http://127.0.0.1:9/Thingworx/\"\nusername = \"u\"\npassword = \"p\"\n",
            )
            .unwrap();
        }
        let solution = Solution::load(&root.join("twaco.toml")).unwrap();
        (dir, solution)
    }

    fn gate_names(solution: &Solution, live: Option<bool>) -> Vec<String> {
        let seen = AtomicUsize::new(0);
        let request = CheckRequest {
            live,
            profile: "default".into(),
        };
        let report = execute(solution, &request, |_| Counting(&seen), &NONE);
        report.gates.iter().map(|g| g.name.to_string()).collect()
    }

    #[test]
    fn a_configured_live_gate_runs_whatever_the_request_says() {
        let (_dir, solution) = solution("[gates]\nlive = true\n", true);
        for live in [None, Some(false), Some(true)] {
            assert!(
                gate_names(&solution, live)
                    .iter()
                    .any(|g| g == "live parse"),
                "{live:?}"
            );
        }
    }

    #[test]
    fn the_live_gate_runs_only_when_asked_or_configured() {
        let (_dir, solution) = solution("", true);
        assert!(!gate_names(&solution, None)
            .iter()
            .any(|g| g == "live parse"));
        assert!(!gate_names(&solution, Some(false))
            .iter()
            .any(|g| g == "live parse"));
        assert!(gate_names(&solution, Some(true))
            .iter()
            .any(|g| g == "live parse"));
    }

    #[test]
    fn the_live_gate_fails_without_a_profile_and_offline_gates_need_none() {
        let (_dir, solution) = solution("[gates]\nlive = true\n", false);
        let request = CheckRequest {
            live: Some(false),
            profile: "default".into(),
        };
        let seen = AtomicUsize::new(0);
        let report = execute(&solution, &request, |_| Counting(&seen), &NONE);
        let live = report
            .gates
            .iter()
            .find(|g| g.name == "live parse")
            .unwrap();
        assert!(live.broken.is_some());
        assert!(report.blocks());
    }
}
