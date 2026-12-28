#![allow(clippy::unwrap_used)]

use std::{
    collections::BTreeSet,
    sync::Arc,
    time::{Duration, Instant},
};

use homepanel_agent::{
    areas::{
        Areas, Dependencies,
        storage::{
            devices::{self, Scope, Usage},
            findings::{self, Memory},
            fstab,
            health::{self, Answer},
            inventory,
            mergerfs::{self, Settings},
            progress,
        },
    },
    audit::{self, Actor},
    database::Database,
    sessions::Session,
    thresholds::Thresholds,
};
use homepanel_protocol::{
    AuditResult, Problem, ProblemKind, Severity,
    areas::{
        AreaRequest, AreaResponse,
        storage::{
            DegradedRaid, Disk, Filesystem, Health, Member, Overview, Pool, Preparation,
            PreparationStep, Reading, Request, Response, Space, Verdict,
        },
    },
};
use serde_json::{Value, json};
use tempfile::TempDir;

const FSTAB: &str = "# a comment with /mnt/pool in it\n\
UUID=aaaa  /  ext4 defaults 0 1\n\
\n\
/mnt/one:/mnt/two=NC,5G\t/mnt/pool   fuse.mergerfs allow_other,category.create=mfs,minfreespace=20G,x-systemd.requires=/mnt/one,x-systemd.requires=/mnt/two 0 0\n\
  UUID=bbbb /mnt/with\\040space ext4 defaults,nofail 0 2";

fn pool_entry(text: &str) -> fstab::Entry {
    fstab::parse(text)
        .into_iter()
        .find(|entry| entry.mount_point == "/mnt/pool")
        .unwrap()
}

fn running(text: &str) -> Settings {
    Settings::from_entry(&pool_entry(text), None)
}

fn other_lines(text: &str) -> Vec<&str> {
    text.split_inclusive('\n')
        .filter(|line| !line.contains("fuse.mergerfs"))
        .collect()
}

#[test]
fn fstab_lines_are_read_with_escapes_and_without_comments() {
    let mount_points: Vec<_> = fstab::parse(FSTAB)
        .into_iter()
        .map(|entry| entry.mount_point)
        .collect();

    assert_eq!(mount_points, ["/", "/mnt/pool", "/mnt/with space"]);
}

#[test]
fn a_change_of_settings_touches_only_those_options() {
    let changed = mergerfs::with_settings(FSTAB, &pool_entry(FSTAB), Some("lus"), Some(50 << 30));

    let expected = FSTAB
        .replace("category.create=mfs", "category.create=lus")
        .replace("minfreespace=20G", "minfreespace=50G");
    assert_eq!(changed, expected);
}

#[test]
fn a_missing_option_is_added() {
    let text = "/mnt/one:/mnt/two /mnt/pool fuse.mergerfs allow_other 0 0\n";
    let changed = mergerfs::with_settings(text, &pool_entry(text), Some("mfs"), None);
    assert_eq!(
        changed,
        "/mnt/one:/mnt/two /mnt/pool fuse.mergerfs allow_other,category.create=mfs 0 0\n"
    );

    let text = "/mnt/one:/mnt/two /mnt/pool fuse.mergerfs\n";
    let changed = mergerfs::with_settings(text, &pool_entry(text), Some("mfs"), None);
    assert_eq!(
        changed,
        "/mnt/one:/mnt/two /mnt/pool fuse.mergerfs category.create=mfs\n"
    );
}

#[test]
fn a_member_comes_and_goes_without_a_trace() {
    let added = mergerfs::with_member(FSTAB, &pool_entry(FSTAB), &running(FSTAB), "/mnt/three");

    assert!(added.contains("/mnt/one:/mnt/two=NC,5G:/mnt/three\t/mnt/pool   fuse.mergerfs"));
    assert!(added.contains(",x-systemd.requires=/mnt/two,x-systemd.requires=/mnt/three 0 0\n"));
    assert_eq!(other_lines(&added), other_lines(FSTAB));

    let removed =
        mergerfs::without_member(&added, &pool_entry(&added), &running(&added), "/mnt/three");
    assert_eq!(removed, FSTAB);
}

