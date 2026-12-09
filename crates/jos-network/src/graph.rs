//! Network graph, builder, and storage component.

use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::rc::Rc;

use indexmap::IndexMap;
use jos_core::{Action, ComponentMapFactory, CoreValidations};
use jos_resource::ResourceAmount;
use jos_storage::{
    Actor, ActorId, RootStorage, RootStorageImpl, Storage, StorageHandle, TrackedResource,
};

use crate::energy::{EnergyNetworkComponentImpl, EnergyProvider};

/// Shared network handle.
#[derive(Clone)]
pub struct NetworkHandle {
    inner: Rc<RefCell<NetworkInner>>,
}

struct NetworkInner {
    components: IndexMap<TypeId, Box<dyn NetworkComponent>>,
}

/// Network component lifecycle.
pub trait NetworkComponent: Any {
    /// Container added.
    fn on_container_added(&mut self, container: &ContainerHandle) {
        let _ = container;
    }
    /// Container removed.
    fn on_container_removed(&mut self, container: &ContainerHandle) {
        let _ = container;
    }
    /// Network removed.
    fn on_network_removed(&mut self) {}
    /// Split into `networks`.
    fn on_network_split(&mut self, networks: &[NetworkHandle]) {
        let _ = networks;
    }
    /// Merged into `new_main`.
    fn on_network_merged_with(&mut self, new_main: &NetworkHandle) {
        let _ = new_main;
    }
    /// Type-erase.
    fn as_any(&self) -> &dyn Any;
    /// Type-erase mut.
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

/// A network.
pub trait Network {
    /// Add container.
    fn add_container(&self, container: &ContainerHandle);
    /// Remove container.
    fn remove_container(&self, container: &ContainerHandle);
    /// Tear down.
    fn remove(&self);
    /// Split notification.
    fn split(&self, networks: &[NetworkHandle]);
    /// Merge notification.
    fn merge(&self, network: &NetworkHandle);
}

impl NetworkHandle {
    /// Same network (handle identity).
    #[must_use]
    pub fn ptr_eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.inner, &other.inner)
    }

    /// Whether both handles are the same network.
    #[must_use]
    pub fn same(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.inner, &other.inner)
    }

    /// Build from a factory.
    #[must_use]
    pub fn create(factory: &ComponentMapFactory<NetworkHandle>) -> Self {
        let handle = Self {
            inner: Rc::new(RefCell::new(NetworkInner {
                components: IndexMap::new(),
            })),
        };
        let map = factory.build_component_map(&handle);
        // ComponentMap stores Box<dyn Any>; we need NetworkComponent.
        // Factories are registered to produce concrete types that impl NetworkComponent.
        // We re-wrap by taking ownership via a side channel: NetworkFactory stores
        // typed constructors. See NetworkFactory.
        let _ = map;
        handle
    }

    fn insert_component<T: NetworkComponent + 'static>(&self, component: T) {
        self.inner
            .borrow_mut()
            .components
            .insert(TypeId::of::<T>(), Box::new(component));
    }

    /// Borrow a component.
    pub fn with_component<T, F, U>(&self, f: F) -> U
    where
        T: NetworkComponent + 'static,
        F: FnOnce(&T) -> U,
    {
        let inner = self.inner.borrow();
        let type_name = std::any::type_name::<T>();
        let boxed = inner
            .components
            .get(&TypeId::of::<T>())
            .unwrap_or_else(|| panic!("Component not present: {type_name}"));
        let c = boxed
            .as_any()
            .downcast_ref::<T>()
            .expect("component type mismatch");
        f(c)
    }

    /// Mutably borrow a component.
    pub fn with_component_mut<T, F, U>(&self, f: F) -> U
    where
        T: NetworkComponent + 'static,
        F: FnOnce(&mut T) -> U,
    {
        let mut inner = self.inner.borrow_mut();
        let type_name = std::any::type_name::<T>();
        let boxed = inner
            .components
            .get_mut(&TypeId::of::<T>())
            .unwrap_or_else(|| panic!("Component not present: {type_name}"));
        let c = boxed
            .as_any_mut()
            .downcast_mut::<T>()
            .expect("component type mismatch");
        f(c)
    }
}

