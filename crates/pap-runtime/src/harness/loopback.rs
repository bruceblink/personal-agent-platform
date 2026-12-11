//! Bounded, read-only Linux routing-netlink observation of a fixed
//! loopback-only synthetic network. No arbitrary netlink message API,
//! namespace creation, network mutation, socket transfer or launch token.
//! The trusted supervisor owns the namespace and prevents later mutation.
//! Existing socket/FD, credentials, seccomp and complete resource proofs
//! remain separate. No network access beyond this observation is authorized.
use super::namespace::{NamespaceError, NamespaceSnapshot, SupervisorScope};
use rustix::event::{poll, PollFd, PollFlags, Timespec};
use rustix::io::Errno;
use rustix::net::{
    bind, getsockname, netlink::SocketAddrNetlink, recvfrom, sendto, socket_with, AddressFamily,
    RecvFlags, SendFlags, SocketFlags, SocketType,
};
use std::{
    io,
    time::{Duration, Instant},
};

const MAX_DATAGRAM: usize = 32 * 1024;
const MAX_TOTAL: usize = 64 * 1024;
const MAX_MESSAGES: usize = 128;
const BUDGET: Duration = Duration::from_secs(2);
const HEADER: usize = 16;
const V4: [u8; 4] = [127, 0, 0, 1];
const V6: [u8; 16] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1];
const REQUEST_DUMP: u16 = 0x301;
const MULTI: u16 = 2;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LoopbackError {
    Namespace(NamespaceError),
    InvalidMessage,
    InterruptedDump,
    BudgetExceeded,
    UnexpectedInterface,
    UnexpectedAddress,
    UnexpectedRoute,
    UnexpectedRule,
    MissingLoopback,
    ScopeChanged,
    Io(io::ErrorKind),
}
impl From<Errno> for LoopbackError {
    fn from(e: Errno) -> Self {
        Self::Io(io::Error::from_raw_os_error(e.raw_os_error()).kind())
    }
}
impl From<NamespaceError> for LoopbackError {
    fn from(e: NamespaceError) -> Self {
        Self::Namespace(e)
    }
}

fn invalid() -> LoopbackError {
    LoopbackError::InvalidMessage
}
fn u16_at(bytes: &[u8], offset: usize) -> Result<u16, LoopbackError> {
    Ok(u16::from_ne_bytes(
        bytes
            .get(offset..offset + 2)
            .ok_or_else(invalid)?
            .try_into()
            .map_err(|_| invalid())?,
    ))
}
fn u32_at(bytes: &[u8], offset: usize) -> Result<u32, LoopbackError> {
    Ok(u32::from_ne_bytes(
        bytes
            .get(offset..offset + 4)
            .ok_or_else(invalid)?
            .try_into()
            .map_err(|_| invalid())?,
    ))
}
fn aligned(n: usize) -> Result<usize, LoopbackError> {
    n.checked_add(3).map(|x| x & !3).ok_or_else(invalid)
}

// Only fixed dump kinds can be constructed. No writes (RTM_NEW*, DEL*) or
// arbitrary caller data are ever sent to the kernel.
#[derive(Clone, Copy)]
enum Dump {
    Links,
    Addresses,
    Routes,
    RulesV4,
    RulesV6,
}
impl Dump {
    fn fields(self) -> (u16, u16, usize) {
        match self {
            Self::Links => (18, 16, 16),
            Self::Addresses => (22, 20, 8),
            Self::Routes => (26, 24, 12),
            Self::RulesV4 | Self::RulesV6 => (34, 32, 12),
        }
    }
}

fn attrs(
    mut bytes: &[u8],
    mut visit: impl FnMut(u16, &[u8]) -> Result<(), LoopbackError>,
) -> Result<(), LoopbackError> {
    let mut n = 0;
    while !bytes.is_empty() {
        if bytes.len() < 4 || n >= MAX_MESSAGES {
            return Err(invalid());
        }
        let len = usize::from(u16_at(bytes, 0)?);
        let kind = u16_at(bytes, 2)?;
        if len < 4 || len > bytes.len() {
            return Err(invalid());
        }
        visit(kind, &bytes[4..len])?;
        bytes = bytes.get(aligned(len)?..).ok_or_else(invalid)?;
        n += 1;
    }
    Ok(())
}