#[test]
fn a_pattern_is_replaced_by_the_members_it_stands_for() {
    let text = "/mnt/d* /mnt/pool fuse.mergerfs allow_other 0 0\n";
    let explicit = "/mnt/d1:/mnt/d2 /mnt/pool fuse.mergerfs allow_other 0 0\n";

    let changed = mergerfs::without_member(text, &pool_entry(text), &running(explicit), "/mnt/d1");

    assert_eq!(changed, "/mnt/d2 /mnt/pool fuse.mergerfs allow_other 0 0\n");
}

#[test]
fn a_line_is_appended_after_a_missing_line_end() {
    let changed = fstab::append(FSTAB, "UUID=cccc /mnt/three ext4 defaults,nofail 0 2");

    assert_eq!(
        changed,
        format!("{FSTAB}\nUUID=cccc /mnt/three ext4 defaults,nofail 0 2\n")
    );
}

#[test]
fn sizes_survive_a_round_trip() {
    for (text, bytes) in [("20G", 20 << 30), ("1536M", 1536 << 20), ("7K", 7 << 10)] {
        assert_eq!(mergerfs::parse_size(text), Some(bytes));
        assert_eq!(mergerfs::format_size(bytes), text);
    }
    assert_eq!(mergerfs::format_size(1001), "1001");
    assert_eq!(mergerfs::parse_size("lots"), None);
}

/// A policy that mergerfs does not know crashes it.
#[test]
fn unknown_policies_are_refused() {
    assert!(mergerfs::is_known_policy("mfs"));
    assert!(!mergerfs::is_known_policy("bogus"));
    assert!(!mergerfs::is_known_policy(""));
}

fn device(name: &str, kind: &str, changes: &Value) -> Value {
    let mut device = json!({
        "name": name, "path": format!("/dev/{name}"), "type": kind, "size": 1000,
        "fstype": null, "label": null, "uuid": null, "partuuid": null, "partlabel": null,
        "mountpoints": [null], "model": "Example", "serial": null, "rota": true, "ro": false,
    });
    for (key, value) in changes.as_object().unwrap() {
        device[key] = value.clone();
    }

    device
}

fn disk(changes: &Value) -> Value {
    let mut disk = device("sdx", "disk", &json!({"serial": "SERIAL1"}));
    for (key, value) in changes.as_object().unwrap() {
        disk[key] = value.clone();
    }

    disk
}

fn with_partition(changes: &Value) -> Value {
    disk(&json!({"children": [device("sdx1", "part", changes)]}))
}

fn refusal_beside(first: Value, others: Vec<Value>, swaps: &str, table: &str) -> Option<String> {
    let mut all = vec![first];
    all.extend(others);
    let devices = devices::parse(&json!({ "blockdevices": all }).to_string()).unwrap();
    let usage = Usage {
        scope: Scope::Disks,
        swaps,
        fstab: &fstab::parse(table),
        all: &devices,
    };

    devices::refusal(&devices[0], &usage)
}

fn refusal(disk: Value) -> Option<String> {
    refusal_beside(disk, Vec::new(), "", "")
}

#[test]
fn only_an_unused_disk_may_be_erased() {
    assert_eq!(refusal(disk(&json!({}))), None);
    assert_eq!(refusal(with_partition(&json!({"fstype": "ntfs"}))), None);

    let refused = [
        (
            with_partition(&json!({"mountpoints": ["/"]})),
            "running system",
        ),
        (
            with_partition(&json!({"mountpoints": ["/boot/efi"]})),
            "running system",
        ),
        (
            with_partition(&json!({"mountpoints": ["/mnt/a"]})),
            "mounted at /mnt/a",
        ),
        (
            disk(&json!({"mountpoints": ["/mnt/a"]})),
            "mounted at /mnt/a",
        ),
        (with_partition(&json!({"mountpoints": ["[SWAP]"]})), "swap"),
        (with_partition(&json!({"fstype": "LVM2_member"})), "LVM"),
        (
            with_partition(&json!({"fstype": "linux_raid_member"})),
            "RAID",
        ),
        (disk(&json!({"fstype": "zfs_member"})), "ZFS"),
        (disk(&json!({"serial": null})), "no serial number"),
        (disk(&json!({"serial": "  "})), "no serial number"),
        (disk(&json!({"ro": true})), "read-only"),
    ];
    for (disk, reason) in refused {
        let refusal = refusal(disk).unwrap();
        assert!(refusal.contains(reason), "{refusal}");
    }
}

