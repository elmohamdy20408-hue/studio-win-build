// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah and Concat contributors

//! The native interface, interpreted at runtime instead of codegen-compiled.
//!
//! The generated Slint module for the compiled app is 77 MB of Rust and its
//! rustc front-end does not fit in this machine's 2 GB of RAM, so this crate
//! loads the same `app.slint` through `slint-interpreter` and exposes the
//! same typed surface (structs, enums, globals, `App`) to the controllers.
//! The `shim_data`/`shim_wrappers` modules are generated from the .slint
//! sources by `crates/concat-ui/shim/gen.py`; this file is the hand-written
//! core: the `App` handle and the trait impls that let the controllers keep
//! calling `app.global::<T>()`, `app.window()`, `app.as_weak()` unchanged.

#![allow(missing_docs)]

pub mod resources;
mod shim_data;
mod shim_wrappers;

pub use shim_data::*;
pub use shim_wrappers::*;

use slint_interpreter::ComponentInstance;

pub struct App {
    inner: ComponentInstance,
}

impl Clone for App {
    fn clone(&self) -> Self {
        App {
            inner: slint::ComponentHandle::clone_strong(&self.inner),
        }
    }
}

impl App {
    pub fn new() -> Result<Self, slint::PlatformError> {
        let mut compiler = slint_interpreter::Compiler::default();
        let path = resources::resource_path("crates/concat/ui/app.slint");
        let result = spin_on::spin_on(compiler.build_from_path(&path));
        for diagnostic in result.diagnostics() {
            eprintln!("slint diagnostic: {diagnostic}");
        }
        if result.has_errors() {
            return Err(slint::PlatformError::Other(
                "app.slint failed to compile in the interpreter".into(),
            ));
        }
        let definition = result.component("App").ok_or_else(|| {
            slint::PlatformError::Other("App component not found in app.slint".into())
        })?;
        let inner = definition
            .create()
            .map_err(|e| slint::PlatformError::Other(format!("create App: {e}").into()))?;
        Ok(App { inner })
    }
}

impl slint::StrongHandle for App {
    type WeakInner = Option<slint::Weak<ComponentInstance>>;
    fn upgrade_from_weak_inner(inner: &Self::WeakInner) -> Option<Self> {
        inner.as_ref()?.upgrade().map(|inner| App { inner })
    }
}

impl slint::ComponentHandle for App {
    fn as_weak(&self) -> slint::Weak<Self> {
        slint::Weak::new(Some(slint::ComponentHandle::as_weak(&self.inner)))
    }
    fn clone_strong(&self) -> Self {
        self.clone()
    }
    fn show(&self) -> Result<(), slint::PlatformError> {
        slint::ComponentHandle::show(&self.inner)
    }
    fn hide(&self) -> Result<(), slint::PlatformError> {
        slint::ComponentHandle::hide(&self.inner)
    }
    fn window(&self) -> &slint::Window {
        slint::ComponentHandle::window(&self.inner)
    }
    fn run(&self) -> Result<(), slint::PlatformError> {
        slint::ComponentHandle::run(&self.inner)
    }
    fn global<'a, T: slint::Global<'a, Self>>(&'a self) -> T {
        T::get(self)
    }
}
