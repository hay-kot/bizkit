//! Request guards that need no HTTP: a bounded keyed rate limiter and the
//! client-address rule. Ported from ktrlr cloud's `guard.rs`.

use std::hash::BuildHasher as _;
use std::net::{IpAddr, Ipv6Addr};
use std::sync::Mutex;
use std::time::Duration;

use crate::time::UnixMillis;

/// An address range from `trusted_proxies`: a CIDR, or one address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Prefix {
    addr: IpAddr,
    bits: u8,
}

impl Prefix {
    /// Parses `address/bits` or a bare address.
    ///
    /// # Errors
    ///
    /// A reason when the text isn't an address, or its prefix length is out
    /// of range.
    pub fn parse(text: &str) -> Result<Self, String> {
        let text = text.trim();
        let (address, bits) = match text.split_once('/') {
            Some((address, bits)) => (address, Some(bits)),
            None => (text, None),
        };
        let addr = unmap(address.parse::<IpAddr>().map_err(|_| "not an IP address".to_owned())?);
        let max: u8 = if addr.is_ipv4() { 32 } else { 128 };
        let bits = match bits {
            None => max,
            Some(bits) => bits
                .parse::<u8>()
                .ok()
                .filter(|bits| *bits <= max)
                .ok_or_else(|| format!("the prefix length must be a number from 0 to {max}"))?,
        };
        Ok(Self { addr, bits })
    }

    /// True when `addr` falls in the range. A v4-mapped v6 address counts as
    /// its v4 address.
    #[must_use]
    pub fn contains(&self, addr: IpAddr) -> bool {
        match (self.addr, unmap(addr)) {
            (IpAddr::V4(net), IpAddr::V4(candidate)) => {
                let mask = u32::MAX.checked_shl(32 - u32::from(self.bits)).unwrap_or(0);
                u32::from(net) & mask == u32::from(candidate) & mask
            }
            (IpAddr::V6(net), IpAddr::V6(candidate)) => {
                let mask = u128::MAX.checked_shl(128 - u32::from(self.bits)).unwrap_or(0);
                u128::from(net) & mask == u128::from(candidate) & mask
            }
            (IpAddr::V4(_), IpAddr::V6(_)) | (IpAddr::V6(_), IpAddr::V4(_)) => false,
        }
    }
}

fn unmap(addr: IpAddr) -> IpAddr {
    match addr {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(addr, IpAddr::V4),
        IpAddr::V4(_) => addr,
    }
}

/// The client behind a request.
///
/// When the peer is a trusted proxy, walks `X-Forwarded-For` from the right
/// and takes the first entry that is not one; a bad entry stops the walk at
/// the peer. With no trusted proxies the header is ignored.
pub fn client_ip<'a>(
    peer: IpAddr,
    forwarded_for: impl IntoIterator<Item = &'a str>,
    trusted: &[Prefix],
) -> IpAddr {
    let peer = unmap(peer);
    let is_trusted = |addr: IpAddr| trusted.iter().any(|prefix| prefix.contains(addr));
    if !is_trusted(peer) {
        return peer;
    }
    let entries: Vec<&str> = forwarded_for.into_iter().flat_map(|value| value.split(',')).collect();
    for entry in entries.iter().rev() {
        let Ok(addr) = entry.trim().parse::<IpAddr>() else {
            return peer;
        };
        let addr = unmap(addr);
        if !is_trusted(addr) {
            return addr;
        }
    }
    peer
}

/// The key a per-client limit counts an address under. An IPv6 host usually
/// holds a whole /64 and can send from any address in it, so IPv6 counts by
/// its /64.
#[must_use]
pub fn limit_key(addr: IpAddr) -> String {
    match unmap(addr) {
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(v6) => {
            let net = Ipv6Addr::from(u128::from(v6) & (u128::MAX << 64));
            format!("{net}/64")
        }
    }
}