#[test]
fn a_disk_below_something_else_is_refused() {
    for kind in ["lvm", "raid1", "crypt", "mpath"] {
        let above = device("above", kind, &json!({}));
        let refusal = refusal(with_partition(&json!({"children": [above]}))).unwrap();
        assert!(refusal.contains("is built on it"), "{refusal}");
    }
}

#[test]
fn swap_and_fstab_protect_a_disk_that_is_not_mounted() {
    let swaps = "Filename Type Size Used Priority\n/dev/sdx1 partition 100 0 -2\n";
    let refusal = refusal_beside(with_partition(&json!({})), vec![], swaps, "").unwrap();
    assert!(refusal.contains("swap"), "{refusal}");

    let partition = json!({"uuid": "AbCd", "label": "films", "partuuid": "12-34"});
    for source in [
        "UUID=abcd",
        "LABEL=films",
        "PARTUUID=12-34",
        "UUID=\"abcd\"",
    ] {
        let table = format!("{source} /mnt/films ext4\n");
        let refusal = refusal_beside(with_partition(&partition), vec![], "", &table).unwrap();
        assert!(refusal.contains("/mnt/films"), "{refusal}");
    }
}

#[test]
fn every_disk_of_a_mounted_filesystem_is_refused() {
    let mounted = json!({"name": "sdy", "path": "/dev/sdy", "uuid": "same", "fstype": "btrfs", "mountpoints": ["/mnt/b"]});
    let refusal = refusal_beside(
        disk(&json!({"uuid": "same", "fstype": "btrfs"})),
        vec![disk(&mounted)],
        "",
        "",
    )
    .unwrap();

    assert!(refusal.contains("several disks"), "{refusal}");
}

#[test]
fn a_development_copy_refuses_real_disks() {
    let listing = json!({ "blockdevices": [disk(&json!({}))] }).to_string();
    let devices = devices::parse(&listing).unwrap();
    let usage = Usage {
        scope: Scope::TestDisks,
        swaps: "",
        fstab: &[],
        all: &devices,
    };

    assert!(devices::refusal(&devices[0], &usage).is_some());
}

fn interpret(report: &Value) -> Answer {
    health::interpret(&report.to_string(), 100)
}

#[test]
fn a_health_report_is_read() {
    let report = json!({
        "smartctl": {"exit_status": 64},
        "smart_status": {"passed": true},
        "temperature": {"current": 41},
        "power_on_time": {"hours": 1234},
        "ata_smart_attributes": {"table": [
            {"id": 5, "raw": {"value": 8}},
            {"id": 197, "raw": {"value": 2}},
        ]},
    });

    let expected = Reading {
        at: 100,
        verdict: Verdict::Passed,
        celsius: Some(41),
        power_on_hours: Some(1234),
        reallocated_sectors: Some(8),
        pending_sectors: Some(2),
    };
    assert_eq!(interpret(&report), Answer::Read(expected));
}

#[test]
fn a_disk_without_health_support_is_not_failed_and_a_sleeping_one_is_asleep() {
    assert_eq!(
        interpret(&json!({"smartctl": {"exit_status": 255}})),
        Answer::Asleep
    );
    for report in [
        json!({"smartctl": {"exit_status": 1}}),
        json!({"smartctl": {"exit_status": 4}, "smart_support": {"available": false}}),
    ] {
        let Answer::Read(reading) = interpret(&report) else {
            panic!("expected a reading");
        };
        assert_eq!(reading.verdict, Verdict::Unsupported);
    }
    assert_eq!(
        interpret(&json!({"smartctl": {"exit_status": 2}})),
        Answer::Nothing
    );
    assert_eq!(health::interpret("not json", 100), Answer::Nothing);
}

fn space(used: u64) -> Option<Space> {
    Some(Space {
        size: 100,
        used,
        available: 100 - used,
    })
}

