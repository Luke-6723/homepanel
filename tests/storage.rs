#![allow(clippy::unwrap_used)]

use homepanel_agent::{
    areas::storage::{
        devices::{self, Scope, Usage},
        findings::{self, OverLimit},
        fstab,
        health::{self, Answer},
        inventory,
        mergerfs::{self, Settings},
    },
    thresholds::Thresholds,
};
use homepanel_protocol::{
    Problem, ProblemKind, Severity,
    areas::storage::{Disk, Filesystem, Health, Member, Overview, Pool, Reading, Space, Verdict},
};
use serde_json::{Value, json};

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
        preparation: None,
        can_read_health: true,
    }
}

fn find(overview: &Overview, over_limit: &mut OverLimit) -> Vec<Problem> {
    let limits = Thresholds {
        disk_used_percent: 90,
        disk_celsius: 50,
        ..Thresholds::default()
    };

    findings::find(overview, limits, over_limit)
}

fn kinds(problems: &[Problem]) -> Vec<ProblemKind> {
    problems.iter().map(|problem| problem.kind).collect()
}

#[test]
fn a_reading_around_its_limit_does_not_flap() {
    let mut over = OverLimit::new();
    let mut kinds_at = |celsius, used| kinds(&find(&overview(celsius, used), &mut over));
    let both = [ProblemKind::Temperature, ProblemKind::DiskSpace];

    assert_eq!(kinds_at(49, 89), []);
    assert_eq!(kinds_at(50, 90), both);
    assert_eq!(kinds_at(48, 89), both);
    assert_eq!(kinds_at(47, 88), []);
    assert_eq!(kinds_at(49, 89), []);
}

#[test]
fn a_full_filesystem_that_stops_answering_is_still_a_problem() {
    let mut over = OverLimit::new();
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
    let mut over = OverLimit::new();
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

#[test]
fn a_pool_reports_missing_redundancy_and_its_own_space_instead_of_its_members() {
    let mut state = overview(30, 95);
    let mut over = OverLimit::new();
    state.pools.push(Pool {
        mount_point: "/mnt/pool".to_owned(),
        is_mounted: true,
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
        is_missing_redundancy_acknowledged: false,
        read_only_reason: None,
    });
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
