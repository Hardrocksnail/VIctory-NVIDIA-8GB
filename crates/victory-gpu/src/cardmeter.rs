//! What the card's time goes to, by kind of list (`VICTORY_CARD_METER=1`),
//! and with `VICTORY_CARD_METER_PIPELINES=1` also pipeline by pipeline
//! inside the title's lists.
//!
//! From uiliannn/VItoriaBr's `cardmeter.rs` (a253706, 3973179, GPL-3.0):
//! the card's clock (`card_clock_line`) says how long the card had work of
//! ours, not which work. Here a list gets one timestamp where it begins and
//! one where it ends, both resolved into one read-back buffer by the list
//! itself. The card writes them when it gets there; a pair is read a second
//! after it was recorded, when every flight of that time has long landed.
//! So the tables are of the frames of a moment ago: right for the usual
//! frame, not for placing one long frame. This fork has no frame log: the
//! totals by kind are kept here and logged with the tables, every 256
//! frames.
//!
//! Off by default: two queries and a resolve a list (and, for pipelines,
//! at every change of pipeline).

use std::sync::Mutex;

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;

/// What a timed list is.
#[derive(Clone, Copy)]
pub(crate) enum Kind {
    /// Ours: changed bytes go up to copies in the card's memory and their
    /// pieces are hashed again (`Host::card_before`).
    Sync,
    /// Ours: the compare of the pieces a submission's shaders may have
    /// written, after the submission's lists.
    Check,
    /// Ours: a title list's state prelude (twin copies, texture uploads,
    /// barriers), ahead of it.
    Prelude,
    /// Every other host list: the title's own.
    Lists,
    /// Inside one of those: from where a pipeline is bound to where the
    /// next one is, or the list ends ([`begin_named`]).
    Pipeline,
}

/// The kinds with a total of their own, in the order of [`Meter::kinds`].
const KINDS: [&str; 4] = [
    "the title's lists",
    "their preludes (twin copies, texture uploads, barriers)",
    "copies in the card's memory brought up to date",
    "compares after the lists",
];

/// Pairs of timestamps in the ring: a second of pipeline changes at some
/// 2,000 a frame and 40 frames a second, and room.
const PAIRS: u32 = 1 << 17;
/// A pair is read this long after it was recorded.
const AFTER: std::time::Duration = std::time::Duration::from_millis(1000);

/// A pair being recorded: its place in the ring, or none.
#[derive(Clone, Copy)]
pub(crate) struct Span(u32);

impl Span {
    pub(crate) const NONE: Span = Span(u32::MAX);
    /// For keeping in an atomic.
    pub(crate) fn raw(self) -> u32 {
        self.0
    }
    pub(crate) fn from_raw(raw: u32) -> Span {
        Span(raw)
    }
}

struct Meter {
    heap: ID3D12QueryHeap,
    back: ID3D12Resource,
    /// The read-back buffer's bytes, mapped for good.
    mapped: usize,
    /// Ticks a second of the queue's clock.
    frequency: u64,
    next: u32,
    /// Pairs recorded and not read yet: place, kind, when recorded.
    pending: std::collections::VecDeque<(u32, Kind, std::time::Instant)>,
    /// What the list of a pair mostly is ([`end_named`]), or the pipeline
    /// ([`begin_named`]), by place, until the pair is read.
    names: std::collections::HashMap<u32, String>,
    /// Since the last table, by kind ([`KINDS`]): lists and microseconds.
    kinds: [(u64, u64); 4],
    /// Since the last table: by name, the lists and their microseconds.
    by_name: std::collections::HashMap<String, (u64, u64)>,
    /// The same by pipeline ([`begin_named`]): the times it was bound and
    /// the microseconds until the next one was.
    by_pipeline: std::collections::HashMap<String, (u64, u64)>,
    /// Pairs not begun since the last table: the ring was full.
    refused: u64,
    /// Frames since the last table.
    frames: u64,
    /// What each place held when it was last read: a place the card has
    /// not written since (its list never ran) still holds that, and is
    /// not counted again.
    seen: Vec<(u64, u64)>,
}

// SAFETY: host objects (free-threaded) and a mapping only read, behind a lock.
unsafe impl Send for Meter {}

static METER: Mutex<Option<Option<Meter>>> = Mutex::new(None);

/// Whether lists are timed (`VICTORY_CARD_METER=1`).
pub(crate) fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_CARD_METER").is_some_and(|v| v == "1"))
}