fn overview(celsius: i64, used: u64) -> Overview {
    Overview {
        disks: vec![Disk {
            name: "sdx".to_owned(),
            model: None,
            serial: Some("SERIAL1".to_owned()),
            size: 100,
            is_rotational: true,
            contents: Vec::new(),
            refusal: None,
            health: Health {
                failed_reads: 0,
                is_asleep: false,
                reading: Some(Reading {
                    at: 1,
                    verdict: Verdict::Passed,
                    celsius: Some(celsius),
                    power_on_hours: None,
                    reallocated_sectors: Some(0),
                    pending_sectors: None,
                }),
                are_sectors_acknowledged: false,
            },
        }],
        filesystems: vec![Filesystem {
            mount_point: "/mnt/one".to_owned(),
            device: "sdx1".to_owned(),
            disk: Some("sdx".to_owned()),
            kind: "ext4".to_owned(),
            space: space(used),
            can_join_pool: true,
        }],
        pools: Vec::new(),
        degraded_raids: Vec::new(),
        preparation: None,
        can_read_health: true,
    }
}

fn find(overview: &Overview, memory: &mut Memory) -> Vec<Problem> {
    find_at(overview, memory, Instant::now())
}

fn find_at(overview: &Overview, memory: &mut Memory, now: Instant) -> Vec<Problem> {
    let limits = Thresholds {
        disk_used_percent: 90,
        disk_celsius: 50,
        ..Thresholds::default()
    };

    findings::find(overview, limits, memory, now)
}

fn kinds(problems: &[Problem]) -> Vec<ProblemKind> {
    problems.iter().map(|problem| problem.kind).collect()
}

#[test]
fn a_reading_around_its_limit_does_not_flap() {
    let mut over = Memory::default();
    let mut kinds_at = |celsius, used| kinds(&find(&overview(celsius, used), &mut over));
    let both = [ProblemKind::Temperature, ProblemKind::DiskSpace];

    assert_eq!(kinds_at(49, 89), []);
    assert_eq!(kinds_at(50, 90), both);
    assert_eq!(kinds_at(48, 89), both);
    assert_eq!(kinds_at(47, 88), []);
    assert_eq!(kinds_at(49, 89), []);
}

#[test]
fn an_ssd_may_be_warmer_than_a_hard_disk() {
    let kinds_at = |celsius| {
        let mut state = overview(celsius, 10);
        state.disks[0].is_rotational = false;
        kinds(&find(&state, &mut Memory::default()))
    };

    assert_eq!(kinds_at(64), []);
    assert_eq!(kinds_at(65), [ProblemKind::Temperature]);
}

#[test]
fn a_full_filesystem_that_stops_answering_is_still_a_problem() {
    let mut over = Memory::default();
    let mut silent = overview(30, 95);
    silent.filesystems[0].space = None;
    assert_eq!(find(&silent, &mut over), []);

    find(&overview(30, 95), &mut over);
    for _ in 0..2 {
        assert_eq!(kinds(&find(&silent, &mut over)), [ProblemKind::DiskSpace]);
    }

    assert_eq!(find(&overview(30, 10), &mut over), []);
}

#[test]
fn bad_sectors_are_a_problem_until_acknowledged_and_failing_always_is() {
    let mut state = overview(30, 10);
    let mut over = Memory::default();
    if let Some(reading) = &mut state.disks[0].health.reading {
        reading.reallocated_sectors = Some(8);
    }
    assert_eq!(kinds(&find(&state, &mut over)), [ProblemKind::DiskHealth]);

    state.disks[0].health.are_sectors_acknowledged = true;
    assert_eq!(find(&state, &mut over), []);

    if let Some(reading) = &mut state.disks[0].health.reading {
        reading.verdict = Verdict::Failing;
    }
    let problems = find(&state, &mut over);
    assert_eq!(problems[0].severity, Severity::Failed);
    assert_eq!(problems[0].subject, "SERIAL1");
}

fn pool() -> Pool {
    Pool {
        mount_point: "/mnt/pool".to_owned(),
        is_mounted: true,
        is_missing: false,
        space: space(50),
        members: vec![Member {
            path: "/mnt/one".to_owned(),
            disk: Some("sdx".to_owned()),
            is_mounted: true,
            space: space(95),
        }],
        create_policy: "mfs".to_owned(),
        minimum_free_bytes: 1,
        has_redundancy: false,
        is_degraded: false,
        is_missing_redundancy_acknowledged: false,
        read_only_reason: None,
    }
}

