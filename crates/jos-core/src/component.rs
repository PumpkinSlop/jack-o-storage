//! Type-keyed component maps, matching RS2 `ComponentMap` / `ComponentMapFactory`.
//!
//! Java keys components by `Class`. Rust keys by `TypeId`.

use std::any::{Any, TypeId};
use std::rc::Rc;

use indexmap::IndexMap;

/// Look up a component by concrete type.
pub trait ComponentAccessor {
    /// Returns the component registered under `T`.
    ///
    /// Panics if the component is not present.
    fn get_component<T: Any>(&self) -> &T;
}

/// Insertion-ordered map of type-keyed components.
pub struct ComponentMap {
    map: IndexMap<TypeId, Box<dyn Any>>,
}

impl ComponentMap {
    /// Build from an ordered list of type-erased components.
    #[must_use]
    pub fn new(map: IndexMap<TypeId, Box<dyn Any>>) -> Self {
        Self { map }
    }

    /// Empty map.
    #[must_use]
    pub fn empty() -> Self {
        Self {
            map: IndexMap::new(),
        }
    }

    /// Insert a component. Later inserts of the same type replace the previous.
    pub fn insert<T: Any>(&mut self, component: T) {
        self.map.insert(TypeId::of::<T>(), Box::new(component));
    }

    /// All components in registration order.
    pub fn components(&self) -> impl Iterator<Item = &dyn Any> {
        self.map.values().map(|v| v.as_ref() as &dyn Any)
    }

    /// Mutable access to a component.
    ///
    /// Panics if the component is not present.
    pub fn get_component_mut<T: Any>(&mut self) -> &mut T {
        let type_name = std::any::type_name::<T>();
        self.map
            .get_mut(&TypeId::of::<T>())
            .and_then(|c| c.downcast_mut::<T>())
            .unwrap_or_else(|| panic!("Component not present: {type_name}"))
    }

    /// Iterate mutably in registration order.
    pub fn components_mut(&mut self) -> impl Iterator<Item = &mut dyn Any> {
        self.map.values_mut().map(|v| v.as_mut() as &mut dyn Any)
    }

    /// Number of registered components.
    #[must_use]
    pub fn len(&self) -> usize {
        self.map.len()
    }

    /// True when no components are registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
}

impl ComponentAccessor for ComponentMap {
    fn get_component<T: Any>(&self) -> &T {
        let type_name = std::any::type_name::<T>();
        self.map
            .get(&TypeId::of::<T>())
            .and_then(|c| c.downcast_ref::<T>())
            .unwrap_or_else(|| panic!("Component not present: {type_name}"))
    }
}

type FactoryFn<X> = Rc<dyn Fn(&X) -> Box<dyn Any>>;

/// Builds a [`ComponentMap`] from registered factories.
pub struct ComponentMapFactory<X> {
    factories: IndexMap<TypeId, FactoryFn<X>>,
}

impl<X> Default for ComponentMapFactory<X> {
    fn default() -> Self {
        Self::new()
    }
}

impl<X> ComponentMapFactory<X> {
    /// Empty factory set.
    #[must_use]
    pub fn new() -> Self {
        Self {
            factories: IndexMap::new(),
        }
    }

    /// Register a factory for component type `T`.
    pub fn add_factory<T, F>(&mut self, factory: F)
    where
        T: Any,
        F: Fn(&X) -> T + 'static,
    {
        let wrapped: FactoryFn<X> = Rc::new(move |ctx| Box::new(factory(ctx)));
        self.factories.insert(TypeId::of::<T>(), wrapped);
    }

    /// Independent copy of the factory set.
    #[must_use]
    pub fn copy(&self) -> Self {
        Self {
            factories: self.factories.clone(),
        }
    }

