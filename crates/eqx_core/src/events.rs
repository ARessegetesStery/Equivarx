use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::fmt;
use std::marker::PhantomData;

/// Marker trait for lightweight broadcast event payloads sent through
/// [`crate::context::AppContext`].
///
/// Intentionally has no blanket implementation so event types remain distinct
/// from [`crate::resources::Resource`] singletons at compile time. Requires
/// [`Clone`] so consumers can collect owned event batches without borrowing
/// `AppContext` across resource mutations; heavy or unique state belongs in a
/// [`crate::resources::Resource`].
pub trait Event: Clone + Send + Sync + 'static {}

/// Per-consumer bookmark tracking the next unread sequence number for events of
/// type `E`.
///
/// Each reading module stores its own `EventCursor<E>` field so multiple
/// modules read the same broadcast stream independently and at most once per
/// event regardless of registration order. Intentionally not `Copy` to avoid
/// accidental duplicate reads.
pub struct EventCursor<E: Event> {
    next_seq: u64,
    _marker: PhantomData<fn() -> E>,
}

impl<E: Event> EventCursor<E> {
    /// Creates a new cursor positioned at sequence number `0`.
    pub fn new() -> Self {
        Self {
            next_seq: 0,
            _marker: PhantomData,
        }
    }
}

impl<E: Event> Default for EventCursor<E> {
    fn default() -> Self {
        Self::new()
    }
}

impl<E: Event> fmt::Debug for EventCursor<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EventCursor")
            .field("event_type", &std::any::type_name::<E>())
            .field("next_seq", &self.next_seq)
            .finish()
    }
}

struct EventEntry<E> {
    seq: u64,
    event: E,
}

/// Private double-buffered channel storing contiguous sequence-numbered events
/// for a single concrete event type `E`.
struct EventChannel<E: Event> {
    previous: Vec<EventEntry<E>>,
    current: Vec<EventEntry<E>>,
    next_seq: u64,
}

impl<E: Event> EventChannel<E> {
    fn new() -> Self {
        Self {
            previous: Vec::new(),
            current: Vec::new(),
            next_seq: 0,
        }
    }

    fn send(&mut self, event: E) {
        let seq = self.next_seq;
        self.next_seq += 1;
        self.current.push(EventEntry { seq, event });
    }

    fn advance(&mut self) {
        self.previous.clear();
        std::mem::swap(&mut self.previous, &mut self.current);
    }

    fn read<'a>(&'a self, cursor: &'a mut EventCursor<E>) -> EventIter<'a, E> {
        let prev = unread_slice(&self.previous, cursor.next_seq).iter();
        let curr = unread_slice(&self.current, cursor.next_seq).iter();
        EventIter { prev, curr, cursor }
    }
}

/// Computes the unread suffix of a contiguous sequence-numbered slice in O(1).
fn unread_slice<E>(entries: &[EventEntry<E>], next_seq: u64) -> &[EventEntry<E>] {
    match entries.first() {
        Some(first) => {
            let skip = next_seq.saturating_sub(first.seq);
            let start = usize::try_from(skip)
                .unwrap_or(entries.len())
                .min(entries.len());
            &entries[start..]
        }
        None => &[],
    }
}

/// Iterator yielding unread events of type `E`, advancing the consumer's
/// [`EventCursor`] by one sequence number per yielded item.
pub(crate) struct EventIter<'a, E: Event> {
    prev: std::slice::Iter<'a, EventEntry<E>>,
    curr: std::slice::Iter<'a, EventEntry<E>>,
    cursor: &'a mut EventCursor<E>,
}

impl<'a, E: Event> Iterator for EventIter<'a, E> {
    type Item = &'a E;

    fn next(&mut self) -> Option<Self::Item> {
        let entry = self.prev.next().or_else(|| self.curr.next())?;
        self.cursor.next_seq = entry.seq + 1;
        Some(&entry.event)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = self.prev.len() + self.curr.len();
        (remaining, Some(remaining))
    }
}

/// Private type-erased channel interface so [`Events::advance`] can rotate
/// every registered channel without knowing concrete event types.
trait ErasedEventChannel: Send + Sync {
    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
    fn advance(&mut self);
}

impl<E: Event> ErasedEventChannel for EventChannel<E> {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn advance(&mut self) {
        EventChannel::advance(self);
    }
}

/// Internal type-erased double-buffered event bus owned by
/// [`crate::context::AppContext`].
#[derive(Default)]
pub(crate) struct Events {
    channels: HashMap<TypeId, Box<dyn ErasedEventChannel>>,
}

impl Events {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn send<E: Event>(&mut self, event: E) {
        let channel = self
            .channels
            .entry(TypeId::of::<E>())
            .or_insert_with(|| Box::new(EventChannel::<E>::new()));
        channel
            .as_any_mut()
            .downcast_mut::<EventChannel<E>>()
            .expect("event channel TypeId invariant violated")
            .send(event);
    }

