//! Discovery/invite events are *not* gameplay authority. No Steamworks API is linked here.
use super::lobby::Hello;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LobbyId(std::num::NonZeroU64);
impl LobbyId {
    pub fn from_platform(id: u64) -> Result<Self, &'static str> {
        std::num::NonZeroU64::new(id)
            .map(Self)
            .ok_or("zero lobby id")
    }
    pub fn get(self) -> u64 {
        self.0.get()
    }
}
/// Carries the port's compatibility tuple plus the source GameNetworkManager display fields.
/// 'vers' is the original game version, distinct from this port's own wire revision.
#[derive(Clone, Debug)]
pub struct Listing {
    pub id: LobbyId,
    pub name: String,
    pub vers: i32,
    pub tag: String,
    pub compatibility: Hello,
}
impl Listing {
    pub fn check(&self, local: &Hello) -> Result<(), &'static str> {
        if self.name.trim().is_empty()
            || self.name.len() > 128
            || self.tag.len() > 128
            || self
                .name
                .chars()
                .chain(self.tag.chars())
                .any(char::is_control)
        {
            return Err("invalid listing");
        }
        if self.vers != 81 {
            return Err("original game version mismatch");
        }
        if &self.compatibility != local {
            return Err("port compatibility mismatch");
        }
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Invite {
    RunningGame(LobbyId),
    ColdLaunch(LobbyId),
}
impl Invite {
    /// Consume only a recognized launch argument pair. Never run arbitrary text or open remote URLs.
    pub fn from_launch_args(args: &[String]) -> Result<Option<Self>, &'static str> {
        let mut matches = args
            .iter()
            .enumerate()
            .filter(|(_, a)| a.as_str() == "+connect_lobby");
        let Some((i, _)) = matches.next() else {
            return Ok(None);
        };
        if matches.next().is_some() {
            return Err("duplicate invite");
        }
        let raw = args.get(i + 1).ok_or("missing lobby id")?;
        if raw.is_empty() || raw.len() > 20 || !raw.bytes().all(|b| b.is_ascii_digit()) {
            return Err("bad lobby id");
        }
        Ok(Some(Self::ColdLaunch(LobbyId::from_platform(
            raw.parse().map_err(|_| "invalid lobby id")?,
        )?)))
    }
    pub fn id(&self) -> LobbyId {
        match self {
            Self::ColdLaunch(k) | Self::RunningGame(k) => *k,
        }
    }
}
/// Implement against an entitled application in an embedding client, not the authority.
/// Membership must be verified by the provider before a transport channel is opened.
pub trait Directory {
    type Error;
    fn create_friends_only(
        &mut self,
        display_name: &str,
        tag: &str,
        compatible: &Hello,
    ) -> Result<LobbyId, Self::Error>;
    fn open_invite_overlay(&mut self, own_lobby: LobbyId) -> Result<(), Self::Error>;
    fn next_invite(&mut self) -> Option<Invite>;
    fn fetch_listing(&mut self, lobby: LobbyId) -> Result<Listing, Self::Error>;
    fn join_as_member(&mut self, lobby: LobbyId) -> Result<(), Self::Error>;
    fn leave(&mut self, lobby: LobbyId) -> Result<(), Self::Error>;
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn callbacks_are_not_connections() {
        let id = LobbyId::from_platform(517).unwrap();
        assert_eq!(
            Invite::from_launch_args(&["+connect_lobby".into(), "517".into()]).unwrap(),
            Some(Invite::ColdLaunch(id))
        );
        assert_eq!(Invite::RunningGame(id).id(), id);
        for s in ["0", "-3", "localhost", "4;echo", "18446744073709551616"] {
            assert!(Invite::from_launch_args(&["+connect_lobby".into(), s.into()]).is_err());
        }
        assert!(Invite::from_launch_args(&[
            "+connect_lobby".into(),
            "4".into(),
            "+connect_lobby".into(),
            "4".into()
        ])
        .is_err());
        let c = Hello::stock(139);
        let mut listing = Listing {
            id,
            name: "Crew".into(),
            tag: "private".into(),
            vers: 81,
            compatibility: c.clone(),
        };
        assert!(listing.check(&c).is_ok());
        assert!(listing.check(&Hello::stock(141)).is_err());
        listing.vers = 80;
        assert!(listing.check(&c).is_err());
    }
}
