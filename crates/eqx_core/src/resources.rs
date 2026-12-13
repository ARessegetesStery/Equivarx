use crate::module::ModuleId;
use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::fmt;

/// Marker trait for typed singleton state stored in [`crate::context::AppContext`].
///
/// Intentionally has no blanket implementation so resources remain distinct
/// from [`crate::events::Event`] payloads at compile time.
pub trait Resource: Send + Sync + 'static {}

/// Permission policy governing how callers other than a resource's creator may
/// interact with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourcePermission {
    /// Creator has full access; other callers may only read (`&R`).
    ReadOnly,
    /// Creator has full access; other callers may read and mutate (`&mut R`),
    /// but may not remove the resource.
    ReadWrite,
    /// Every caller has the same read, write, and removal access as the creator.
    Public,
}

/// Error returned when a resource operation violates uniqueness or permission rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// A resource of this type is already registered.
    AlreadyExists,
    /// Caller attempted to mutably borrow a [`ResourcePermission::ReadOnly`]
    /// resource owned by another caller.
    ReadOnly,
    /// Caller attempted to remove a non-[`ResourcePermission::Public`] resource
    /// owned by another caller; only the resource's owner may remove it.
    OwnerOnlyRemoval,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AlreadyExists => f.write_str("resource of this type already exists"),
            Self::ReadOnly => f.write_str("resource is read-only to non-owners"),
            Self::OwnerOnlyRemoval => {
                f.write_str("only the resource owner can remove a non-public resource")
            }
        }
    }
}

impl std::error::Error for Error {}

/// Identifies who inserted a resource entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResourceOwner {
    /// Inserted outside `App::run` (on the `App` builder or host context).
    Host,
    /// Inserted while the active [`crate::runner::Runner`] was driving `App::run`.
    Runner,
    /// Inserted while the module with this [`ModuleId`] was executing.
    Module(ModuleId),
}

struct ResourceEntry {
    owner: ResourceOwner,
    permission: ResourcePermission,
    value: Box<dyn Any + Send + Sync>,
}

/// Internal type-keyed singleton resource map owned by [`crate::context::AppContext`].
#[derive(Default)]
pub(crate) struct Resources {
    entries: HashMap<TypeId, ResourceEntry>,
}

impl Resources {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn insert<R: Resource>(
        &mut self,
        owner: ResourceOwner,
        permission: ResourcePermission,
        resource: R,
    ) -> Result<(), Error> {
        let key = TypeId::of::<R>();
        if self.entries.contains_key(&key) {
            return Err(Error::AlreadyExists);
        }
        self.entries.insert(
            key,
            ResourceEntry {
                owner,
                permission,
                value: Box::new(resource),
            },
        );
        Ok(())
    }

    pub(crate) fn get<R: Resource>(&self) -> Option<&R> {
        self.entries.get(&TypeId::of::<R>()).map(|entry| {
            entry
                .value
                .downcast_ref::<R>()
                .expect("resource TypeId invariant violated")
        })
    }

    pub(crate) fn get_mut<R: Resource>(
        &mut self,
        caller: ResourceOwner,
    ) -> Result<Option<&mut R>, Error> {
        let Some(entry) = self.entries.get_mut(&TypeId::of::<R>()) else {
            return Ok(None);
        };
        if entry.owner != caller && entry.permission == ResourcePermission::ReadOnly {
            return Err(Error::ReadOnly);
        }
        Ok(Some(
            entry
                .value
                .downcast_mut::<R>()
                .expect("resource TypeId invariant violated"),
        ))
    }

    pub(crate) fn remove<R: Resource>(
        &mut self,
        caller: ResourceOwner,
    ) -> Result<Option<R>, Error> {
        let key = TypeId::of::<R>();
        let Some(entry) = self.entries.get(&key) else {
            return Ok(None);
        };
        if entry.owner != caller && entry.permission != ResourcePermission::Public {
            return Err(Error::OwnerOnlyRemoval);
        }
        let removed = self
            .entries
            .remove(&key)
            .expect("resource entry existed before removal");
        let boxed = removed
            .value
            .downcast::<R>()
            .expect("resource TypeId invariant violated");
        Ok(Some(*boxed))
    }

    pub(crate) fn contains<R: Resource>(&self) -> bool {
        self.entries.contains_key(&TypeId::of::<R>())
    }
}

#[cfg(test)]
mod tests {
    use super::{Error, Resource, ResourceOwner, ResourcePermission, Resources};
    use crate::module::ModuleId;

    #[derive(Debug, PartialEq, Eq)]
    struct Config(u32);
    impl Resource for Config {}

    #[derive(Debug, PartialEq, Eq)]
    struct Counter(u32);
    impl Resource for Counter {}

