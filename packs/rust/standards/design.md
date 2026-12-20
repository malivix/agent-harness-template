# Rust supplement to Design

Status: **Proposed**
Owner: the owner
Date: 2026-12-05

Rust rules that add to the standards pack's `docs/standards/design.md`. The owner has not approved them. Rule IDs are shared with the template and never reused. Each rule states only what its lint checks; the lints are on in the pack's `Cargo.toml.fragment` or `clippy.toml`.

## 1. Checks for template rules

| Template rule | Rust check |
| --- | --- |
| DES-13 | `check:clippy (disallowed_types, disallowed_methods)`; a std `HashMap` or `HashSet` with the default hasher |
| DES-14 | `check:clippy (iter_over_hash_type)`; `#[expect(clippy::iter_over_hash_type, reason = "order free: ...")]`; output from a `BTreeMap` or a sorted `Vec` |
| DES-17 | `check:clippy (disallowed_methods)` on `Vec::insert`, `Vec::remove`, `String::insert`, `String::insert_str`; use `VecDeque`, `swap_remove` or `retain` |
| DES-20 | `check:clippy (cast_possible_truncation, cast_possible_wrap, cast_sign_loss, manual_midpoint)`; `try_from`, `midpoint` |
| DES-21 | `check:clippy (regex_creation_in_loops)` |

Pattern table forms: a `type` alias is never a newtype; typestate steps consume `self`; one swappable operation is a closure or `Fn` parameter; open plug-ins are a trait object (CODE-23); the scoped guard is RAII (DES-10); thread-shared plain data uses `std::sync::Mutex` or an atomic (DES-08).

## 2. Ownership and shared state

### DES-07 A clone is a decision, not a borrow-checker fix

- Rule: Clone an `Rc` or `Arc` as `Rc::clone(&x)` or `Arc::clone(&x)`, so a cheap pointer clone reads differently from a deep copy.
- Checked by: `check:clippy (clone_on_ref_ptr)`.

### DES-08 Shared mutable state has one named shape

- Rule: A single flag or number shared between threads is an atomic, not a `Mutex`; a `Mutex` used with a `Condvar` takes a reasoned `#[expect]`. A lock guard is never bound to `_`.
- Checked by: `check:clippy (mutex_atomic, mutex_integer, let_underscore_lock)`.

### DES-10 Drop is small, cannot fail and cannot block

- Rule: Never skip a destructor with `mem::forget`.
- Checked by: `check:clippy (mem_forget)`.

## 3. Collections

### DES-11 Use the plain std collection

- Rule: Never `LinkedList`, a `Box` around a collection, a `Vec` of `Box`, `Option<Option<T>>`, or `Rc` or `Arc` around `String` or `Vec`.
- Checked by: `check:clippy (disallowed_types, rc_buffer, linkedlist, box_collection, vec_box, option_option)`.
