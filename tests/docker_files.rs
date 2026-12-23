#![allow(clippy::unwrap_used)]

use homepanel_agent::areas::docker::{
    dotenv,
    hidden_values::{HiddenValues, mask},
};

fn pairs(text: &str) -> Vec<(String, String)> {
    dotenv::read(text)
}

fn pair(name: &str, value: &str) -> (String, String) {
    (name.to_owned(), value.to_owned())
}

/// Each expected value is what `docker compose config` made of the same line.
#[test]
fn env_values_are_read_as_compose_reads_them() {
    for (line, expected) in [
        ("A=plain value # comment", "plain value"),
        ("A=a#b", "a#b"),
        ("export A=exp", "exp"),
        ("A = spaced", "spaced"),
        ("A: yaml", "yaml"),
        ("A=it's", "it's"),
        ("A=a\\nb", "a\\nb"),
        ("A=", ""),
        ("A=''", ""),
        ("A='multi\nline'", "multi\nline"),
        ("A='a\\'b'", "a'b"),
        ("A='a\\\\b'", "a\\\\b"),
        ("A='x' # c", "x"),
        (
            "A=\"dq \\$X \\\"q\\\" \\\\ \\n end\"",
            "dq $X \"q\" \\ \n end",
        ),
        ("A=\"a\\tb\\!c\"", "a\tb\\!c"),
    ] {
        assert_eq!(pairs(line), [pair("A", expected)], "{line}");
    }
}

#[test]
fn lines_that_are_not_understood_are_kept() {
    let text = "# note\n\nALONE\nA=1\nB='open\n";

    assert_eq!(pairs(text), [pair("A", "1")]);
    assert_eq!(dotenv::change(text, &[("A", "1")]), text);
}

#[test]
fn a_change_touches_only_its_own_line() {
    let text = "# the database\nUSER=alice   # admin\nPASS='old'\nGONE=1\n";

    let changed = dotenv::change(
        text,
        &[("USER", "alice"), ("PASS", "new"), ("ADDED", "a b")],
    );

    assert_eq!(
        changed,
        "# the database\nUSER=alice   # admin\nPASS=new\nADDED='a b'\n"
    );
}

#[test]
fn any_value_survives_being_written() {
    for value in [
        "",
        "plain",
        "a b",
        "it's",
        "$HOME",
        "${X}",
        "a\\",
        "\\n",
        "\"",
        "'\"$\\",
        "two\nlines",
        " led",
        "a #b",
        "#",
    ] {
        let written = dotenv::change("", &[("A", value)]);

        assert_eq!(pairs(&written), [pair("A", value)], "{written}");
    }
}

#[test]
fn a_repeated_name_is_written_once() {
    assert_eq!(pairs("A=1\nA=2\n"), [pair("A", "2")]);
    assert_eq!(dotenv::change("A=1\nA=2\n", &[("A", "3")]), "A=3\n");
}

#[test]
fn names_follow_the_rules_of_a_shell() {
    assert!(dotenv::is_name("DB_PASS2"));
    for name in ["", "2A", "A B", "A=B", "A\nB", "-A"] {
        assert!(!dotenv::is_name(name), "{name}");
    }
}

const COMPOSE: &str = r#"services:
  db:
    image: postgres
    environment:
      POSTGRES_PASSWORD: "hunter2hunter2"
      POSTGRES_DB: postgres
      FROM_FILE: ${DB_PASS}
      # old: hunter1hunter1
      LONG: |
        first: hunter3hunter3
    ports:
      - "5432:5432"
  app:
    environment:
    - TOKEN=hunter4hunter4
    - INHERITED
    command: serve --password hunter5hunter5
    env_file: app.env
x-env: &env {KEY: hunter6hunter6}
"#;

#[test]
fn the_page_shows_a_compose_file_without_its_values() {
    let (masked, has_hidden_values) = mask(COMPOSE);

    assert!(has_hidden_values);
    assert!(!masked.contains("hunter"), "{masked}");
    for shown in [
        "image: postgres",
        "POSTGRES_PASSWORD: (hidden)",
        "FROM_FILE: ${DB_PASS}",
        "- \"5432:5432\"",
        "- TOKEN=(hidden)",
        "- INHERITED",
        "env_file: app.env",
    ] {
        assert!(masked.contains(shown), "{shown} is missing in {masked}");
    }
}

#[test]
fn a_file_without_values_is_shown_as_it_is() {
    let text = "services:\n  web:\n    image: nginx\n    environment:\n";

    assert_eq!(mask(text), (text.to_owned(), false));
}

#[test]
fn messages_do_not_quote_values() {
    let hidden = HiddenValues::collect("app", &[COMPOSE], &["DB_PASS='s3cret word'\n"]);

    for message in [
        "invalid interpolation format.\nhunter2hunter2",
        "unknown anchor 'hunter6hunter6' referenced",
        "cannot use s3cret word",
        "+        first: hunter3hunter3",
    ] {
        let shown = hidden.hide(message);
        assert!(
            !shown.contains("hunter") && !shown.contains("s3cret"),
            "{shown}"
        );
        assert!(shown.contains("(hidden)"));
    }
}

#[test]
fn messages_keep_words_that_the_file_shows_anyway() {
    let hidden = HiddenValues::collect("app", &[COMPOSE], &[]);

    assert_eq!(hidden.hide("postgres Pulled"), "postgres Pulled");
}

#[test]
fn a_mistake_in_an_env_file_is_not_quoted() {
    let hidden = HiddenValues::default();

    assert_eq!(
        hidden.hide("failed to read /srv/app/.env: line 2: unterminated quoted value \"hunter2"),
        "failed to read /srv/app/.env: line 2 is not valid"
    );
    assert_eq!(
        hidden.hide("failed to read /srv/app/.env: Invalid template: \"${hunter2\""),
        "failed to read /srv/app/.env: it is not valid"
    );
}
