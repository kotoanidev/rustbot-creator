//! Stores bot tokens and other secrets in the OS keyring (D-020): the Secret Service on
//! Linux (KDE Wallet or GNOME Keyring), never a project file or git.
//!
//! Entries live under the service [`SERVICE`], named after what they hold, e.g.
//! `<project id>/discord-token` (D-050).

use uuid::Uuid;

/// The keyring service of every entry: the app id (D-061).
pub const SERVICE: &str = "io.github.kotoanidev.RustBotCreator";

/// Why the keyring could not be used.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// No keyring answered when this program first asked for one, e.g. because no Secret
    /// Service runs. It is asked again only once the program is started again.
    #[error("no system keyring answers: {0}")]
    Missing(String),
    /// The keyring stays locked, e.g. because the user refused to unlock it.
    #[error("the system keyring is locked: {0}")]
    Locked(String),
    /// Anything else.
    #[error("the system keyring: {0}")]
    Other(#[source] keyring::Error),
}

impl From<keyring::Error> for Error {
    fn from(error: keyring::Error) -> Self {
        match error {
            // Says only that there is no store. Why is in the store's status.
            keyring::Error::NoDefaultStore => Self::Missing(
                keyring::Entry::store_status()
                    .as_ref()
                    .err()
                    .unwrap_or(&error)
                    .to_string(),
            ),
            keyring::Error::NoStorageAccess(why) => Self::Locked(why.to_string()),
            _ => Self::Other(error),
        }
    }
}

fn bot_token_entry(project: Uuid) -> Result<keyring::Entry, Error> {
    Ok(keyring::Entry::new(
        SERVICE,
        &format!("{project}/discord-token"),
    )?)
}

/// The project's bot token, or `None` if none is stored.
///
/// # Errors
/// The keyring could not be used.
pub fn bot_token(project: Uuid) -> Result<Option<String>, Error> {
    match bot_token_entry(project)?.get_password() {
        Ok(token) => Ok(Some(token)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Stores the project's bot token, replacing any stored one. Surrounding whitespace from
/// pasting is dropped.
///
/// # Errors
/// The keyring could not be used.
pub fn set_bot_token(project: Uuid, token: &str) -> Result<(), Error> {
    Ok(bot_token_entry(project)?.set_password(token.trim())?)
}

/// Forgets the project's bot token. Nothing stored is not an error.
///
/// # Errors
/// The keyring could not be used.
pub fn delete_bot_token(project: Uuid) -> Result<(), Error> {
    match bot_token_entry(project)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e.into()),
    }
}

fn github_token_entry() -> Result<keyring::Entry, Error> {
    Ok(keyring::Entry::new(SERVICE, "github/token")?)
}

/// The GitHub token of the device flow (D-021, D-180), or `None` when not connected.
///
/// # Errors
/// The keyring could not be used.
pub fn github_token() -> Result<Option<String>, Error> {
    match github_token_entry()?.get_password() {
        Ok(token) => Ok(Some(token)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Stores the GitHub token, replacing any stored one.
///
/// # Errors
/// The keyring could not be used.
pub fn set_github_token(token: &str) -> Result<(), Error> {
    Ok(github_token_entry()?.set_password(token)?)
}

/// Forgets the GitHub token. Nothing stored is not an error.
///
/// # Errors
/// The keyring could not be used.
pub fn delete_github_token() -> Result<(), Error> {
    match github_token_entry()?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e.into()),
    }
}

fn cloud_session_entry() -> Result<keyring::Entry, Error> {
    Ok(keyring::Entry::new(SERVICE, "cloud/session")?)
}

/// The RustBot Cloud session (D-160), or `None` when signed out.
///
/// # Errors
/// The keyring could not be used.
pub fn cloud_session() -> Result<Option<String>, Error> {
    match cloud_session_entry()?.get_password() {
        Ok(session) => Ok(Some(session)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Stores the RustBot Cloud session, replacing any stored one.
///
/// # Errors
/// The keyring could not be used.
pub fn set_cloud_session(session: &str) -> Result<(), Error> {
    Ok(cloud_session_entry()?.set_password(session)?)
}

/// Forgets the RustBot Cloud session. Nothing stored is not an error.
///
/// # Errors
/// The keyring could not be used.
pub fn delete_cloud_session() -> Result<(), Error> {
    match cloud_session_entry()?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::Error;

    /// Why there is no keyring is told apart from one that is only locked, which the user
    /// can do something about at once.
    #[test]
    fn errors_say_what_is_wrong() {
        let missing = Error::from(keyring::Error::NoDefaultStore);
        assert!(matches!(missing, Error::Missing(_)), "{missing}");
        let refused = keyring::Error::NoStorageAccess("prompt dismissed".into());
        assert!(matches!(Error::from(refused), Error::Locked(_)));
        let broken = keyring::Error::PlatformFailure("no answer".into());
        assert!(matches!(Error::from(broken), Error::Other(_)));
    }
}