impl Network for NetworkHandle {
    fn add_container(&self, container: &ContainerHandle) {
        let mut inner = self.inner.borrow_mut();
        for c in inner.components.values_mut() {
            c.on_container_added(container);
        }
    }
    fn remove_container(&self, container: &ContainerHandle) {
        let mut inner = self.inner.borrow_mut();
        for c in inner.components.values_mut() {
            c.on_container_removed(container);
        }
    }
    fn remove(&self) {
        let mut inner = self.inner.borrow_mut();
        for c in inner.components.values_mut() {
            c.on_network_removed();
        }
    }
    fn split(&self, networks: &[NetworkHandle]) {
        let mut inner = self.inner.borrow_mut();
        for c in inner.components.values_mut() {
            c.on_network_split(networks);
        }
    }
    fn merge(&self, network: &NetworkHandle) {
        let mut inner = self.inner.borrow_mut();
        for c in inner.components.values_mut() {
            c.on_network_merged_with(network);
        }
    }
}

impl std::fmt::Debug for NetworkHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("NetworkHandle")
            .field(&Rc::as_ptr(&self.inner))
            .finish()
    }
}

impl PartialEq for NetworkHandle {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.inner, &other.inner)
    }
}

impl Eq for NetworkHandle {}

impl std::hash::Hash for NetworkHandle {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        Rc::as_ptr(&self.inner).hash(state);
    }
}

/// Factory that builds networks with graph/energy/storage components.
pub struct NetworkFactory {
    build: Box<dyn Fn() -> NetworkHandle>,
}

impl NetworkFactory {
    /// From a component map factory — unused; prefer [`Self::standard`].
    #[must_use]
    pub fn new(_factory: ComponentMapFactory<NetworkHandle>) -> Self {
        Self::standard()
    }

    /// Graph + energy + storage.
    #[must_use]
    pub fn standard() -> Self {
        Self {
            build: Box::new(|| {
                let handle = NetworkHandle {
                    inner: Rc::new(RefCell::new(NetworkInner {
                        components: IndexMap::new(),
                    })),
                };
                handle.insert_component(GraphNetworkComponentImpl::new(handle.clone()));
                handle.insert_component(EnergyNetworkComponentImpl::new());
                handle.insert_component(StorageNetworkComponentImpl::new());
                handle
            }),
        }
    }

    /// Create a network.
    #[must_use]
    pub fn create(&self) -> NetworkHandle {
        (self.build)()
    }
}

/// Node attached to at most one network.
pub trait NetworkNode {
    /// Current network.
    fn network(&self) -> Option<NetworkHandle>;
    /// Set network.
    fn set_network(&self, network: Option<NetworkHandle>);
    /// Optional energy provider handle.
    fn energy_provider(&self) -> Option<Rc<dyn EnergyProvider>> {
        None
    }
    /// Optional storage handle exposed to the network.
    fn storage_provider(&self) -> Option<StorageHandle<NodeResource>> {
        None
    }
}

/// Resource type used by the default network (string item ids).
/// Tests may use a different network generic... we fix to a type alias.
pub type NodeResource = String;

/// Container wrapping a node.
pub type ContainerHandle = Rc<RefCell<SimpleContainer>>;

/// Simple container.
pub struct SimpleContainer {
    /// Node.
    pub node: Rc<dyn NetworkNode>,
    /// Optional graph key.
    pub key: Option<String>,
    /// Split re-init priority.
    pub priority: i32,
}

impl SimpleContainer {
    /// Wrap a node.
    #[must_use]
    pub fn new(node: Rc<dyn NetworkNode>) -> ContainerHandle {
        Rc::new(RefCell::new(Self {
            node,
            key: None,
            priority: 0,
        }))
    }
}

/// Graph listener.
pub trait GraphListener {
    /// Added.
    fn on_container_added(&mut self, container: &ContainerHandle);
    /// Removed.
    fn on_container_removed(&mut self, container: &ContainerHandle);
}

/// Graph component.
pub trait GraphNetworkComponent {
    /// All containers.
    fn containers(&self) -> Vec<ContainerHandle>;
    /// Lookup by key.
    fn container(&self, key: &str) -> Option<ContainerHandle>;
}

/// Graph implementation.
pub struct GraphNetworkComponentImpl {
    network: NetworkHandle,
    containers: Vec<ContainerHandle>,
    by_key: std::collections::HashMap<String, ContainerHandle>,
    listeners: Vec<Box<dyn GraphListener>>,
}

impl GraphNetworkComponentImpl {
    /// Construct.
    #[must_use]
    pub fn new(network: NetworkHandle) -> Self {
        Self {
            network,
            containers: Vec::new(),
            by_key: std::collections::HashMap::new(),
            listeners: Vec::new(),
        }
    }

