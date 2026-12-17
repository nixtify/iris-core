---
name: ffi-change
description: Change what iris-ffi exports (functions, the Phone callback interface, JSON shapes) and keep the Android app building. Use for any edit under crates/iris-ffi or to a type that crosses the boundary.
---

1. Keep the boundary narrow (docs/adr/0006): one object, one callback interface, structured values as JSON. Prefer a new JSON field over a new exported function; generated bindings then do not change.
2. Make the change and pass the `verify` skill.
3. Open the iris-core PR first. After it is merged to `main`, open the iris-android PR that moves the `core` submodule to that `main` commit and adapts the Kotlin side (`app.iris.core.CoreBridge` and the code using the changed calls). Never point the submodule at a branch commit: branches are deleted after merge.
4. In both PR descriptions, link the other PR and say which side must be merged first.