fn single<T>(slot: &mut Option<T>, value: T) -> Result<(), LoopbackError> {
    if slot.replace(value).is_some() {
        return Err(invalid());
    }
    Ok(())
}
fn exact_u32(bytes: &[u8]) -> Result<u32, LoopbackError> {
    if bytes.len() != 4 {
        return Err(invalid());
    }
    u32_at(bytes, 0)
}

struct Multipart {
    port: u32,
    kind: u16,
    count: usize,
    total: usize,
    done: bool,
}
impl Multipart {
    fn accept(
        &mut self,
        mut bytes: &[u8],
        mut visit: impl FnMut(&[u8]) -> Result<(), LoopbackError>,
    ) -> Result<(), LoopbackError> {
        if self.done || bytes.is_empty() {
            return Err(invalid());
        }
        self.total = self
            .total
            .checked_add(bytes.len())
            .filter(|x| *x <= MAX_TOTAL)
            .ok_or(LoopbackError::BudgetExceeded)?;
        while !bytes.is_empty() {
            self.count += 1;
            if self.count > MAX_MESSAGES || bytes.len() < HEADER {
                return Err(LoopbackError::BudgetExceeded);
            }
            let len = u32_at(bytes, 0)? as usize;
            let kind = u16_at(bytes, 4)?;
            let flags = u16_at(bytes, 6)?;
            if len < HEADER
                || len > bytes.len()
                || u32_at(bytes, 8)? != 1
                || u32_at(bytes, 12)? != self.port
            {
                return Err(invalid());
            }
            // Reject NLM_F_DUMP_INTR and all other unexpected flags.
            if flags != MULTI {
                return Err(LoopbackError::InterruptedDump);
            }
            let payload = &bytes[HEADER..len];
            let rest = bytes.get(aligned(len)?..).ok_or_else(invalid)?;
            if kind == 3 {
                if payload != [0; 4] || !rest.is_empty() {
                    return Err(LoopbackError::InterruptedDump);
                }
                self.done = true;
                return Ok(());
            }
            if kind != self.kind {
                return Err(invalid());
            }
            visit(payload)?;
            bytes = rest;
        }
        Ok(())
    }
}