/// A keyed token bucket that admits `count` events per `window`.
///
/// It keeps a fixed array of buckets. A key hashes to one bucket with a per-process
/// random seed, and keys that land on the same bucket share it. A flood of
/// distinct keys can then only make some limits stricter: it never grows
/// memory and never hands a fresh, full bucket to a key that spent its own,
/// as evicting the oldest key from a bounded map would.
///
/// Tokens are counted in units of `1 / count` of an event so the math stays
/// in integers: an event costs `window_ms`, and each elapsed millisecond
/// refills `count`.
#[derive(Debug)]
pub struct Limiter {
    count: u64,
    window_ms: u64,
    hasher: std::hash::RandomState,
    buckets: Mutex<Vec<Bucket>>,
}

#[derive(Debug, Clone, Copy)]
struct Bucket {
    tokens: u64,
    at: i64,
}

/// With a few hundred live keys per limiter, two of them share a bucket
/// rarely; each bucket is 16 bytes.
const SLOTS: usize = 16_384;

impl Limiter {
    /// A limiter that admits `count` events per `window` per key.
    #[must_use]
    pub fn new(count: u32, window: Duration) -> Self {
        Self::with_slots(count, window, SLOTS)
    }

    fn with_slots(count: u32, window: Duration, slots: usize) -> Self {
        let count = u64::from(count.max(1));
        let window_ms = u64::try_from(window.as_millis()).unwrap_or(u64::MAX).max(1);
        // `at: i64::MIN` reads as idle forever, so the first use finds the bucket full.
        let full = Bucket { tokens: capacity(count, window_ms), at: i64::MIN };
        Self {
            count,
            window_ms,
            hasher: std::hash::RandomState::new(),
            buckets: Mutex::new(vec![full; slots.max(1)]),
        }
    }

    fn slot(&self, key: &str, slots: usize) -> usize {
        let slots = u64::try_from(slots).unwrap_or(u64::MAX).max(1);
        usize::try_from(self.hasher.hash_one(key) % slots).unwrap_or(0)
    }

    /// `Ok` when `key` may go ahead at `now`. Otherwise the whole seconds, at
    /// least one, until it may: the value for `Retry-After`. A refused call
    /// spends nothing.
    ///
    /// # Errors
    ///
    /// The seconds to wait.
    pub fn allow(&self, key: &str, now: UnixMillis) -> Result<(), u32> {
        let mut buckets = self.buckets.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let slot = self.slot(key, buckets.len());
        let Some(bucket) = buckets.get_mut(slot) else { return Ok(()) };
        let outcome = self.take(bucket, now);
        drop(buckets);
        outcome
    }

    fn take(&self, bucket: &mut Bucket, now: UnixMillis) -> Result<(), u32> {
        let idle = u64::try_from(now.0.saturating_sub(bucket.at)).unwrap_or(0);
        let refilled = bucket.tokens.saturating_add(idle.saturating_mul(self.count));
        let tokens = refilled.min(capacity(self.count, self.window_ms));
        if tokens >= self.window_ms {
            bucket.tokens = tokens - self.window_ms;
            bucket.at = now.0;
            return Ok(());
        }
        let wait_ms = (self.window_ms - tokens).div_ceil(self.count);
        Err(u32::try_from(wait_ms.div_ceil(1000).max(1)).unwrap_or(u32::MAX))
    }
}

/// The limits core applies itself. Modules make their own [`Limiter`]s the
/// same way, and read the key from [`crate::Platform::client_key`].
#[derive(Debug)]
pub struct Limits {
    /// `/auth/google/start`: 20 a minute per client.
    pub sign_in_start: Limiter,
    /// `/auth/google/callback`: 20 a minute per client.
    pub sign_in_callback: Limiter,
    /// `invites.preview` and `invites.accept` together: 10 a minute per client.
    pub invites: Limiter,
    /// `/auth/email/start`: 10 a minute per client.
    pub email_start: Limiter,
    /// The mail an address gets, keyed `email:<address>`: 5 per 15 minutes.
    pub email_start_per_email: Limiter,
    /// `/auth/email/verify`: 20 a minute per client.
    pub email_verify: Limiter,
}

impl Default for Limits {
    fn default() -> Self {
        let per_minute = |count| Limiter::new(count, Duration::from_secs(60));
        Self {
            sign_in_start: per_minute(20),
            sign_in_callback: per_minute(20),
            invites: per_minute(10),
            email_start: per_minute(10),
            email_start_per_email: Limiter::new(5, Duration::from_mins(15)),
            email_verify: per_minute(20),
        }
    }
}

