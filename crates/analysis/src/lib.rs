use std::{fmt, num::ParseIntError, str::FromStr};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SessionId(u64);

impl fmt::Display for SessionId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

impl FromStr for SessionId {
    type Err = ParseIntError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        value.parse().map(Self)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CreateError {
    ActiveSession,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DisposeError {
    NoActiveSession,
    SessionMismatch,
}

struct Session {
    id: SessionId,
}

pub struct SessionOwner {
    session: Option<Session>,
    next_session_number: u64,
}

impl SessionOwner {
    pub fn new() -> Self {
        Self {
            session: None,
            next_session_number: 1,
        }
    }

    pub fn create(&mut self) -> Result<SessionId, CreateError> {
        if self.session.is_some() {
            return Err(CreateError::ActiveSession);
        }

        let id = SessionId(self.next_session_number);
        self.next_session_number = self
            .next_session_number
            .checked_add(1)
            .expect("session ID space exhausted");
        self.session = Some(Session { id });
        Ok(id)
    }

    pub fn dispose(&mut self, id: SessionId) -> Result<(), DisposeError> {
        match &self.session {
            None => Err(DisposeError::NoActiveSession),
            Some(session) if session.id != id => Err(DisposeError::SessionMismatch),
            Some(_) => {
                self.session = None;
                Ok(())
            }
        }
    }
}

impl Default for SessionOwner {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::{CreateError, DisposeError, SessionOwner};

    #[test]
    fn creates_and_disposes_a_session() {
        let mut owner = SessionOwner::new();
        let id = owner.create().unwrap();

        assert_eq!(owner.dispose(id), Ok(()));
        assert_eq!(owner.dispose(id), Err(DisposeError::NoActiveSession));
    }

    #[test]
    fn duplicate_create_preserves_the_original_session() {
        let mut owner = SessionOwner::new();
        let id = owner.create().unwrap();

        assert_eq!(owner.create(), Err(CreateError::ActiveSession));
        assert_eq!(owner.dispose(id), Ok(()));
    }

    #[test]
    fn dispose_without_a_session_is_rejected() {
        let mut owner = SessionOwner::new();
        let id = "1".parse().unwrap();

        assert_eq!(owner.dispose(id), Err(DisposeError::NoActiveSession));
    }

    #[test]
    fn mismatched_dispose_preserves_the_active_session() {
        let mut owner = SessionOwner::new();
        let id = owner.create().unwrap();

        assert_eq!(
            owner.dispose("999".parse().unwrap()),
            Err(DisposeError::SessionMismatch)
        );
        assert_eq!(owner.dispose(id), Ok(()));
    }

    #[test]
    fn recreation_uses_a_new_id_and_rejects_stale_dispose() {
        let mut owner = SessionOwner::new();
        let first_id = owner.create().unwrap();
        owner.dispose(first_id).unwrap();
        let second_id = owner.create().unwrap();

        assert_ne!(first_id, second_id);
        assert_eq!(owner.dispose(first_id), Err(DisposeError::SessionMismatch));
        assert_eq!(owner.dispose(second_id), Ok(()));
    }
}