#[test]
fn a_pool_reports_missing_redundancy_and_its_own_space_instead_of_its_members() {
    let mut state = overview(30, 95);
    let mut over = Memory::default();
    state.pools.push(pool());
    assert_eq!(kinds(&find(&state, &mut over)), [ProblemKind::NoRedundancy]);

    state.pools[0].is_missing_redundancy_acknowledged = true;
    assert_eq!(find(&state, &mut over), []);
}

#[test]
fn mounts_are_read_with_optional_fields_and_escapes() {
    let mounts = inventory::parse_mounts(
        "31 1 8:66 / / rw,relatime shared:1 master:2 - ext4 /dev/sda2 rw\n\
         32 31 0:48 / /mnt/a\\040b rw - fuse.mergerfs pool rw\n",
    );

    assert_eq!(mounts[1].mount_point, "/mnt/a b");
    assert_eq!(mounts[1].kind, "fuse.mergerfs");
}

fn parse_disks(disks: &[Value]) -> Vec<devices::Device> {
    devices::parse(&json!({ "blockdevices": disks }).to_string()).unwrap()
}

#[test]
fn a_disk_whose_serial_number_is_not_unique_is_refused() {
    let twin = disk(&json!({"name": "sdy", "path": "/dev/sdy", "serial": " SERIAL1 "}));

    let refusal = refusal_beside(disk(&json!({})), vec![twin], "", "").unwrap();

    assert!(refusal.contains("sdy reports the same serial"), "{refusal}");
}

#[test]
fn health_is_never_kept_under_an_identity_that_two_disks_share() {
    let twins = |first: Value, second: Value| {
        let mut second = disk(&second);
        second["name"] = json!("sdy");
        let disks = parse_disks(&[disk(&first), second]);
        let of = |position: usize| disks[position].identity(&disks);
        (of(0), of(1))
    };

    let (first, second) = twins(json!({"sequence": 7}), json!({"sequence": 8}));
    let (first, second) = (first.unwrap(), second.unwrap());
    assert!(!first.is_lasting && !second.is_lasting);
    assert_ne!(first.key, second.key);

    let (first, second) = twins(json!({"wwn": "0x1"}), json!({"wwn": "0x2"}));
    let (first, second) = (first.unwrap(), second.unwrap());
    assert!(first.is_lasting && second.is_lasting);
    assert_ne!(first.key, second.key);

    // The name alone says nothing.
    let nameless = parse_disks(&[disk(&json!({"serial": null}))]);
    assert_eq!(nameless[0].identity(&nameless), None);
    let alone = parse_disks(&[disk(&json!({}))]);
    assert_eq!(alone[0].identity(&alone).unwrap().key, "SERIAL1");
}

#[test]
fn two_failing_disks_with_the_same_serial_number_are_two_problems() {
    let mut state = overview(30, 10);
    if let Some(reading) = &mut state.disks[0].health.reading {
        reading.verdict = Verdict::Failing;
    }
    let mut twin = state.disks[0].clone();
    twin.name = "sdy".to_owned();
    state.disks.push(twin);

    let problems = find(&state, &mut Memory::default());

    assert_eq!(problems.len(), 2);
    assert_ne!(problems[0].subject, problems[1].subject);
}

fn signatures(kinds: &[&str]) -> BTreeSet<String> {
    let found: Vec<_> = kinds.iter().map(|kind| json!({"type": kind})).collect();

    devices::parse_signatures(&json!({ "signatures": found }).to_string()).unwrap()
}