const fn capacity(count: u64, window_ms: u64) -> u64 {
    count.saturating_mul(window_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    fn ms(n: i64) -> UnixMillis {
        UnixMillis(n)
    }

    #[test]
    fn prefixes_parse_addresses_and_cidrs() {
        let net = Prefix::parse("10.1.0.0/16").unwrap();
        assert!(net.contains(ip("10.1.200.3")), "inside");
        assert!(!net.contains(ip("10.2.0.1")), "outside");
        assert!(net.contains(ip("::ffff:10.1.0.9")), "a v4-mapped address is its v4 address");
        let one = Prefix::parse("192.168.1.5").unwrap();
        assert!(one.contains(ip("192.168.1.5")) && !one.contains(ip("192.168.1.6")), "one host");
        assert!(Prefix::parse("fd00::/8").unwrap().contains(ip("fd12::1")), "v6");
        assert!(Prefix::parse("0.0.0.0/0").unwrap().contains(ip("8.8.8.8")), "everything");
        for bad in ["10.0.0.0/33", "fd00::/129", "proxy", "10.0.0.0/x", ""] {
            assert!(Prefix::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn forwarded_for_counts_only_behind_a_trusted_proxy() {
        let proxies = [Prefix::parse("10.0.0.0/8").unwrap()];
        let xff = ["1.2.3.4, 10.0.0.7", "10.0.0.8"];
        assert_eq!(client_ip(ip("10.0.0.9"), xff, &proxies), ip("1.2.3.4"), "from the right");
        assert_eq!(
            client_ip(ip("5.6.7.8"), xff, &proxies),
            ip("5.6.7.8"),
            "an untrusted peer cannot name its own address"
        );
        assert_eq!(client_ip(ip("10.0.0.9"), xff, &[]), ip("10.0.0.9"), "no proxies, no header");
        assert_eq!(
            client_ip(ip("10.0.0.9"), ["9.9.9.9, junk, 10.0.0.1"], &proxies),
            ip("10.0.0.9"),
            "a bad entry stops at the peer"
        );
        assert_eq!(client_ip(ip("10.0.0.9"), [], &proxies), ip("10.0.0.9"), "no header");
    }

    #[test]
    fn ipv6_counts_by_its_64() {
        assert_eq!(
            limit_key(ip("2001:db8:1:2:aaaa::1")),
            limit_key(ip("2001:db8:1:2:bbbb::9")),
            "same /64"
        );
        assert_ne!(limit_key(ip("2001:db8:1:2::1")), limit_key(ip("2001:db8:1:3::1")), "other /64");
        assert_eq!(limit_key(ip("::ffff:1.2.3.4")), "1.2.3.4", "mapped");
    }

    #[test]
    fn the_limiter_refills_over_its_window_and_keys_are_separate() {
        let limiter = Limiter::new(3, Duration::from_secs(60));
        for _ in 0..3 {
            limiter.allow("a", ms(0)).unwrap();
        }
        assert_eq!(limiter.allow("a", ms(0)), Err(20), "one token comes back every 20s");
        assert_eq!(limiter.allow("a", ms(19_500)), Err(1), "Retry-After rounds up");
        let other = (0..1000)
            .map(|n| format!("b{n}"))
            .find(|key| limiter.slot(key, SLOTS) != limiter.slot("a", SLOTS))
            .unwrap();
        limiter.allow(&other, ms(0)).unwrap();
        limiter.allow("a", ms(20_000)).unwrap();
        assert!(limiter.allow("a", ms(20_000)).is_err(), "spent again");
        for _ in 0..3 {
            limiter.allow("a", ms(200_000)).unwrap();
        }
    }

    #[test]
    fn a_flood_of_other_keys_never_refills_a_spent_bucket() {
        let limiter = Limiter::with_slots(1, Duration::from_secs(60), 64);
        limiter.allow("victim", ms(0)).unwrap();
        for n in 0..10_000 {
            let _spent = limiter.allow(&format!("flood-{n}"), ms(1));
        }
        assert!(limiter.allow("victim", ms(2)).is_err(), "the victim's bucket is still spent");
        assert_eq!(limiter.buckets.lock().unwrap().len(), 64, "memory stays fixed");
    }
}
