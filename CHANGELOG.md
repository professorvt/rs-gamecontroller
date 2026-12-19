# CHANGELOG

Versions use the `MAJOR.MINOR.PATCH` format (the monorepo release tag is `rust-vMAJOR.MINOR.PATCH`).

## [0.1.0] - 2026-11-28

### Added
- Platform-neutral engine with `before`, `on_button`, `on_stick` and `after` hooks for 17 buttons and two sticks.
- Deadzone filtering and custom button and axis remapping (PS2 and PS3 adapters).
- External input bridge, virtual simulator and key-code driven keyboard simulator.
- Linux joystick API adapter and Windows XInput adapter (loaded at run time, no linking).
- Polling through `Manager::poll`.