#[test]
fn contradicting_or_unreadable_signatures_stop_the_erasing() {
    for harmless in [
        &[][..],
        &["ext4"],
        &["vfat", "vfat"],
        &["gpt", "gpt", "PMBR"],
    ] {
        assert_eq!(
            devices::signature_refusal("sdx", &signatures(harmless)),
            None
        );
    }

    for (kinds, expected) in [
        (
            &["ext4", "zfs_member"][..],
            "a ZFS pool. Found on it: ext4, zfs_member.",
        ),
        (&["xfs", "ext4"], "Found on it: ext4, xfs."),
        (&["gpt", "ext4"], "Found on it: ext4, gpt."),
        (&["linux_raid_member"], "a RAID"),
    ] {
        let refusal = devices::signature_refusal("sdx", &signatures(kinds)).unwrap();
        assert!(refusal.contains(expected), "{refusal}");
    }

    for report in ["", "{}", "wipefs: error"] {
        assert!(devices::parse_signatures(report).is_err());
    }
}

#[test]
fn a_missing_pool_or_member_is_a_problem_once_it_had_time_to_mount() {
    let start = Instant::now();
    let after = |seconds| start + Duration::from_secs(seconds);
    let mut state = overview(30, 10);
    let mut lost = pool();
    lost.is_missing_redundancy_acknowledged = true;
    lost.members[0].is_mounted = false;
    state.pools.push(lost);
    let mut memory = Memory::default();

    assert_eq!(find_at(&state, &mut memory, start), []);
    assert_eq!(find_at(&state, &mut memory, after(120)), []);
    let problems = find_at(&state, &mut memory, after(180));
    assert_eq!(kinds(&problems), [ProblemKind::StorageMissing]);
    assert_eq!(problems[0].severity, Severity::Failed);
    assert_eq!(problems[0].subject, "/mnt/one");

    // A restart of the agent does not end it.
    let mut restarted = Memory::default();
    restarted.over_limit = memory.over_limit.clone();
    assert_eq!(find(&state, &mut restarted).len(), 1);

    state.pools[0].is_mounted = false;
    state.pools[0].is_missing = true;
    let subjects = |problems: Vec<Problem>| -> Vec<String> {
        problems
            .into_iter()
            .map(|problem| problem.subject)
            .collect()
    };
    assert_eq!(
        subjects(find_at(&state, &mut memory, after(200))),
        ["/mnt/one"]
    );
    assert_eq!(
        subjects(find_at(&state, &mut memory, after(400))),
        ["/mnt/one", "/mnt/pool"]
    );

    // A pool that fstab leaves off on purpose.
    state.pools[0].is_missing = false;
    assert_eq!(find_at(&state, &mut memory, after(500)), []);
}

#[test]
fn a_mount_that_was_only_late_starts_from_zero_the_next_time() {
    let start = Instant::now();
    let after = |seconds| start + Duration::from_secs(seconds);
    let mut state = overview(30, 10);
    let mut late = pool();
    late.is_missing_redundancy_acknowledged = true;
    late.is_mounted = false;
    late.is_missing = true;
    let mut mounted = late.clone();
    mounted.is_mounted = true;
    mounted.is_missing = false;
    let mut memory = Memory::default();

    for (seconds, pool) in [(0, &late), (120, &mounted), (240, &late), (360, &late)] {
        state.pools = vec![pool.clone()];
        assert_eq!(find_at(&state, &mut memory, after(seconds)), []);
    }
}

#[test]
fn a_raid_that_lacks_a_disk_is_a_problem_of_its_own() {
    let mut state = overview(30, 10);
    let mut degraded = pool();
    degraded.is_degraded = true;
    state.pools.push(degraded);
    state.degraded_raids.push(DegradedRaid {
        name: "md0".to_owned(),
        level: "raid1".to_owned(),
        missing_disks: 1,
    });

    let problems = find(&state, &mut Memory::default());

    assert_eq!(kinds(&problems), [ProblemKind::DiskHealth]);
    assert_eq!(problems[0].severity, Severity::Failed);
    assert_eq!(problems[0].subject, "md0");
}

#[test]
fn a_disk_that_keeps_silent_is_a_problem_until_it_answers() {
    let mut state = overview(30, 10);
    let mut memory = Memory::default();
    let mut found_after = |failed_reads: u32| {
        state.disks[0].health.failed_reads = failed_reads;
        kinds(&find(&state, &mut memory))
    };

    assert_eq!(found_after(1), []);
    assert_eq!(found_after(2), []);
    assert_eq!(found_after(3), [ProblemKind::DiskHealth]);
    // The count starts again with the agent.
    assert_eq!(found_after(1), [ProblemKind::DiskHealth]);
    assert_eq!(found_after(0), []);
}