    #[derive(Debug, PartialEq, Eq)]
    struct SharedTag(&'static str);
    impl Resource for SharedTag {}

    fn assert_send_sync<T: Send + Sync>() {}

    #[test]
    fn resources_is_send_and_sync() {
        assert_send_sync::<Resources>();
    }

    #[test]
    fn access_matrix_enforces_insert_read_mutate_and_remove() {
        let host = ResourceOwner::Host;
        let runner = ResourceOwner::Runner;
        let mod_a = ResourceOwner::Module(ModuleId::new(0));
        let mod_b = ResourceOwner::Module(ModuleId::new(1));

        let mut resources = Resources::new();

        // Absent resource returns Ok(None) on get_mut and remove
        assert_eq!(resources.get_mut::<Config>(host), Ok(None));
        assert_eq!(resources.remove::<Config>(host), Ok(None));

        // ReadOnly owned by mod_a: Host and Runner (non-owners) cannot mutate or remove
        assert_eq!(
            resources.insert(mod_a, ResourcePermission::ReadOnly, Config(5)),
            Ok(())
        );
        assert_eq!(resources.get_mut::<Config>(host), Err(Error::ReadOnly));
        assert_eq!(resources.get_mut::<Config>(runner), Err(Error::ReadOnly));
        assert_eq!(
            resources.remove::<Config>(host),
            Err(Error::OwnerOnlyRemoval)
        );
        assert_eq!(
            resources.remove::<Config>(runner),
            Err(Error::OwnerOnlyRemoval)
        );
        assert_eq!(resources.remove::<Config>(mod_a), Ok(Some(Config(5))));

        // ReadOnly owned by Host: Runner and modules cannot mutate or remove
        assert_eq!(
            resources.insert(host, ResourcePermission::ReadOnly, Config(10)),
            Ok(())
        );
        assert_eq!(
            resources.insert(host, ResourcePermission::Public, Config(99)),
            Err(Error::AlreadyExists)
        );
        assert_eq!(
            resources.insert(mod_a, ResourcePermission::Public, Config(99)),
            Err(Error::AlreadyExists)
        );
        assert_eq!(resources.get::<Config>(), Some(&Config(10)));
        assert_eq!(resources.get_mut::<Config>(runner), Err(Error::ReadOnly));
        assert_eq!(
            resources.remove::<Config>(runner),
            Err(Error::OwnerOnlyRemoval)
        );
        assert_eq!(resources.get_mut::<Config>(mod_a), Err(Error::ReadOnly));
        assert_eq!(
            resources.remove::<Config>(mod_a),
            Err(Error::OwnerOnlyRemoval)
        );
        assert_eq!(resources.get::<Config>(), Some(&Config(10)));
        *resources.get_mut::<Config>(host).unwrap().unwrap() = Config(20);
        assert_eq!(resources.remove::<Config>(host), Ok(Some(Config(20))));
        assert!(!resources.contains::<Config>());

        // ReadOnly owned by Runner: Host cannot mutate or remove
        assert_eq!(
            resources.insert(runner, ResourcePermission::ReadOnly, Config(30)),
            Ok(())
        );
        assert_eq!(resources.get_mut::<Config>(host), Err(Error::ReadOnly));
        assert_eq!(
            resources.remove::<Config>(host),
            Err(Error::OwnerOnlyRemoval)
        );
        assert_eq!(resources.remove::<Config>(runner), Ok(Some(Config(30))));

        // ReadWrite owned by mod_a: mod_b may mutate, preserving owner/permission, but may not remove
        assert_eq!(
            resources.insert(mod_a, ResourcePermission::ReadWrite, Counter(1)),
            Ok(())
        );
        resources.get_mut::<Counter>(mod_b).unwrap().unwrap().0 += 4;
        assert_eq!(resources.get::<Counter>(), Some(&Counter(5)));
        assert_eq!(
            resources.remove::<Counter>(mod_b),
            Err(Error::OwnerOnlyRemoval)
        );
        assert_eq!(resources.get::<Counter>(), Some(&Counter(5)));
        assert_eq!(resources.remove::<Counter>(mod_a), Ok(Some(Counter(5))));

        // Public owned by mod_a: mod_b may mutate and remove
        assert_eq!(
            resources.insert(mod_a, ResourcePermission::Public, SharedTag("initial")),
            Ok(())
        );
        *resources.get_mut::<SharedTag>(mod_b).unwrap().unwrap() = SharedTag("updated");
        assert_eq!(
            resources.remove::<SharedTag>(mod_b),
            Ok(Some(SharedTag("updated")))
        );
        assert_eq!(resources.remove::<SharedTag>(mod_b), Ok(None));
    }
}
