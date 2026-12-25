# PAP Rune DU0 synthetic navigation candidate

This candidate is an independent, unpublished workspace inside the existing desktop tree. It is not the production client. It uses the shared pure D1/D2 navigation and client-state source modules. It does not link PAP storage/runtime or GPUI, connect to Manager, open a database, or perform real operations. The original GPUI client and its lockfile are unchanged apart from the extracted navigation module, whose public export remains the same.

Frozen research candidate: Rune/Rune Kit Core `080b6271e3f0d3e15b2d7c0a718265217a6a8084`, Rune Components and contracts `76f03286c2d715700f2954274367765aee7808b2` (unreleased 0.1.0), Rust 1.100.1. This is not a shared three-product production version decision, nor a performance claim. Components supply the button and source notice. Product-specific shell uses existing PAP canvas/accent and synthetic data.

DU0 covers the six-page navigation and default read-only synthetic projection of the existing fixture. Filtering/refresh/detail interactions, historical data, worker lifecycle, native IME/accessibility and physical device performance remain subsequent DU1/DU2 work. No actual user data, credentials or files are used.

CI independently checks the pinned lock, absence of GPUI and storage/runtime, format, check, tests, Clippy, build and six headless navigation snapshots. Existing GPUI Desktop CI and service-side checks remain required. CI screenshots and element tree are not physical native window evidence. See [ADR 0010](../../../docs/adr/0010-rune-desktop-rewrite.md).
