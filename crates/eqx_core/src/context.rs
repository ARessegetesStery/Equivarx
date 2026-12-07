use crate::events::{Event, EventCursor, Events};
use crate::resources::{Resource, ResourceAccess, ResourceAccessError, ResourceOwner, Resources};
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
    /// module (or the host outside module hooks).
    ///
    /// Returns `Err(`[`ResourceAccessError::AlreadyExists`]`)` without modifying
    /// the stored entry if a resource of type `R` is already present. To
    /// modify an existing resource, use [`Self::resource_mut`].
    ///
    /// Events cannot be inserted as resources:
    ///
    /// ```compile_fail,E0277
    /// use eqx_core::prelude::{App, AppExit, ResourceAccess};
    ///
    /// let mut app = App::init();
    /// let _ = app
    ///     .context_mut()
    ///     .insert_resource(AppExit::Success, ResourceAccess::ReadOnly);
    /// ```
    pub fn insert_resource<R: Resource>(
        &mut self,
        resource: R,
        access: ResourceAccess,
    ) -> Result<(), ResourceAccessError> {
        self.resources.insert(self.active_owner, access, resource)
    }

    /// Removes and returns a singleton resource if present and permitted by
    /// ownership and [`ResourceAccess`].
    ///
    /// Succeeds for the resource's owner or when the resource was inserted
    /// with [`ResourceAccess::Public`]. Otherwise leaves the resource intact
    /// and returns `Err(`[`ResourceAccessError::NotPublic`]`)`.
    pub fn remove_resource<R: Resource>(&mut self) -> Result<Option<R>, ResourceAccessError> {
        self.resources.remove(self.active_owner)
    }

    /// Returns an immutable reference to the resource of type `R`, if present.
    pub fn resource<R: Resource>(&self) -> Option<&R> {
        self.resources.get()
    }

    /// Returns a mutable reference to the resource of type `R`, if present and
    /// permitted by ownership and [`ResourceAccess`].
    ///
    /// Preserves the resource's original owner and access policy. Returns
    /// `Err(`[`ResourceAccessError::ReadOnly`]`)` if a non-owner attempts to
    /// mutably borrow a [`ResourceAccess::ReadOnly`] resource.
    pub fn resource_mut<R: Resource>(&mut self) -> Result<Option<&mut R>, ResourceAccessError> {
        self.resources.get_mut(self.active_owner)
    }

    /// Returns `true` if a resource of type `R` is currently registered.
    pub fn has_resource<R: Resource>(&self) -> bool {
        self.resources.contains::<R>()
    }

    /// Broadcasts an event of type `E` to all modules reading with an
    /// [`EventCursor<E>`].
    ///
    /// Resources cannot be sent as events:
    ///
    /// ```compile_fail,E0277
    /// use eqx_core::prelude::{App, Resource};
    ///
    /// struct MyResource;
    /// impl Resource for MyResource {}
    ///
    /// let mut app = App::init();
    /// app.context_mut().send_event(MyResource);
    /// ```
    pub fn send_event<E: Event>(&mut self, event: E) {
        self.events.send(event);
    }

    /// Iterates over unread events of type `E` for `cursor`, advancing
    /// `cursor` by one sequence number for each yielded item.
    pub fn read_events<'a, E: Event>(
        &'a self,
        cursor: &'a mut EventCursor<E>,
    ) -> impl Iterator<Item = &'a E> {
        self.events.read(cursor)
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
