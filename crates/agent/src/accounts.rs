use std::{ffi::CString, net::IpAddr};

use homepanel_protocol::Password;
use nix::unistd::{Group, User, getgrouplist};

use crate::pam;

const ADMIN_GROUP: &str = "sudo";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PasswordCheck {
    Accepted,
    WrongPassword,
    AccountUnavailable,
}

pub trait Accounts: Send + Sync {
    fn exists(&self, username: &str) -> bool;
    fn check_password(
        &self,
        username: &str,
        password: &Password,
        client_address: IpAddr,
    ) -> PasswordCheck;
    fn is_admin(&self, username: &str) -> bool;
}

pub struct LinuxAccounts;

impl Accounts for LinuxAccounts {
    fn exists(&self, username: &str) -> bool {
        matches!(User::from_name(username), Ok(Some(_)))
    }

    fn check_password(
        &self,
        username: &str,
        password: &Password,
        client_address: IpAddr,
    ) -> PasswordCheck {
        pam::check_password(username, password, client_address)
    }

    fn is_admin(&self, username: &str) -> bool {
        match is_in_group(username, ADMIN_GROUP) {
            Ok(is_member) => is_member,
            Err(error) => {
                tracing::error!("could not read group membership: {error}");
                false
            }
        }
    }
}

fn is_in_group(username: &str, group_name: &str) -> nix::Result<bool> {
    let Some(user) = User::from_name(username)? else {
        return Ok(false);
    };
    let Some(group) = Group::from_name(group_name)? else {
        return Ok(false);
    };
    let username = CString::new(user.name).map_err(|_| nix::Error::EINVAL)?;

    Ok(getgrouplist(&username, user.gid)?.contains(&group.gid))
}
