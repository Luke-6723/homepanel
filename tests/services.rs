use homepanel_agent::areas::services::{access, change, list};
use homepanel_protocol::{
    AgentError,
    areas::services::{Startup, UnitKind},
};

#[test]
fn only_plain_names_of_units_that_can_be_changed_are_accepted() {
    for name in [
        "example.service",
        "example@one.service",
        "dev-disk\\x2dby.socket",
        "a.timer",
    ] {
        assert!(change::check_name(name).is_ok(), "{name}");
    }

    for name in [
        "",
        "-H.service",
        "--root=x.service",
        ".service",
        "../example.service",
        "a b.service",
        "*.service",
        "a.service\n",
        "example@.service",
        "example.mount",
        "example",
    ] {
        assert!(
            matches!(change::check_name(name), Err(AgentError::InvalidInput(_))),
            "{name}"
        );
    }
}

#[test]
fn a_unit_name_says_what_kind_it_is() {
    assert_eq!(list::kind_of("a.b.service"), UnitKind::Service);
    assert_eq!(list::kind_of("a.timer"), UnitKind::Timer);
    assert_eq!(list::kind_of("a.socket"), UnitKind::Socket);
    assert_eq!(list::kind_of("srv-data.mount"), UnitKind::Other);
}

#[test]
fn only_units_with_an_install_section_can_be_switched() {
    assert_eq!(list::to_startup("enabled-runtime"), Startup::Enabled);
    assert_eq!(list::to_startup("disabled"), Startup::Disabled);
    assert_eq!(list::to_startup("masked"), Startup::Masked);
    assert_eq!(list::to_startup("static"), Startup::Fixed);
    assert_eq!(list::to_startup("transient"), Startup::Fixed);
}

#[test]
fn a_process_is_traced_to_the_unit_that_must_not_stop() {
    let nothing: [&str; 0] = [];

    assert_eq!(
        access::units_in_cgroup("0::/system.slice/nginx.service\n"),
        ["nginx.service"]
    );
    assert_eq!(
        access::units_in_cgroup("0::/system.slice/docker-0a1b.scope\n"),
        ["containerd.service", "docker.service"]
    );
    assert_eq!(
        access::units_in_cgroup("0::/user.slice/user-1000.slice/user@1000.service/app.service\n"),
        nothing
    );
    assert_eq!(
        access::units_in_cgroup("0::/user.slice/user-1000.slice/session-3.scope\n"),
        nothing
    );
}
