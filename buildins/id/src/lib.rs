use std::{
    ffi::{OsStr, OsString},
    io,
};

pub struct Identity {
    account: Option<uzers::User>,
    pub uid: u32,
    pub euid: u32,
    pub gid: u32,
    pub egid: u32,
}

impl Identity {
    /// # Errors
    /// Returns an error when the requested account cannot be resolved.
    pub fn resolve(name: Option<&OsStr>) -> io::Result<Self> {
        let Some(name) = name else {
            return Ok(Self {
                account: None,
                uid: uzers::get_current_uid(),
                euid: uzers::get_effective_uid(),
                gid: uzers::get_current_gid(),
                egid: uzers::get_effective_gid(),
            });
        };
        let account = uzers::get_user_by_name(name)
            .or_else(|| name.to_str()?.parse().ok().and_then(uzers::get_user_by_uid))
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    format!("{}: no such user", name.display()),
                )
            })?;
        let uid = account.uid();
        let gid = account.primary_group_id();
        Ok(Self {
            account: Some(account),
            uid,
            euid: uid,
            gid,
            egid: gid,
        })
    }

    /// # Errors
    /// Returns an error when the operating system cannot enumerate group memberships.
    pub fn group_ids(&self) -> io::Result<Vec<u32>> {
        let supplementary = self.supplementary_groups()?;
        let mut groups = Vec::new();
        for group in [self.gid, self.egid].into_iter().chain(supplementary) {
            if !groups.contains(&group) {
                groups.push(group);
            }
        }
        Ok(groups)
    }

    #[cfg(target_os = "macos")]
    fn supplementary_groups(&self) -> io::Result<Vec<u32>> {
        use uucore::entries::{Locate, Passwd};
        let account = self
            .account
            .as_ref()
            .and_then(|user| user.name().to_str())
            .map_or_else(|| Passwd::locate(self.uid), Passwd::locate);
        match account {
            Ok(user) => Ok(user.belongs_to()),
            Err(error) if self.account.is_none() && error.kind() == io::ErrorKind::NotFound => {
                process_groups()
            }
            Err(error) => Err(error),
        }
    }

    #[cfg(not(target_os = "macos"))]
    fn supplementary_groups(&self) -> io::Result<Vec<u32>> {
        self.account
            .as_ref()
            .map_or_else(process_groups, account_groups)
    }
}

fn process_groups() -> io::Result<Vec<u32>> {
    Ok(rustix::process::getgroups()?
        .iter()
        .map(|g| g.as_raw())
        .collect())
}

#[cfg(target_os = "linux")]
fn account_groups(user: &uzers::User) -> io::Result<Vec<u32>> {
    use nix::unistd::{Gid, getgrouplist};
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let name = CString::new(user.name().as_bytes())?;
    Ok(getgrouplist(&name, Gid::from_raw(user.primary_group_id()))?
        .iter()
        .map(|gid| gid.as_raw())
        .collect())
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn account_groups(user: &uzers::User) -> io::Result<Vec<u32>> {
    uzers::get_user_groups(user.name(), user.primary_group_id())
        .map(|groups| groups.iter().map(uzers::Group::gid).collect())
        .ok_or_else(|| {
            io::Error::other(format!(
                "cannot enumerate groups for {}",
                user.name().display()
            ))
        })
}

#[must_use]
pub fn user_name(id: u32) -> Option<OsString> {
    uzers::get_user_by_uid(id).map(|user| user.name().to_owned())
}

#[must_use]
pub fn group_name(id: u32) -> Option<OsString> {
    uzers::get_group_by_gid(id).map(|group| group.name().to_owned())
}

cli_schema::export_cli!(id);