fn make() -> Option<Meter> {
    let host = crate::host::host()?;
    let device = &host.device;
    let mut heap: Option<ID3D12QueryHeap> = None;
    let mut back: Option<ID3D12Resource> = None;
    let readback = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_READBACK, ..Default::default() };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: u64::from(PAIRS) * 16,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        ..Default::default()
    };
    // SAFETY: plain object creation; the buffer is mapped once and stays so.
    unsafe {
        device
            .CreateQueryHeap(
                &D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP, Count: PAIRS * 2, NodeMask: 0 },
                &mut heap,
            )
            .ok()?;
        device
            .CreateCommittedResource(&readback, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut back)
            .ok()?;
        let (heap, back) = (heap?, back?);
        let mut mapped = std::ptr::null_mut();
        back.Map(0, None, Some(&mut mapped)).ok()?;
        let frequency = host.timestamp_frequency();
        if mapped.is_null() || frequency == 0 {
            return None;
        }
        tracing::info!(
            "the card's time is measured by kind of list, a timestamp where each list begins and ends (VICTORY_CARD_METER=1){}",
            if pipelines() { ", and pipeline by pipeline (VICTORY_CARD_METER_PIPELINES=1)" } else { "" }
        );
        Some(Meter {
            heap,
            back,
            mapped: mapped as usize,
            frequency,
            next: 0,
            pending: Default::default(),
            names: Default::default(),
            kinds: [(0, 0); 4],
            by_name: Default::default(),
            by_pipeline: Default::default(),
            refused: 0,
            frames: 0,
            seen: vec![(0, 0); PAIRS as usize],
        })
    }
}

/// A list of `kind` begins here: the first timestamp of a pair.
pub(crate) fn begin(list: &ID3D12GraphicsCommandList, kind: Kind) -> Span {
    if !on() {
        return Span::NONE;
    }
    let mut meter = METER.lock().unwrap_or_else(|e| e.into_inner());
    let Some(m) = meter.get_or_insert_with(make) else {
        return Span::NONE;
    };
    // The ring must not come round to pairs that were not read yet.
    if m.pending.len() as u32 >= PAIRS - 64 {
        m.refused += 1;
        return Span::NONE;
    }
    let pair = m.next;
    m.next = (m.next + 1) % PAIRS;
    m.pending.push_back((pair, kind, std::time::Instant::now()));
    // SAFETY: an open list and our query heap.
    unsafe { list.EndQuery(&m.heap, D3D12_QUERY_TYPE_TIMESTAMP, pair * 2) };
    Span(pair)
}

/// The list ends here: the pair's second timestamp, and both go to the
/// read-back buffer when the card has run the list.
pub(crate) fn end(list: &ID3D12GraphicsCommandList, span: Span) {
    if span.0 == u32::MAX {
        return;
    }
    let meter = METER.lock().unwrap_or_else(|e| e.into_inner());
    let Some(Some(m)) = meter.as_ref() else {
        return;
    };
    // SAFETY: an open list, our heap and our read-back buffer, the pair's
    // own sixteen bytes of it.
    unsafe {
        list.EndQuery(&m.heap, D3D12_QUERY_TYPE_TIMESTAMP, span.0 * 2 + 1);
        list.ResolveQueryData(&m.heap, D3D12_QUERY_TYPE_TIMESTAMP, span.0 * 2, 2, &m.back, u64::from(span.0) * 16);
    }
}

/// Whether the card's time is also measured pipeline by pipeline inside the
/// title's lists (`VICTORY_CARD_METER_PIPELINES=1`, with the meter on).
pub(crate) fn pipelines() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| on() && std::env::var_os("VICTORY_CARD_METER_PIPELINES").is_some_and(|v| v == "1"))
}

/// The pipeline `name` is bound on `list` here: the first timestamp of a
/// pair that [`end`] closes where the next pipeline is bound or the list
/// ends. What the card does between the two (the draws or dispatches of
/// that pipeline, and what the layer records around them) is that
/// pipeline's time in the table.
pub(crate) fn begin_named(list: &ID3D12GraphicsCommandList, name: &str) -> Span {
    let span = begin(list, Kind::Pipeline);
    if span.0 != u32::MAX {
        let mut meter = METER.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(Some(m)) = meter.as_mut() {
            m.names.insert(span.0, name.to_owned());
        }
    }
    span
}

/// [`end`] for one of the title's lists, with what it mostly is: the
/// pipelines it binds (`names`, as the list keeps them).
pub(crate) fn end_named(list: &ID3D12GraphicsCommandList, span: Span, names: &std::collections::BTreeSet<String>) {
    if span.0 == u32::MAX {
        return;
    }
    end(list, span);
    let name = name_of(names);
    let mut meter = METER.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(Some(m)) = meter.as_mut() {
        m.names.insert(span.0, name);
    }
}

/// A list's name in the table: how many pipelines it binds and the first
/// two of them (the set is in the order of the names, so a pass has the
/// same name every frame).
fn name_of(names: &std::collections::BTreeSet<String>) -> String {
    let short = |n: &String| n.chars().take(60).collect::<String>();
    let mut first = names.iter();
    match (first.next(), first.next()) {
        (None, _) => "no pipeline (copies, clears, barriers)".to_string(),
        (Some(a), None) => format!("1 pipeline: {}", short(a)),
        (Some(a), Some(b)) => format!("{} pipelines: {} / {}", names.len(), short(a), short(b)),
    }
}

/// Microseconds between two timestamps of a clock of `frequency` ticks a
/// second; 0 if the second is not after the first (a pair the card has not
/// written, or a list that never ran).
fn micros(begin: u64, end: u64, frequency: u64) -> u64 {
    if end <= begin || frequency == 0 {
        return 0;
    }
    ((end - begin) as u128 * 1_000_000 / frequency as u128).min(10_000_000) as u64
}

