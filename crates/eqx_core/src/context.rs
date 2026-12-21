use crate::events::{Event, EventTracker, Events};
use crate::resources::{self, Resource, ResourceOwner, ResourcePermission, Resources};
use crate::runtime::IoRuntime;
use crate::time::FrameTime;

/// Encapsulated runtime context passed to [`crate::module::Module`] hooks.
///
/// Exposes read-only core handles ([`Self::io`] and [`Self::time`]),
/// access-controlled singleton resources, and broadcast events while keeping
/// underlying containers private.
pub struct AppContext {
    io: IoRuntime,
    time: FrameTime,
    resources: Resources,
    events: Events,
    active_owner: ResourceOwner,
}

impl AppContext {
    pub(crate) fn new(io: IoRuntime) -> Self {
        Self {
            io,
            time: FrameTime::default(),
            resources: Resources::new(),
            events: Events::new(),
            active_owner: ResourceOwner::Host,
        }
    }

    /// Returns the core async I/O runtime.
    pub fn io(&self) -> &IoRuntime {
        &self.io
    }

    /// Returns a copy of the current frame timing snapshot.
    pub fn time(&self) -> FrameTime {
        self.time
    }

    /// Inserts a new singleton resource owned by the currently executing
    /// module (or the host/runner outside module hooks).
    ///
    /// Returns `Err(`[`resources::Error::AlreadyExists`]`)` without modifying
    /// the stored entry if a resource of type `R` is already present. To
    /// modify an existing resource, use [`Self::resource_mut`].
    ///
    /// Events cannot be inserted as resources:
    ///
    /// ```compile_fail,E0277
    /// use eqx_core::prelude::{App, AppExit, ResourcePermission};
    ///
    /// let mut app = App::init();
    /// let _ = app
    ///     .context_mut()
    ///     .insert_resource(AppExit::Success, ResourcePermission::ReadOnly);
    /// ```
    pub fn insert_resource<R: Resource>(
        &mut self,
        resource: R,
        permission: ResourcePermission,
    ) -> Result<(), resources::Error> {
        self.resources
            .insert(self.active_owner, permission, resource)
    }

    /// Removes and returns a singleton resource if present and permitted by
    /// ownership and [`ResourcePermission`].
    ///
    /// Succeeds for the resource's owner or when the resource was inserted
    /// with [`ResourcePermission::Public`]. Otherwise leaves the resource
    /// intact and returns `Err(`[`resources::Error::OwnerOnlyRemoval`]`)`.
    pub fn remove_resource<R: Resource>(&mut self) -> Result<Option<R>, resources::Error> {
        self.resources.remove(self.active_owner)
    }

    /// Returns an immutable reference to the resource of type `R`, if present.
    pub fn resource<R: Resource>(&self) -> Option<&R> {
        self.resources.get()
    }

    /// Returns a mutable reference to the resource of type `R`, if present and
    /// permitted by ownership and [`ResourcePermission`].
    ///
    /// Preserves the resource's original owner and permission policy. Returns
    /// `Err(`[`resources::Error::ReadOnly`]`)` if a non-owner attempts to
    /// mutably borrow a [`ResourcePermission::ReadOnly`] resource.
    pub fn resource_mut<R: Resource>(&mut self) -> Result<Option<&mut R>, resources::Error> {
        self.resources.get_mut(self.active_owner)
    }

    /// Returns `true` if a resource of type `R` is currently registered.
    pub fn has_resource<R: Resource>(&self) -> bool {
        self.resources.contains::<R>()
    }

    /// Broadcasts an event of type `E` to all modules reading with an
    /// [`EventTracker<E>`].
    ///
    /// Events sent during `Module::update` remain readable for the rest of the
    /// current tick and all of the next tick (1-2 ticks). Events sent between
    /// ticks (by a `Runner`, or during `setup`/`init`) are rotated into the
    /// previous buffer at the start of the next `AppSession::tick` and remain readable
    /// for that immediately following tick.
    ///
    /// Resources cannot be sent as events:
    ///
    /// ```compile_fail,E0277
    /// use eqx_core::prelude::{App, Resource};
    ///
    /// #[derive(Clone)]
    /// struct MyResource;
    /// impl Resource for MyResource {}
    ///
    /// let mut app = App::init();
    /// app.context_mut().send_event(MyResource);
    /// ```
    pub fn send_event<E: Event>(&mut self, event: E) {
        self.events.send(event);
    }

    /// Collects all unread events of type `E` for `tracker` into an owned
    /// [`Vec`], advancing `tracker` past every returned event.
    ///
    /// Returns an empty [`Vec`] without allocating when there are no unread
    /// events. Because the returned [`Vec`] owns its elements, callers can
    /// mutate resources or send follow-up events while iterating over it.
    pub fn collect_events<E: Event>(&self, tracker: &mut EventTracker<E>) -> Vec<E> {
        self.events.read(tracker).cloned().collect()
    }

    pub(crate) fn read_events<'a, E: Event>(
        &'a self,
        tracker: &'a mut EventTracker<E>,
    ) -> impl Iterator<Item = &'a E> {
        self.events.read(tracker)
    }

    pub(crate) fn set_owner(&mut self, owner: ResourceOwner) {
        self.active_owner = owner;
    }

    /// Temporarily switches `active_owner` for the duration of `f`, restoring
    /// the previous owner even if `f` unwinds.
    pub(crate) fn with_owner<R>(
        &mut self,
        owner: ResourceOwner,
        f: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let previous = std::mem::replace(&mut self.active_owner, owner);
        let guard = ActiveOwnerGuard {
            ctx: self,
            previous,
        };
        f(guard.ctx)
    }

    pub(crate) fn advance_events(&mut self) {
        self.events.advance();
    }

    pub(crate) fn time_mut(&mut self) -> &mut FrameTime {
        &mut self.time
    }
}

struct ActiveOwnerGuard<'a> {
    ctx: &'a mut AppContext,
    previous: ResourceOwner,
}

impl Drop for ActiveOwnerGuard<'_> {
    fn drop(&mut self) {
        self.ctx.active_owner = self.previous;
    }
}