    /// Instantiate every registered component against `context`.
    #[must_use]
    pub fn build_component_map(&self, context: &X) -> ComponentMap {
        let mut map = IndexMap::new();
        for (id, factory) in &self.factories {
            map.insert(*id, factory(context));
        }
        ComponentMap::new(map)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::ptr_arg)]

    use super::*;
    use std::fmt::{Display, Formatter};

    struct AnImplementation;

    struct AbstractTestComponent {
        component_id: &'static str,
        given_context: String,
    }

    impl Display for AbstractTestComponent {
        fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
            write!(f, "{} {}", self.component_id, self.given_context)
        }
    }

    struct TestComponent1(AbstractTestComponent);
    impl TestComponent1 {
        fn new(ctx: &String) -> Self {
            Self(AbstractTestComponent {
                component_id: "C1",
                given_context: ctx.clone(),
            })
        }
    }

    struct TestComponent2(AbstractTestComponent);
    impl TestComponent2 {
        fn new(ctx: &String) -> Self {
            Self(AbstractTestComponent {
                component_id: "C2",
                given_context: ctx.clone(),
            })
        }
    }

    struct TestComponent3(AbstractTestComponent);
    impl TestComponent3 {
        fn new(ctx: &String) -> Self {
            Self(AbstractTestComponent {
                component_id: "C3",
                given_context: ctx.clone(),
            })
        }
    }

    #[test]
    fn should_register_factory_and_build_component_map_for_concrete_classes() {
        let mut sut = ComponentMapFactory::<String>::new();
        sut.add_factory(TestComponent1::new);
        sut.add_factory(TestComponent3::new);

        let map = sut.build_component_map(&"TEST".to_string());

        assert_eq!(
            map.get_component::<TestComponent1>().0.to_string(),
            "C1 TEST"
        );
        assert_eq!(
            map.get_component::<TestComponent3>().0.to_string(),
            "C3 TEST"
        );
        let components: Vec<String> = map
            .components()
            .map(|c| {
                if let Some(c1) = c.downcast_ref::<TestComponent1>() {
                    c1.0.to_string()
                } else if let Some(c3) = c.downcast_ref::<TestComponent3>() {
                    c3.0.to_string()
                } else {
                    unreachable!()
                }
            })
            .collect();
        assert_eq!(
            components,
            vec!["C1 TEST".to_string(), "C3 TEST".to_string()]
        );
    }

    #[test]
    fn should_register_factory_and_build_component_map_for_interfaces() {
        let mut sut = ComponentMapFactory::<String>::new();
        sut.add_factory::<AnImplementation, _>(|_| AnImplementation);

        let map = sut.build_component_map(&"TEST".to_string());
        let _: &AnImplementation = map.get_component();
    }

    #[test]
    fn should_not_be_able_to_retrieve_unregistered_component() {
        let mut sut = ComponentMapFactory::<String>::new();
        sut.add_factory(TestComponent1::new);
        sut.add_factory(TestComponent3::new);
        let map = sut.build_component_map(&"TEST".to_string());
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = map.get_component::<TestComponent2>();
        }));
        assert!(result.is_err());
    }

    #[test]
    fn test_copying() {
        let mut original = ComponentMapFactory::<String>::new();
        original.add_factory(TestComponent1::new);
        original.add_factory(TestComponent2::new);

        let mut copied = original.copy();
        copied.add_factory(TestComponent3::new);

        let original_components: Vec<String> = original
            .build_component_map(&"original".to_string())
            .components()
            .map(|c| {
                if let Some(c1) = c.downcast_ref::<TestComponent1>() {
                    c1.0.to_string()
                } else if let Some(c2) = c.downcast_ref::<TestComponent2>() {
                    c2.0.to_string()
                } else {
                    unreachable!()
                }
            })
            .collect();
        assert_eq!(
            original_components,
            vec!["C1 original".to_string(), "C2 original".to_string()]
        );

        let copied_components: Vec<String> = copied
            .build_component_map(&"copied".to_string())
            .components()
            .map(|c| {
                if let Some(c1) = c.downcast_ref::<TestComponent1>() {
                    c1.0.to_string()
                } else if let Some(c2) = c.downcast_ref::<TestComponent2>() {
                    c2.0.to_string()
                } else if let Some(c3) = c.downcast_ref::<TestComponent3>() {
                    c3.0.to_string()
                } else {
                    unreachable!()
                }
            })
            .collect();
        assert_eq!(
            copied_components,
            vec![
                "C1 copied".to_string(),
                "C2 copied".to_string(),
                "C3 copied".to_string()
            ]
        );
    }
}