    pub(crate) fn read<'a, E: Event>(&'a self, cursor: &'a mut EventCursor<E>) -> EventIter<'a, E> {
        match self.channels.get(&TypeId::of::<E>()) {
            Some(channel) => channel
                .as_any()
                .downcast_ref::<EventChannel<E>>()
                .expect("event channel TypeId invariant violated")
                .read(cursor),
            None => EventIter {
                prev: [].iter(),
                curr: [].iter(),
                cursor,
            },
        }
    }

    pub(crate) fn advance(&mut self) {
        for channel in self.channels.values_mut() {
            channel.advance();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Event, EventCursor, Events};

    #[derive(Debug, Clone, PartialEq, Eq)]
    struct Ping(u32);
    impl Event for Ping {}

    #[derive(Clone)]
    struct OpaqueEvent;
    impl Event for OpaqueEvent {}

    fn assert_send_sync<T: Send + Sync>() {}

    #[test]
    fn events_and_cursor_are_send_and_sync() {
        assert_send_sync::<Events>();
        assert_send_sync::<EventCursor<OpaqueEvent>>();
    }

    #[test]
    fn cursor_default_and_debug_do_not_require_event_bounds() {
        let cursor = EventCursor::<OpaqueEvent>::default();
        let formatted = format!("{cursor:?}");
        assert!(formatted.contains("EventCursor"));
        assert!(formatted.contains("next_seq: 0"));
    }

    #[test]
    fn unsent_event_type_reads_empty() {
        let events = Events::new();
        let mut cursor = EventCursor::<Ping>::new();
        assert_eq!(events.read(&mut cursor).count(), 0);
    }

    #[test]
    fn multi_cursor_exact_once_and_two_frame_expiry() {
        let mut events = Events::new();
        let mut reader_a = EventCursor::<Ping>::new();
        let mut reader_b = EventCursor::<Ping>::new();

        // Frame 0: send 1, 2; reader_a reads immediately
        events.send(Ping(1));
        events.send(Ping(2));
        let a0: Vec<u32> = events.read(&mut reader_a).map(|e| e.0).collect();
        assert_eq!(a0, vec![1, 2]);
        assert_eq!(events.read(&mut reader_a).count(), 0);

        // Advance to Frame 1: 1, 2 move to previous; send 3
        events.advance();
        events.send(Ping(3));

        // reader_a sees only 3; reader_b sees 1, 2, 3 without duplicates
        let a1: Vec<u32> = events.read(&mut reader_a).map(|e| e.0).collect();
        let b1: Vec<u32> = events.read(&mut reader_b).map(|e| e.0).collect();
        assert_eq!(a1, vec![3]);
        assert_eq!(b1, vec![1, 2, 3]);
        assert_eq!(events.read(&mut reader_b).count(), 0);

        // Two advances with no sends expire all retained events
        events.advance();
        events.advance();
        let mut fresh_cursor = EventCursor::<Ping>::new();
        assert_eq!(events.read(&mut fresh_cursor).count(), 0);
    }

    #[test]
    fn partial_iteration_leaves_unvisited_events_unread() {
        let mut events = Events::new();
        let mut cursor = EventCursor::<Ping>::new();

        events.send(Ping(10));
        events.send(Ping(20));
        events.send(Ping(30));

        let mut seen = Vec::new();
        for ev in events.read(&mut cursor) {
            seen.push(ev.0);
            if ev.0 == 10 {
                break;
            }
        }
        assert_eq!(seen, vec![10]);

        let rest: Vec<u32> = events.read(&mut cursor).map(|e| e.0).collect();
        assert_eq!(rest, vec![20, 30]);
        assert_eq!(events.read(&mut cursor).count(), 0);
    }

    #[test]
    fn lagging_cursor_recovers_after_dropped_frames() {
        let mut events = Events::new();
        let mut lagging = EventCursor::<Ping>::new();
        let mut never_read_before_expiry = EventCursor::<Ping>::new();

        events.send(Ping(0));
        events.advance();
        events.send(Ping(1));
        events.advance();
        // Ping(0) is now dropped; Ping(1) is in previous
        events.send(Ping(2));

        let read_retained: Vec<u32> = events.read(&mut lagging).map(|e| e.0).collect();
        assert_eq!(read_retained, vec![1, 2]);

        // Drop everything completely before never_read_before_expiry ever reads
        events.advance();
        events.advance();
        assert_eq!(events.read(&mut never_read_before_expiry).count(), 0);

        // Future events still arrive cleanly for both cursors
        events.send(Ping(3));
        let next_lagging: Vec<u32> = events.read(&mut lagging).map(|e| e.0).collect();
        let next_cold: Vec<u32> = events
            .read(&mut never_read_before_expiry)
            .map(|e| e.0)
            .collect();
        assert_eq!(next_lagging, vec![3]);
        assert_eq!(next_cold, vec![3]);
    }
}
