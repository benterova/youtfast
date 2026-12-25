//! Where a TV's Cast port and the Lounge service are. Fixed in the app; a test
//! puts its stand-in TV there, for its own thread only.

use std::net::IpAddr;

#[cfg(not(test))]
mod fixed {
    use super::IpAddr;

    pub fn cast_port() -> u16 {
        crate::castv2::PORT
    }

    pub fn lounge() -> String {
        crate::lounge::BASE.to_owned()
    }

    pub fn stand_in(_: IpAddr) -> bool {
        false
    }
}
#[cfg(not(test))]
pub use fixed::*;

#[cfg(test)]
mod moved {
    use super::IpAddr;
    use std::cell::RefCell;

    struct Place {
        cast_port: u16,
        lounge: String,
        found: Vec<crate::Device>,
    }

    thread_local! {
        static PLACE: RefCell<Option<Place>> = const { RefCell::new(None) };
    }

    fn with<T>(read: impl FnOnce(&Place) -> T) -> Option<T> {
        PLACE.with_borrow(|place| place.as_ref().map(read))
    }

    /// `found` is what a search of the network finds.
    pub fn put(cast_port: u16, lounge: &str, found: Vec<crate::Device>) {
        let lounge = lounge.to_owned();
        PLACE.set(Some(Place {
            cast_port,
            lounge,
            found,
        }));
    }

    pub fn cast_port() -> u16 {
        with(|place| place.cast_port).unwrap_or(crate::castv2::PORT)
    }

    pub fn lounge() -> String {
        with(|place| place.lounge.clone()).unwrap_or(crate::lounge::BASE.to_owned())
    }

    pub fn stand_in(host: IpAddr) -> bool {
        host.is_loopback() && with(|_| ()).is_some()
    }

    #[allow(dead_code)]
    pub fn found() -> Option<Vec<crate::Device>> {
        with(|place| place.found.clone())
    }
}
#[cfg(test)]
pub use moved::*;