    /// Add a listener.
    pub fn add_listener(&mut self, listener: Box<dyn GraphListener>) {
        self.listeners.push(listener);
    }
}

impl GraphNetworkComponent for GraphNetworkComponentImpl {
    fn containers(&self) -> Vec<ContainerHandle> {
        self.containers.clone()
    }
    fn container(&self, key: &str) -> Option<ContainerHandle> {
        self.by_key.get(key).cloned()
    }
}

impl NetworkComponent for GraphNetworkComponentImpl {
    fn on_container_added(&mut self, container: &ContainerHandle) {
        let _network = &self.network;
        self.containers.push(container.clone());
        if let Some(key) = &container.borrow().key {
            self.by_key.insert(key.clone(), container.clone());
        }
        for l in &mut self.listeners {
            l.on_container_added(container);
        }
    }
    fn on_container_removed(&mut self, container: &ContainerHandle) {
        self.containers.retain(|c| !Rc::ptr_eq(c, container));
        if let Some(key) = &container.borrow().key {
            self.by_key.remove(key);
        }
        for l in &mut self.listeners {
            l.on_container_removed(container);
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

impl NetworkComponent for EnergyNetworkComponentImpl {
    fn on_container_added(&mut self, container: &ContainerHandle) {
        if let Some(p) = container.borrow().node.energy_provider() {
            crate::energy::EnergyNetworkComponent::add_provider(self, p);
        }
    }
    fn on_container_removed(&mut self, container: &ContainerHandle) {
        if let Some(p) = container.borrow().node.energy_provider() {
            crate::energy::EnergyNetworkComponent::remove_provider(self, &p);
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// Storage network component: a [`jos_storage::RootStorage`] of item ids (strings).
pub struct StorageNetworkComponentImpl {
    root: RootStorageImpl<String>,
}

impl StorageNetworkComponentImpl {
    /// Empty.
    #[must_use]
    pub fn new() -> Self {
        Self {
            root: RootStorageImpl::new(),
        }
    }

    /// Inner root.
    pub fn root_mut(&mut self) -> &mut RootStorageImpl<String> {
        &mut self.root
    }

    /// Inner root.
    #[must_use]
    pub fn root(&self) -> &RootStorageImpl<String> {
        &self.root
    }
}

impl Default for StorageNetworkComponentImpl {
    fn default() -> Self {
        Self::new()
    }
}

impl NetworkComponent for StorageNetworkComponentImpl {
    fn on_container_added(&mut self, container: &ContainerHandle) {
        if let Some(storage) = container.borrow().node.storage_provider() {
            self.root.add_source(storage);
        }
    }
    fn on_container_removed(&mut self, container: &ContainerHandle) {
        if let Some(storage) = container.borrow().node.storage_provider() {
            self.root.remove_source(&storage);
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

impl Storage<String> for StorageNetworkComponentImpl {
    fn extract(
        &mut self,
        resource: &String,
        amount: i64,
        action: Action,
        actor: &dyn Actor,
    ) -> i64 {
        self.root.extract(resource, amount, action, actor)
    }
    fn insert(&mut self, resource: &String, amount: i64, action: Action, actor: &dyn Actor) -> i64 {
        self.root.insert(resource, amount, action, actor)
    }
    fn get_all(&self) -> Vec<ResourceAmount<String>> {
        self.root.get_all()
    }
    fn get_stored(&self) -> i64 {
        self.root.get_stored()
    }
    fn find_tracked_resource_by_actor_type(
        &self,
        resource: &String,
        actor_type: ActorId,
    ) -> Option<TrackedResource> {
        self.root
            .find_tracked_resource_by_actor_type(resource, actor_type)
    }
}

/// Connection scan result.
#[derive(Clone)]
pub struct Connections {
    /// Reachable from pivot.
    pub found_entries: Vec<ContainerHandle>,
    /// Newly found vs existing.
    pub new_entries: Vec<ContainerHandle>,
    /// Existing not found.
    pub removed_entries: Vec<ContainerHandle>,
}

/// Discovers connections.
pub trait ConnectionProvider {
    /// BFS/scan from pivot.
    fn find_connections(
        &self,
        pivot: &ContainerHandle,
        existing: &[ContainerHandle],
    ) -> Connections;
    /// Stable order.
    fn sort_deterministically(&self, containers: &[ContainerHandle]) -> Vec<ContainerHandle>;
}

/// In-memory connection graph (RS2 test `ConnectionProviderImpl`).
#[derive(Default)]
pub struct TestConnectionProvider {
    connections: std::collections::HashMap<usize, Vec<ContainerHandle>>,
    allowed: Vec<ContainerHandle>,
}

fn ptr(c: &ContainerHandle) -> usize {
    Rc::as_ptr(c) as usize
}

impl TestConnectionProvider {
    /// Empty.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Register containers.
    pub fn with(&mut self, containers: &[ContainerHandle]) -> &mut Self {
        for c in containers {
            if self.allowed.iter().any(|a| Rc::ptr_eq(a, c)) {
                panic!("duplicate container");
            }
            self.allowed.push(c.clone());
        }
        self
    }

    /// Bidirectional edge.
    pub fn connect(&mut self, from: &ContainerHandle, to: &ContainerHandle) -> &mut Self {
        self.do_connect(from, to);
        self.do_connect(to, from);
        self
    }

    /// One-way edge.
    pub fn connect_oneway(&mut self, from: &ContainerHandle, to: &ContainerHandle) -> &mut Self {
        self.do_connect(from, to);
        self
    }

    fn do_connect(&mut self, from: &ContainerHandle, to: &ContainerHandle) {
        self.connections
            .entry(ptr(from))
            .or_default()
            .push(to.clone());
    }

    fn depth_scan(&self, found: &mut Vec<ContainerHandle>, from: &ContainerHandle) {
        if found.iter().any(|c| Rc::ptr_eq(c, from)) {
            return;
        }
        found.push(from.clone());
        if let Some(neigh) = self.connections.get(&ptr(from)) {
            for n in neigh {
                self.depth_scan(found, n);
            }
        }
    }
}

impl ConnectionProvider for TestConnectionProvider {
    fn find_connections(
        &self,
        pivot: &ContainerHandle,
        existing: &[ContainerHandle],
    ) -> Connections {
        if !self.allowed.iter().any(|a| Rc::ptr_eq(a, pivot)) {
            panic!("pivot not allowed");
        }
        let mut found = Vec::new();
        self.depth_scan(&mut found, pivot);
        let new_entries = found
            .iter()
            .filter(|e| !existing.iter().any(|x| Rc::ptr_eq(x, e)))
            .cloned()
            .collect();
        let removed_entries = existing
            .iter()
            .filter(|e| !found.iter().any(|x| Rc::ptr_eq(x, e)))
            .cloned()
            .collect();
        Connections {
            found_entries: found,
            new_entries,
            removed_entries,
        }
    }

    fn sort_deterministically(&self, containers: &[ContainerHandle]) -> Vec<ContainerHandle> {
        let mut v = containers.to_vec();
        v.sort_by_key(|c| {
            self.allowed
                .iter()
                .position(|a| Rc::ptr_eq(a, c))
                .unwrap_or(usize::MAX)
        });
        v
    }
}

/// Network builder.
pub trait NetworkBuilder {
    /// Initialize an unconnected container.
    fn initialize(&self, container: &ContainerHandle, connections: &dyn ConnectionProvider)
        -> bool;
    /// Remove a container.
    fn remove(&self, container: &ContainerHandle, connections: &dyn ConnectionProvider);
    /// Update connections of an already-networked container.
    fn update(&self, container: &ContainerHandle, connections: &dyn ConnectionProvider);
}

/// Builder implementation.
pub struct NetworkBuilderImpl {
    factory: NetworkFactory,
}

impl NetworkBuilderImpl {
    /// Construct.
    #[must_use]
    pub fn new(factory: NetworkFactory) -> Self {
        Self { factory }
    }

    /// Standard factory.
    #[must_use]
    pub fn standard() -> Self {
        Self::new(NetworkFactory::standard())
    }

    fn merge_networks_of_nodes(
        &self,
        connection_provider: &dyn ConnectionProvider,
        pivot: &ContainerHandle,
        found_entries: &[ContainerHandle],
        pivot_already_has_network: bool,
    ) {
        let pivot_network = if pivot_already_has_network {
            pivot
                .borrow()
                .node
                .network()
                .expect("Pivot must have network")
        } else {
            self.find_pivot_network_for_merge(connection_provider, pivot, found_entries)
                .unwrap_or_else(|| self.create_network(pivot))
        };

        let mut merged_networks = Vec::new();
        for entry in connection_provider.sort_deterministically(found_entries) {
            let in_pivot = pivot_network.with_component(|g: &GraphNetworkComponentImpl| {
                g.containers().iter().any(|c| Rc::ptr_eq(c, &entry))
            });
            if !in_pivot {
                if let Some(old) = self.merge_network_of_node(&pivot_network, &entry) {
                    merged_networks.push(old);
                }
            }
        }
        for mn in merged_networks {
            mn.merge(&pivot_network);
        }
    }

    fn merge_network_of_node(
        &self,
        new_network: &NetworkHandle,
        entry: &ContainerHandle,
    ) -> Option<NetworkHandle> {
        let old = entry.borrow().node.network();
        entry.borrow().node.set_network(Some(new_network.clone()));
        if let Some(ref old_n) = old {
            old_n.remove_container(entry);
        }
        new_network.add_container(entry);
        old
    }

    fn create_network(&self, container: &ContainerHandle) -> NetworkHandle {
        let network = self.factory.create();
        container.borrow().node.set_network(Some(network.clone()));
        network.add_container(container);
        network
    }

    fn find_pivot_network_for_merge(
        &self,
        connection_provider: &dyn ConnectionProvider,
        added: &ContainerHandle,
        found: &[ContainerHandle],
    ) -> Option<NetworkHandle> {
        for entry in connection_provider.sort_deterministically(found) {
            if Rc::ptr_eq(&entry, added) {
                continue;
            }
            if let Some(n) = entry.borrow().node.network() {
                return Some(n);
            }
        }
        None
    }

    fn find_pivot_node_for_remove(
        &self,
        connection_provider: &dyn ConnectionProvider,
        removed: &ContainerHandle,
        containers: &[ContainerHandle],
    ) -> Option<ContainerHandle> {
        connection_provider
            .sort_deterministically(containers)
            .into_iter()
            .find(|entry| !Rc::ptr_eq(entry, removed))
    }

    fn split_networks(
        &self,
        connection_provider: &dyn ConnectionProvider,
        removed_entries: &[ContainerHandle],
        removed_entry: &ContainerHandle,
    ) {
        let network_of_removed = removed_entry
            .borrow()
            .node
            .network()
            .expect("Network of removed node cannot be empty");

        let mut sorted = connection_provider.sort_deterministically(removed_entries);
        sorted.sort_by_key(|c| std::cmp::Reverse(c.borrow().priority));
        for e in &sorted {
            e.borrow()
                .node
                .network()
                .expect("Network of resulting removed node cannot be empty");
            e.borrow().node.network().unwrap().remove_container(e);
            e.borrow().node.set_network(None);
        }

        let mut resulting = Vec::new();
        for e in &sorted {
            if Rc::ptr_eq(e, removed_entry) {
                continue;
            }
            if self.initialize(e, connection_provider) {
                if let Some(n) = e.borrow().node.network() {
                    resulting.push(n);
                }
            }
        }
        if !resulting.is_empty() {
            network_of_removed.split(&resulting);
        }
    }
}

impl NetworkBuilder for NetworkBuilderImpl {
    fn initialize(
        &self,
        container: &ContainerHandle,
        connection_provider: &dyn ConnectionProvider,
    ) -> bool {
        if container.borrow().node.network().is_some() {
            return false;
        }
        let connections = connection_provider.find_connections(container, &[]);
        CoreValidations::validate_empty(
            &connections.removed_entries,
            "Cannot have removed entries when starting from empty existing connections",
        );
        self.merge_networks_of_nodes(
            connection_provider,
            container,
            &connections.found_entries,
            false,
        );
        true
    }

    fn remove(&self, container: &ContainerHandle, connection_provider: &dyn ConnectionProvider) {
        let network = container
            .borrow()
            .node
            .network()
            .expect("Cannot remove node that has no network yet");
        let containers = network.with_component(|g: &GraphNetworkComponentImpl| g.containers());
        let pivot = self.find_pivot_node_for_remove(connection_provider, container, &containers);
        if pivot.is_none() {
            network.remove();
            container.borrow().node.set_network(None);
            return;
        }
        let connections = connection_provider.find_connections(&pivot.unwrap(), &containers);
        // removed container should be in removed_entries
        self.split_networks(connection_provider, &connections.removed_entries, container);
    }

    fn update(&self, container: &ContainerHandle, connection_provider: &dyn ConnectionProvider) {
        let network = container
            .borrow()
            .node
            .network()
            .expect("Cannot update node that has no network yet");
        let containers = network.with_component(|g: &GraphNetworkComponentImpl| g.containers());
        let connections = connection_provider.find_connections(container, &containers);
        self.split_networks(connection_provider, &connections.removed_entries, container);
        self.merge_networks_of_nodes(
            connection_provider,
            container,
            &connections.found_entries,
            true,
        );
    }
}