fn dump(
    kind: Dump,
    deadline: Instant,
    mut visit: impl FnMut(&[u8]) -> Result<(), LoopbackError>,
) -> Result<(), LoopbackError> {
    if Instant::now() >= deadline {
        return Err(LoopbackError::BudgetExceeded);
    }
    let (request, response, size) = kind.fields();
    let fd = socket_with(
        AddressFamily::NETLINK,
        SocketType::RAW,
        SocketFlags::CLOEXEC | SocketFlags::NONBLOCK,
        None,
    )?;
    bind(&fd, &SocketAddrNetlink::new(0, 0))?;
    let local = SocketAddrNetlink::try_from(getsockname(&fd)?)?;
    if local.pid() == 0 || local.groups() != 0 {
        return Err(invalid());
    }
    let mut message = Vec::with_capacity(HEADER + size);
    message.extend_from_slice(&((HEADER + size) as u32).to_ne_bytes());
    message.extend_from_slice(&request.to_ne_bytes());
    message.extend_from_slice(&REQUEST_DUMP.to_ne_bytes());
    message.extend_from_slice(&1u32.to_ne_bytes());
    message.extend_from_slice(&local.pid().to_ne_bytes());
    message.resize(HEADER + size, 0);
    // Link/address/route dumps use AF_UNSPEC. Unicast policy rules
    // have explicit IPv4/IPv6 families; do not interpret multicast rule
    // families as unicast policy.
    message[HEADER] = match kind {
        Dump::RulesV4 => 2,
        Dump::RulesV6 => 10,
        _ => 0,
    };
    if sendto(
        &fd,
        &message,
        SendFlags::empty(),
        &SocketAddrNetlink::new(0, 0),
    )? != message.len()
    {
        return Err(invalid());
    }
    let mut parser = Multipart {
        port: local.pid(),
        kind: response,
        count: 0,
        total: 0,
        done: false,
    };
    let mut buffer = [0u8; MAX_DATAGRAM];
    while !parser.done {
        let remaining = deadline
            .saturating_duration_since(Instant::now())
            .min(Duration::from_millis(50));
        if remaining.is_zero() {
            return Err(LoopbackError::BudgetExceeded);
        }
        let timeout = Timespec {
            tv_sec: 0,
            tv_nsec: remaining.subsec_nanos().into(),
        };
        let mut fds = [PollFd::new(&fd, PollFlags::IN)];
        match poll(&mut fds, Some(&timeout)) {
            Err(Errno::INTR) | Ok(0) => continue,
            Err(e) => return Err(e.into()),
            Ok(_) => {}
        }
        if fds[0]
            .revents()
            .intersects(PollFlags::ERR | PollFlags::NVAL | PollFlags::HUP)
        {
            return Err(invalid());
        }
        let (_, length, sender) = match recvfrom(&fd, &mut buffer[..], RecvFlags::TRUNC) {
            Err(Errno::AGAIN) | Err(Errno::INTR) => continue,
            Err(e) => return Err(e.into()),
            Ok(value) => value,
        };
        let source = SocketAddrNetlink::try_from(sender.ok_or_else(invalid)?)?;
        if source.pid() != 0 || source.groups() != 0 || length > buffer.len() {
            return Err(invalid());
        }
        parser.accept(&buffer[..length], &mut visit)?;
    }
    // Do not accept a completed dump if processing or scheduling consumed
    // the remaining shared observation budget.
    if Instant::now() >= deadline {
        return Err(LoopbackError::BudgetExceeded);
    }
    Ok(())
}

fn link(body: &[u8]) -> Result<u32, LoopbackError> {
    if body.len() < 16 || body[0] != 0 || u16_at(body, 2)? != 772 {
        return Err(LoopbackError::UnexpectedInterface);
    }
    let index = u32_at(body, 4)?;
    let flags = u32_at(body, 8)?;
    // ARPHRD_LOOPBACK, IFF_UP, IFF_LOOPBACK and actual nonzero index.
    if index == 0 || index > i32::MAX as u32 || flags & 9 != 9 {
        return Err(LoopbackError::UnexpectedInterface);
    }
    let mut name = None;
    attrs(&body[16..], |kind, value| {
        if kind == 3 {
            single(&mut name, value == b"lo\0")?;
        }
        // IFLA_MASTER, IFLA_LINK: no link relationship or bridge master.
        if kind == 10 || kind == 5 {
            return Err(LoopbackError::UnexpectedInterface);
        }
        Ok(())
    })?;
    if name != Some(true) {
        return Err(LoopbackError::UnexpectedInterface);
    }
    Ok(index)
}

fn address(body: &[u8], index: u32) -> Result<bool, LoopbackError> {
    if body.len() < 8 || u32_at(body, 4)? != index || body[3] != 254 {
        return Err(LoopbackError::UnexpectedAddress);
    }
    let expected: &[u8] = match (body[0], body[1]) {
        (2, 8) => &V4,
        (10, 128) => &V6,
        _ => return Err(LoopbackError::UnexpectedAddress),
    };
    let mut addr = None;
    let mut local = None;
    attrs(&body[8..], |kind, value| {
        match kind {
            1 => single(&mut addr, value == expected)?,
            2 => single(&mut local, value == expected)?,
            3 if value != b"lo\0" => return Err(LoopbackError::UnexpectedAddress),
            // Address, local, label, cache info, flags, protocol only.
            3 | 6 | 8 | 11 => {}
            _ => return Err(LoopbackError::UnexpectedAddress),
        }
        Ok(())
    })?;
    if addr != Some(true) || (body[0] == 2 && local != Some(true)) || local == Some(false) {
        return Err(LoopbackError::UnexpectedAddress);
    }
    Ok(body[0] == 10)
}

