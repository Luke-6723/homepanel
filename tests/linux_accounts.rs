#![allow(clippy::unwrap_used)]

use homepanel_agent::accounts::{Accounts, LinuxAccounts, PasswordCheck};
use homepanel_protocol::Password;

const NO_SUCH_USER: &str = "homepanel-no-such-user";

/// Goes through the real libpam, including its password prompt.
#[test]
fn pam_refuses_an_unknown_user_and_a_name_it_cannot_take() {
    let password = Password::new("wrong".to_owned());

    for username in [NO_SUCH_USER, "null\0byte"] {
        let result =
            LinuxAccounts.check_password(username, &password, "192.0.2.1".parse().unwrap());
        assert_eq!(result, PasswordCheck::WrongPassword);
    }
}

#[test]
fn accounts_outside_the_sudo_group_are_not_admins() {
    assert!(LinuxAccounts.exists("nobody"));
    assert!(!LinuxAccounts.exists(NO_SUCH_USER));
    assert!(!LinuxAccounts.is_admin("nobody"));
    assert!(!LinuxAccounts.is_admin(NO_SUCH_USER));
}
