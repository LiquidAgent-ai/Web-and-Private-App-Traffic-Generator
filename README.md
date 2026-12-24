# Zscaler Lab — Persona Traffic Generator

A self-contained desktop application that generates realistic browser traffic for Zscaler lab tenants using selectable personas, configurable private app FQDNs, and policy-challenging user behaviors.

Each instance runs independently on a single machine (Windows or Linux). No controller VM, no shared-folder orchestration.

This is the Rust port of the original Python/Tkinter/Playwright application. Config JSON formats, personas, run modes, logging, and non-goals are unchanged.

---

## Features

- **Built-in personas** loaded from `config/personas/*.json` — each with unique browsing patterns, site lists, and behavioral weights
- **Realistic browsing**: Full Chromium browser with scrolling, link clicking, tab management, search engine usage, and randomized dwell times
- **Policy challenge behaviors**: AI tool access, restricted-geography sites, TLS certificate tests, phishing simulation pages, EICAR malware download tests
- **Private app testing**: GUI-defined internal FQDNs with allow/deny per persona
- **Result classification**: Automatic detection of Zscaler block pages, warnings, redirects, timeouts, DNS failures
- **Local logging**: JSONL event logs, periodic summaries, error logs, automatic screenshots on block/warning/failure
- **Run modes**: Mixed Realistic, Public Only, Private App Focus, Policy Challenge Focus
- **Behavior intensity**: Low / Medium / Aggressive controls how frequently challenge behaviors occur
- **Feature toggles**: Enable/disable AI tests, geo tests, TLS tests, phishing, malware, private apps independently

---

## Requirements

- **Rust stable** (1.85+ recommended) and Cargo
- **Google Chrome or Chromium** installed and on `PATH` (headed mode — not headless)
- A display (Windows desktop, or Linux X11/Wayland)

Optional environment variables:

| Variable | Purpose |
|----------|---------|
| `CHROME` / `GOOGLE_CHROME_BIN` / `CHROMIUM_PATH` | Explicit Chrome/Chromium binary path |

### Windows

1. Install [Rust](https://rustup.rs/) and the Visual Studio Build Tools (C++ workload).
2. Install Google Chrome or Chromium.
3. From the project root, build the release `.exe`:

```cmd
cargo build --release
```

The release binary is `target\release\persona_traffic_generator.exe`. It is a GUI executable: double-click it to open the app window. No console window appears.

Keep `config\` next to the project so the app can find it. The binary looks for `config\` in the current directory, then walks up from the `.exe` path. Launching `target\release\persona_traffic_generator.exe` from the repository finds the repo `config\` folder.

Debug builds (`cargo build` or `cargo run`) still attach a console, which is useful while developing.

### Linux (Ubuntu/Debian)

```bash
sudo apt-get update
sudo apt-get install -y build-essential pkg-config libx11-dev libxkbcommon-dev \
  libwayland-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \
  libgl1-mesa-dev
# Install Google Chrome or Chromium, then:
cargo build --release
cargo run --release
```

### Linux (RHEL/Fedora)

```bash
sudo dnf install -y gcc gcc-c++ make pkg-config libX11-devel libxkbcommon-devel \
  wayland-devel mesa-libGL-devel
# Install Google Chrome or Chromium, then:
cargo build --release
cargo run --release
```

---

## Quick Start

**Windows:** build with `cargo build --release`, then double-click `target\release\persona_traffic_generator.exe`.

**Linux:** from the repository root:

```bash
cargo run --release
```

1. Select a persona from the dropdown
2. Choose a run mode and intensity
3. Toggle feature flags as needed
4. Click **Start**
5. Watch the status panel update in real time
6. Click **Stop** when finished
7. Check `logs/` and `screenshots/` for results

Run from the project root (the directory that contains `config/`). The binary also searches parent directories of its own path for `config/`.

---

## Directory Structure

```
traffic_generator/
  Cargo.toml
  Cargo.lock
  src/
    main.rs                      # Entry point
    gui.rs                       # Desktop GUI
    config.rs                    # Loads all JSON config
    session.rs                   # Main async run loop
    state.rs                     # Lifecycle state machine
    behavior.rs                  # Selects next action type/target
    browser.rs                   # Chromium control
    executor.rs                  # Executes action plans
    classifier.rs                # Classifies allowed/blocked/etc.
    logging.rs                   # Event, summary, error, screenshot
    models.rs                    # All data models and enums
    helpers.rs                   # Time, random, file, validation

  config/
    global_settings.json
    private_apps.json
    safe_prompts.json
    malware_tests.json
    personas/
      nurse.json
      marketing.json
      radiology.json
      doctors.json
      it_admin.json
      contractor.json

  logs/                          # JSONL event logs, summaries
  screenshots/                   # Auto-captured on block/warn/fail
```

---

## Configuration

### Global Settings (`config/global_settings.json`)

| Setting | Default | Description |
|---------|---------|-------------|
| `page_timeout_ms` | 30000 | Navigation timeout per page |
| `max_actions_before_browser_restart` | 100 | Browser restart interval |
| `browser_relaunch_retry_count` | 3 | Recovery attempts on crash |
| `default_run_mode` | mixed_realistic | Initial run mode |
| `default_behavior_intensity` | medium | Initial intensity |

### Personas (`config/personas/*.json`)

Each persona JSON includes:
- Top-level weights (normal / gray_area / violation)
- Nested violation weights (ai / restricted_geo / tls / phish / malware)
- Behavior tuning (dwell times, click depth, tab chance, etc.)
- Legitimate sites, restricted-geo sites, TLS test sites
- Phishing simulation targets, AI tools, search queries

### Private Apps (`config/private_apps.json`)

Define internal app FQDNs with allowed persona lists. The GUI also supports adding/removing/saving apps at runtime.

### Safe Prompts (`config/safe_prompts.json`)

Synthetic AI prompts per persona. No PHI, no real data. Used when testing AI tool access.

### Malware Tests (`config/malware_tests.json`)

EICAR test file URLs only. The app navigates to the download URL — it never executes downloaded files.

---

## Run Modes

| Mode | Description |
|------|-------------|
| **Mixed Realistic** | Normal browsing + periodic gray-area + violations |
| **Public Only** | Only legitimate public sites (AI tools optional) |
| **Private App Focus** | Heavy private-app checking + some public for realism |
| **Policy Challenge** | Mostly violations: AI, geo, TLS, phish, malware, denied apps |

---

## Behavior Intensity

| Level | Challenge Frequency |
|-------|-------------------|
| Low | Every 20–30 actions |
| Medium | Every 8–12 actions |
| Aggressive | Every 4–6 actions |

---

## Tests

```bash
cargo test
```

A headed Chromium smoke test against a local page is available with:

```bash
cargo test --test browser_smoke -- --ignored --nocapture
```

---

## Deploying on Multiple VMs

Install identically on each VM. Configure each with a different persona or different private app list. Each VM operates independently — no coordination needed.

---

## Non-Goals

This application does **not**:
- Log into any service (no SSO, no MFA, no stored credentials)
- Execute malware payloads
- Scrape authenticated resources
- Act as a real attack tool
- Coordinate multiple VMs centrally

It is a **lab traffic generator** for Zscaler policy validation only.