// All routing tables from the AF_UNSPEC dump must contain only the
// canonical kernel local/broadcast routes of the loopback addresses.
// Linux addrconf_add_dev excludes IFF_LOOPBACK from automatic ff00::/8
// multicast-route installation. An explicitly added multicast route,
// even with RTPROT_KERNEL and dev lo, is not part of this fixed profile.
fn route(body: &[u8], index: u32) -> Result<usize, LoopbackError> {
    if body.len() < 12
        || body[2] != 0
        || body[3] != 0
        || body[4] != 255
        || body[5] != 2
        || u32_at(body, 8)? != 0
    {
        return Err(LoopbackError::UnexpectedRoute);
    }
    let (slot, expected): (usize, &[u8]) = match (body[0], body[1], body[6], body[7]) {
        (2, 8, 254, 2) => (0, &[127, 0, 0, 0]),
        (2, 32, 254, 2) => (1, &V4),
        (2, 32, 253, 3) => (2, &[127, 255, 255, 255]),
        (10, 128, 0, 2) => (3, &V6),
        _ => return Err(LoopbackError::UnexpectedRoute),
    };
    let mut dst = None;
    let mut oif = None;
    let mut table = None;
    let mut source = None;
    let mut priority = None;
    let mut pref = None;
    let mut cache = false;
    attrs(&body[12..], |kind, value| {
        match kind {
            1 => single(&mut dst, value == expected)?,
            4 => single(&mut oif, exact_u32(value)?)?,
            15 => single(&mut table, exact_u32(value)?)?,
            7 => single(&mut source, value == V4)?,
            6 => single(&mut priority, exact_u32(value)?)?,
            20 => single(&mut pref, value == [0])?,
            12 if !cache && value.len() == 32 => cache = true,
            // Reject gateway, multipath, next-hop IDs, encap, unknown attrs.
            _ => return Err(LoopbackError::UnexpectedRoute),
        }
        Ok(())
    })?;
    if dst != Some(true)
        || oif != Some(index)
        || table != Some(255)
        || (slot < 3 && (source != Some(true) || priority.is_some() || pref.is_some() || cache))
        || (slot == 3 && (source.is_some() || priority != Some(0) || pref == Some(false)))
    {
        return Err(LoopbackError::UnexpectedRoute);
    }
    Ok(slot)
}

// Accept only the default unicast routing-policy rules of a fresh Linux
// namespace. In particular a route dump alone cannot detect policy rules
// selecting an empty table, suppressing prefixes, marking traffic or
// unconditionally returning a prohibit/unreachable result.
fn rule(body: &[u8], family: u8) -> Result<usize, LoopbackError> {
    if body.len() < 12
        || body[0] != family
        || body[1..4] != [0; 3]
        || body[5..7] != [0; 2]
        || body[7] != 1
        || u32_at(body, 8)? != 0
    {
        return Err(LoopbackError::UnexpectedRule);
    }
    let (slot, priority) = match (family, body[4]) {
        (2 | 10, 255) => (0, 0),
        (2 | 10, 254) => (1, 32766),
        (2, 253) => (2, 32767),
        _ => return Err(LoopbackError::UnexpectedRule),
    };
    let mut table = None;
    let mut actual_priority = None;
    let mut suppress = None;
    let mut protocol = None;
    attrs(&body[12..], |kind, value| {
        match kind {
            15 => single(&mut table, exact_u32(value)?)?,
            6 => single(&mut actual_priority, exact_u32(value)?)?,
            // UINT_MAX is the kernel's inactive suppress-prefix value.
            14 => single(&mut suppress, exact_u32(value)?)?,
            21 => single(&mut protocol, value == [2])?,
            // Source/destination, fwmark, goto, interface names, uid range,
            // tunnel id, l3mdev, ports and all unknown selectors are refused.
            _ => return Err(LoopbackError::UnexpectedRule),
        }
        Ok(())
    })?;
    if table != Some(u32::from(body[4]))
        || actual_priority.unwrap_or(0) != priority
        || suppress.is_some_and(|x| x != u32::MAX)
        || protocol == Some(false)
    {
        return Err(LoopbackError::UnexpectedRule);
    }
    Ok(slot)
}

