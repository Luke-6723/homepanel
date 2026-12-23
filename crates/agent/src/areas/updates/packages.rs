//! Reads what apt says about pending updates.

use std::{collections::HashSet, time::Duration};

use homepanel_protocol::areas::updates::Package;

use crate::command;

const TIMEOUT: Duration = Duration::from_secs(60);
const SECURITY_SUITE: &str = "-security";

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Pending {
    pub packages: Vec<Package>,
    pub held_back: Vec<String>,
}

pub fn read_pending() -> Result<Pending, String> {
    let simulation = command::run(
        "apt-get",
        &["--simulate", "--with-new-pkgs", "upgrade"],
        TIMEOUT,
    )?;
    let mut pending = parse_simulation(&simulation);

    let mut arguments = vec!["policy", "--"];
    arguments.extend(upgraded(&pending.packages));
    if arguments.len() > 2 {
        let policy = command::run("apt-cache", &arguments, TIMEOUT)?;
        mark_security(&mut pending.packages, &policy);
    }

    pending
        .packages
        .sort_by_key(|package| (!package.is_security, package.name.clone()));
    Ok(pending)
}

fn upgraded(packages: &[Package]) -> impl Iterator<Item = &str> {
    packages
        .iter()
        .filter(|package| package.installed.is_some())
        .map(|package| package.name.as_str())
}

/// What `apt-get --simulate upgrade` would do. This is better than a list of newer
/// versions, because apt also leaves some out.
pub fn parse_simulation(output: &str) -> Pending {
    let mut pending = Pending::default();
    let mut is_held_back = false;

    for line in output.lines() {
        if let Some(planned) = line.strip_prefix("Inst ") {
            pending.packages.extend(parse_planned(planned));
        }
        if !line.starts_with("  ") {
            is_held_back = line.contains("kept back:") || line.contains("deferred due to phasing:");
            continue;
        }
        if is_held_back {
            let names = line.split_whitespace().map(str::to_owned);
            pending.held_back.extend(names);
        }
    }

    pending
}

/// For example `libc6 [2.39-0ubuntu8.4] (2.39-0ubuntu8.13 Ubuntu:24.04/noble-updates,
/// Ubuntu:24.04/noble-security [amd64])`. A new package has no version in brackets.
fn parse_planned(line: &str) -> Option<Package> {
    let (before, after) = line.split_once(" (")?;
    let (name, installed) = match before.split_once(" [") {
        Some((name, version)) => (name, Some(version.trim_end_matches(']').to_owned())),
        None => (before, None),
    };
    let (available, sources) = after.split_once(' ')?;

    Some(Package {
        name: name.to_owned(),
        installed,
        available: available.to_owned(),
        is_security: sources
            .split([',', ' '])
            .any(|source| source.ends_with(SECURITY_SUITE)),
    })
}

/// The newest version can come from the normal updates while an older one that is not
/// installed yet fixed a security problem, so every version newer than the installed one
/// counts.
pub fn mark_security(packages: &mut [Package], policy: &str) {
    let with_fixes = packages_with_security_fixes(policy);

    for package in packages {
        package.is_security |= with_fixes.contains(package.name.as_str());
    }
}

/// `apt-cache policy` lists the versions from new to old and marks the installed one
/// with `***`.
fn packages_with_security_fixes(policy: &str) -> HashSet<&str> {
    let mut names = HashSet::new();
    let mut name = "";
    let mut is_newer = false;

    for line in policy.lines() {
        if !line.starts_with(' ') {
            name = line.trim_end_matches(':');
            is_newer = false;
            continue;
        }
        if line.trim() == "Version table:" {
            is_newer = true;
        }
        if line.starts_with(" ***") {
            is_newer = false;
        }
        if is_newer && comes_from_security(line) {
            names.insert(name);
        }
    }

    names
}

/// For example `500 http://security.ubuntu.com/ubuntu noble-security/main amd64 Packages`.
fn comes_from_security(line: &str) -> bool {
    let Some(suite) = line.split_whitespace().nth(2) else {
        return false;
    };
    let name = suite.split('/').next().unwrap_or_default();

    name.ends_with(SECURITY_SUITE)
}