/// The pairs recorded long enough ago are read and added to the totals;
/// every 256 frames the tables go to the log. Called once a frame.
pub(crate) fn collect() {
    if !on() {
        return;
    }
    let mut meter = METER.lock().unwrap_or_else(|e| e.into_inner());
    let Some(Some(m)) = meter.as_mut() else {
        return;
    };
    let now = std::time::Instant::now();
    while let Some(&(pair, kind, at)) = m.pending.front() {
        if now.duration_since(at) < AFTER {
            break;
        }
        m.pending.pop_front();
        // SAFETY: the pair's sixteen bytes of the mapped read-back buffer;
        // the card wrote them long ago or never.
        let (begin, end) = unsafe {
            let p = (m.mapped as *const u64).add(pair as usize * 2);
            (p.read_volatile(), p.add(1).read_volatile())
        };
        let name = m.names.remove(&pair);
        if std::mem::replace(&mut m.seen[pair as usize], (begin, end)) == (begin, end) {
            continue;
        }
        let us = micros(begin, end, m.frequency);
        if us == 0 {
            continue;
        }
        let total = match kind {
            Kind::Lists => Some(0),
            Kind::Prelude => Some(1),
            Kind::Sync => Some(2),
            Kind::Check => Some(3),
            Kind::Pipeline => None,
        };
        if let Some(k) = total {
            m.kinds[k].0 += 1;
            m.kinds[k].1 += us;
        }
        let table = match kind {
            Kind::Lists => Some(&mut m.by_name),
            Kind::Pipeline => Some(&mut m.by_pipeline),
            _ => None,
        };
        if let (Some(table), Some(name)) = (table, name) {
            let e = table.entry(name).or_insert((0, 0));
            e.0 += 1;
            e.1 += us;
        }
    }
    m.frames += 1;
    if m.frames < 256 {
        return;
    }
    let frames = m.frames as f64;
    let kinds = std::mem::take(&mut m.kinds);
    let totals: Vec<String> = KINDS
        .iter()
        .zip(kinds)
        .map(|(what, (n, us))| format!("{what} {:.2} ms in {:.1}", us as f64 / 1e3 / frames, n as f64 / frames))
        .collect();
    tracing::info!(
        "card time per frame over {} frames, by kind of list (VICTORY_CARD_METER=1): {}; {} pairs not begun (the ring was full)",
        m.frames,
        totals.join(", "),
        std::mem::take(&mut m.refused)
    );
    let mut table: Vec<(String, (u64, u64))> = m.by_name.drain().collect();
    table.sort_by_key(|&(_, (_, us))| std::cmp::Reverse(us));
    let all: u64 = table.iter().map(|&(_, (_, us))| us).sum();
    tracing::info!(
        "card time of the title's lists by what they bind, per frame over {} frames: {:.1} ms in {:.0} lists of {} kinds; the largest follow",
        m.frames,
        all as f64 / 1e3 / frames,
        table.iter().map(|&(_, (n, _))| n).sum::<u64>() as f64 / frames,
        table.len()
    );
    for (name, (n, us)) in table.into_iter().take(24) {
        tracing::info!("  card {:6.2} ms a frame in {:5.1} lists: {name}", us as f64 / 1e3 / frames, n as f64 / frames);
    }
    if !m.by_pipeline.is_empty() {
        let mut table: Vec<(String, (u64, u64))> = m.by_pipeline.drain().collect();
        table.sort_by_key(|&(_, (_, us))| std::cmp::Reverse(us));
        let all: u64 = table.iter().map(|&(_, (_, us))| us).sum();
        tracing::info!(
            "card time by pipeline (from where it is bound to where the next is), per frame over {} frames: {:.1} ms in {:.0} bindings of {} pipelines; the largest follow",
            m.frames,
            all as f64 / 1e3 / frames,
            table.iter().map(|&(_, (n, _))| n).sum::<u64>() as f64 / frames,
            table.len()
        );
        for (name, (n, us)) in table.into_iter().take(48) {
            tracing::info!(
                "  pipeline {:6.2} ms a frame in {:6.1} bindings ({:7.1} us each): {name}",
                us as f64 / 1e3 / frames,
                n as f64 / frames,
                us as f64 / n.max(1) as f64
            );
        }
    }
    m.frames = 0;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn micros_are_zero_for_a_pair_not_written() {
        assert_eq!(micros(100, 100, 1_000_000), 0);
        assert_eq!(micros(200, 100, 1_000_000), 0);
        assert_eq!(micros(100, 200, 0), 0);
        assert_eq!(micros(1_000, 3_000, 1_000_000), 2_000);
        assert_eq!(micros(0, u64::MAX, 1), 10_000_000);
    }

    #[test]
    fn a_list_is_named_by_its_first_two_pipelines() {
        let mut names = std::collections::BTreeSet::new();
        assert_eq!(name_of(&names), "no pipeline (copies, clears, barriers)");
        names.insert("b".to_string());
        assert_eq!(name_of(&names), "1 pipeline: b");
        names.insert("a".to_string());
        names.insert("c".to_string());
        assert_eq!(name_of(&names), "3 pipelines: a / b");
    }
}
