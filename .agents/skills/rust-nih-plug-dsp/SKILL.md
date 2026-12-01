---
name: rust-nih-plug-dsp
description: >-
  Enforces real-time audio safety, parameter smoothing, oversampling (2x/4x/8x),
  ADAA anti-aliasing, and VST3 bundling workflows for Rust audio plugins built
  with nih-plug. Use whenever writing, refactoring, reviewing, or building Rust
  DSP code, Plugin::process implementations, parameter definitions, nonlinear
  stages, or cargo xtask VST3 bundles.
---

# Rust `nih-plug` Real-Time DSP Guidelines

Follow these rules strictly whenever implementing or modifying audio-thread code in a `nih-plug` VST3 plugin.

## 1. Absolute Real-Time Safety in `Plugin::process`

The audio callback (`Plugin::process`) runs on a high-priority OS audio thread with strict deadlines. Any nondeterministic operation causes glitches and dropouts.

- **Zero Heap Allocations**: Never allocate or deallocate inside `Plugin::process` (no `Vec::push`/`resize`, `Box::new`, `String`, `format!`, `Arc::new`, `HashMap` growth, or dynamic cloning). Pre-allocate all scratch buffers, delay lines, and oversampling buffers in `Plugin::initialize()` sized from `buffer_config.max_buffer_size`.
- **Zero Blocking Synchronization**: Never use `Mutex`, `RwLock`, `Condvar`, blocking channels, file I/O, network calls, or logging (`println!`, `eprintln!`, `dbg!`) on the audio thread. Use lock-free atomics (`AtomicF32`, `AtomicU32`, `AtomicBool` with `Ordering::Relaxed` / `Acquire` / `Release`) or bounded lock-free SPSC ring buffers (`rtrb`, `triple_buffer`) for Audio -> UI telemetry.
- **Panic-Free Execution**: Never call `.unwrap()`, `.expect()`, unchecked indexing (`buf[i]` unless bounds are statically proven), or unguarded division inside `process()`. Use iterators, `.get()`, `.clamp()`, and finite checks (`x.is_finite()`) to prevent NaN/Inf propagation through feedback filters.
- **Denormal Protection**: Prevent subnormal floating-point CPU spikes inside IIR filters, envelopes, and feedback topologies:
  - Keep `nih-plug`'s built-in FTZ/DAZ handling active.
  - Explicitly flush tiny state values to `0.0` (e.g., `if state.abs() < 1.0e-20 { state = 0.0; }`) or inject an imperceptible alternating anti-denormal offset (`±1.0e-18`) at feedback nodes.

## 2. Parameter Smoothing (`nih-plug` `Smoother`)

- Attach `SmoothingStyle` (`Logarithmic`, `Linear`, or `Exponential`) to all continuous gain, drive, threshold, frequency, tilt, headroom, and mix `FloatParam` definitions to eliminate zipper noise.
- Advance smoothers per-sample (`param.smoothed.next()`) or per-block (`param.smoothed.next_block(&mut scratch, samples)`) inside `process()`.
- Avoid recomputing expensive trigonometric or `powf`/`expf` filter coefficients on every sample when parameters are stationary: check `param.smoothed.is_smoothing()` or update coefficients per sub-block (e.g., every 16–32 samples) when smoothing is active.
- Reset smoothers cleanly inside `Plugin::reset()` (`smoothed.reset(value)` / reset DSP state) so transport restarts and preset loads never produce clicks or stale transients.

## 3. Oversampling (2x / 4x / 8x) and ADAA Architecture

Prepare all nonlinear stages (tube preamp, transformers, FET saturation, optical nonlinearities) to operate cleanly without harsh digital aliasing:

- **Configurable Oversampling Pipeline**:
  - Structure oversampling around selectable factors (`1x`, `2x`, `4x`, `8x`) using cascaded half-band polyphase IIR (low-latency minimum-phase) or linear-phase FIR stages.
  - Pre-allocate oversampled scratch buffers in `Plugin::initialize()` for `max_buffer_size * 8` so switching oversampling factor at runtime requires zero heap allocation.
  - Report exact plugin latency to the host via `context.set_latency_samples(latency)` immediately whenever the oversampling factor or filter mode changes, and ensure parallel dry/wet or dual-compressor branches share matched latency.
- **Antiderivative Anti-Aliasing (ADAA)**:
  - For memoryless nonlinearities $f(x)$, implement 1st-order ADAA using its analytical antiderivative $F_1(x) = \int f(x)\,dx$:
    - Normal case ($|x_n - x_{n-1}| \ge \epsilon$, with $\epsilon \approx 10^{-5}$): $y_n = \frac{F_1(x_n) - F_1(x_{n-1})}{x_n - x_{n-1}}$
    - Ill-conditioned fallback ($|x_n - x_{n-1}| < \epsilon$): $y_n = f\left(\frac{x_n + x_{n-1}}{2}\right)$
  - Use 2nd-order ADAA (ADAA2) where severe hard-clipping or high-gain drive demands extra suppression, and account for its 0.5–1 sample group delay when mixing parallel paths.
  - Combine ADAA with 2x or 4x oversampling for transparent high-frequency harmonic behavior at moderate CPU cost.

## 4. Building & Verification Workflow

- **Build VST3 Bundle**:
  ```bash
  cargo xtask bundle <crate> --release
  ```
  (Omit `--release` during fast local development cycles.)
- **Verification Checklist**:
  1. Run `cargo test --workspace` to verify DSP unit tests (step responses, ADAA fallback accuracy, zero NaN/Inf, denormal decay).
  2. Run `cargo clippy --workspace --all-targets -- -D warnings` to catch potential panics, unused smoothers, or risky casts.
  3. Audit `Plugin::process` and every function called by it to confirm zero heap allocations, zero locks, and zero panics.
  4. Verify the generated `.vst3` bundle exists under `target/bundled/` and reports accurate latency.