#[test]
fn a_member_that_only_the_running_pool_has_is_noticed() {
    let entry = pool_entry(FSTAB);
    assert_eq!(mergerfs::member_difference(&entry, &running(FSTAB)), None);

    let more = FSTAB.replace("/mnt/one:", "/mnt/one:/mnt/three:");
    let difference = mergerfs::member_difference(&entry, &running(&more)).unwrap();
    assert!(difference.contains("Only in the running pool: /mnt/three."));

    let fewer = FSTAB.replace("/mnt/one:", "");
    let difference = mergerfs::member_difference(&entry, &running(&fewer)).unwrap();
    assert!(difference.contains("Only in fstab: /mnt/one."));

    let pattern = "/mnt/* /mnt/pool fuse.mergerfs allow_other 0 0\n";
    assert_eq!(
        mergerfs::member_difference(&pool_entry(pattern), &running(&more)),
        None
    );
}

#[test]
fn the_line_of_a_new_disk_is_escaped_and_checked_before_erasing() {
    let folder = TempDir::new().unwrap();
    let current = folder.path().join("fstab");
    std::fs::write(&current, "").unwrap();
    let path = "/mnt/with space/disk3";

    let line = fstab::disk_line("aaaa", path);
    assert_eq!(fstab::parse(&line)[0].mount_point, path);
    fstab::verify_format(&current, &fstab::append("", &line), path).unwrap();

    let broken = fstab::append("", "UUID=aaaa /mnt/with space/disk3 ext4 defaults 0 2");
    assert!(fstab::verify_format(&current, &broken, path).is_err());
}

#[test]
fn a_disk_that_is_gone_does_not_stop_changes_to_other_lines() {
    let folder = TempDir::new().unwrap();
    let current = folder.path().join("fstab");
    let candidate = folder.path().join("candidate");
    let gone = "UUID=11111111-2222-3333-4444-555555555555 /mnt ext4 defaults,nofail 0 2\n";
    std::fs::write(&current, gone).unwrap();

    std::fs::write(&candidate, format!("{gone}# more\n")).unwrap();
    fstab::verify(&current, &candidate).unwrap();

    std::fs::write(&candidate, format!("{gone}UUID=aaaa /mnt\n")).unwrap();
    assert!(fstab::verify(&current, &candidate).is_err());
}

#[test]
fn a_preparation_that_the_agent_did_not_finish_is_reported_once() {
    let folder = TempDir::new().unwrap();
    let database = Arc::new(Database::open(&folder.path().join("test.db")).unwrap());
    let actor = Actor {
        username: Some("alice".to_owned()),
        client_address: "192.0.2.1".to_owned(),
    };
    let session = Session {
        id: 1,
        username: "alice".to_owned(),
    };
    let preparation = Preparation {
        disk: "sdx".to_owned(),
        serial: "SERIAL1".to_owned(),
        mount_point: "/mnt/disk3".to_owned(),
        pool: None,
        step: PreparationStep::Format,
        is_finished: false,
        error: None,
        is_interrupted: false,
    };
    progress::save(&database.lock(), &actor, &preparation).unwrap();
    let start = || {
        let areas = Areas::new(Dependencies::new(Arc::clone(&database), folder.path()));
        let request = AreaRequest::Storage(Request::Overview);
        let Ok(AreaResponse::Storage(Response::Overview(overview))) =
            areas.handle(&actor, &session, request)
        else {
            panic!("expected an overview");
        };
        overview.preparation
    };

    let shown = start().unwrap();
    assert!(shown.is_finished && shown.is_interrupted);
    assert_eq!(shown.step, PreparationStep::Format);
    assert_eq!(start(), None);

    let entries = audit::list(&database.lock(), None, 0).unwrap().entries;
    assert_eq!(entries.len(), 1);
    assert_eq!(
        entries[0].target,
        "erase and prepare the disk sdx (SERIAL1)"
    );
    assert_eq!(entries[0].result, AuditResult::Failed);
    assert_eq!(entries[0].username.as_deref(), Some("alice"));
}