fn observe_rules(kind: Dump, family: u8, deadline: Instant) -> Result<[bool; 3], LoopbackError> {
    let mut seen = [false; 3];
    dump(kind, deadline, |body| {
        let slot = rule(body, family)?;
        // Require the canonical priority order, not only set equality.
        if seen[slot] || seen[..slot].iter().any(|x| !*x) {
            return Err(LoopbackError::UnexpectedRule);
        }
        seen[slot] = true;
        Ok(())
    })?;
    Ok(seen)
}

fn verify_rule_sets(v4: [bool; 3], v6: [bool; 3], ipv6: bool) -> Result<(), LoopbackError> {
    if v4 != [true; 3] || (v6 != [true, true, false] && (ipv6 || v6 != [false; 3])) {
        return Err(LoopbackError::UnexpectedRule);
    }
    Ok(())
}

/// Point-in-time kernel topology, not an authorization or proof of a
/// private namespace. May be used for read-only diagnostic fixtures.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LoopbackTopology {
    index: u32,
    ipv6: bool,
}
impl LoopbackTopology {
    pub fn observe_current() -> Result<Self, LoopbackError> {
        let deadline = Instant::now() + BUDGET;
        let mut index = None;
        dump(Dump::Links, deadline, |body| {
            let value = link(body)?;
            if index.replace(value).is_some() {
                return Err(LoopbackError::UnexpectedInterface);
            }
            Ok(())
        })?;
        let index = index.ok_or(LoopbackError::MissingLoopback)?;
        let mut addrs = [false; 2];
        dump(Dump::Addresses, deadline, |body| {
            let i = usize::from(address(body, index)?);
            if addrs[i] {
                return Err(LoopbackError::UnexpectedAddress);
            }
            addrs[i] = true;
            Ok(())
        })?;
        let mut routes = [false; 4];
        dump(Dump::Routes, deadline, |body| {
            let i = route(body, index)?;
            if routes[i] {
                return Err(LoopbackError::UnexpectedRoute);
            }
            routes[i] = true;
            Ok(())
        })?;
        if !addrs[0] || !routes[..3].iter().all(|v| *v) || routes[3] != addrs[1] {
            return Err(LoopbackError::MissingLoopback);
        }
        // Both explicit unicast families share the original bounded deadline.
        let v4_rules = observe_rules(Dump::RulesV4, 2, deadline)?;
        let v6_rules = observe_rules(Dump::RulesV6, 10, deadline)?;
        verify_rule_sets(v4_rules, v6_rules, addrs[1])?;
        Ok(Self {
            index,
            ipv6: addrs[1],
        })
    }
    pub fn ipv6_loopback_present(self) -> bool {
        self.ipv6
    }
}

/// Binds the observation to the already verified private PID-1 supervisor.
/// No raw socket, arbitrary request or launch capability is exposed.
pub struct LoopbackScope {
    namespace: NamespaceSnapshot,
    topology: LoopbackTopology,
}
impl LoopbackScope {
    pub fn verify_current(scope: &SupervisorScope) -> Result<Self, LoopbackError> {
        scope.recheck()?;
        let result = Self {
            namespace: NamespaceSnapshot::capture_current()?,
            topology: LoopbackTopology::observe_current()?,
        };
        result.recheck(scope)?;
        Ok(result)
    }
    pub fn recheck(&self, scope: &SupervisorScope) -> Result<(), LoopbackError> {
        scope.recheck()?;
        if NamespaceSnapshot::capture_current()? != self.namespace
            || LoopbackTopology::observe_current()? != self.topology
            || NamespaceSnapshot::capture_current()? != self.namespace
        {
            return Err(LoopbackError::ScopeChanged);
        }
        scope.recheck()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
