---
name: analog-6176-modeling
description: >-
  Architectural and DSP modeling reference for the QIVI 6176 analog channel
  strip plugin: reorderable 610-B Tube Preamp & Shelving EQ, 1176LN FET
  Compressor (feedback topology, 1:1/4/8/12/20/All-Buttons), LA-2A Optical
  Compressor (T4B dual-stage release), Dual-Comp routing (Serial/Parallel),
  internal sidechain HPF/Tilt, M/S & Dual Mono, Auto-Gain, and Calibration
  Headroom. Use when designing, implementing, or tuning DSP blocks, signal
  routing, or dynamics/saturation behavior.
---

# Analog 6176 Channel Strip DSP Modeling Reference

Use this specification as the source of truth when designing, coding, or calibrating DSP modules and signal routing for the QIVI 6176 channel strip.

## 1. Three Reorderable Channel Strip Blocks

The processing chain consists of three independent modules whose execution order can be freely permuted (e.g., `610-B -> 1176 -> LA-2A`, `610-B -> LA-2A -> 1176`, `1176 -> 610-B -> LA-2A`, etc.) with click-free switching and latency preservation.

### Block A: 610-B Tube Preamp & Shelving EQ
- **Gain Staging & Input Controls**:
  - Input Gain / Mic-Line Drive (stepped or smooth continuous gain), Input Pad, Polarity Invert (`Ø`), and Output Level trim.
- **Transformer & Triode Tube Modeling**:
  - Input/output transformer core saturation (subtle low-frequency hysteresis / warm odd harmonics and gentle sub-sonic roll-off).
  - Asymmetric triode tube stage producing musical 2nd-order (even) and 3rd-order (odd) harmonics, soft grid-conduction clipping, and dynamic bias shift under heavy drive.
  - Process nonlinear waveshapers through ADAA + oversampling (see `rust-nih-plug-dsp`).
- **Shelving EQ (610-B Passive/Baxandall Character)**:
  - **Low Shelf**: Selectable corner frequencies (`70 Hz`, `100 Hz`, `200 Hz`), smooth boost/cut (e.g., `±9 dB`).
  - **High Shelf**: Selectable corner frequencies (`4.5 kHz`, `7 kHz`, `10 kHz`), smooth boost/cut (e.g., `±9 dB`).
  - Implement with Zero-Delay Feedback (ZDF / TPT) SVF or matched-Z shelving filters to eliminate high-frequency Nyquist cramping at 44.1/48 kHz.

### Block B: 1176LN FET Compressor
- **Feedback Topology**:
  - Sidechain detector taps the **post-gain-reduction** signal (true feedback compressor architecture), stabilized safely at audio rate / oversampled rate with strict NaN and denormal guards.
- **Ratios**:
  - `1:1` (no compression; signal still passes through input/output line amp & FET coloration).
  - `4:1`, `8:1`, `12:1`, `20:1`.
  - **All-Buttons-In ("British Mode")**: Aggressive soft-to-hard knee inflection, shifted bias/threshold, faster/more reactive attack/release interaction, heightened harmonic crunch, and signature pumping envelope.
- **Controls & Ballistics**:
  - **Input** (drives signal against fixed internal FET threshold) and **Output** (makeup gain).
  - Ultra-fast **Attack** (~`20 µs` to `800 µs`, higher knob setting = faster attack per hardware convention or clearly labeled in UI).
  - **Release** (~`50 ms` to `1100 ms`).
  - Model gentle FET drain-source nonlinearity proportional to instantaneous gain reduction.

### Block C: LA-2A Optical Compressor (T4B Opto Cell)
- **T4B Program-Dependent Dual-Stage Release**:
  - Model the electroluminescent (EL) panel + CdS photoresistor memory effect using a dual-stage release integrator:
    - **Stage 1 (Fast Initial Release)**: Recovers ~50% of gain reduction rapidly (~`40–80 ms`).
    - **Stage 2 (Slow Memory Tail)**: Remaining recovery decays slowly (`0.5 s` to `5+ s`), lengthening dynamically based on how long and how deeply the T4B cell was driven (charge accumulation / photoresistor memory state).
- **Attack & Modes**:
  - Smooth optical attack (~`10 ms` average, mildly level-dependent).
  - **Compress** (~`3:1`–`4:1` gentle knee) vs. **Limit** (higher ratio soft-limiting) switch.
  - **Peak Reduction** and **Gain** controls, plus subtle tube make-up stage warmth.

## 2. Dual-Comp Routing & Channel Architecture

- **Dual-Comp Topologies**:
  - **Serial (`1176 -> LA-2A`)**: Fast peak catching into smooth optical leveling.
  - **Serial (`LA-2A -> 1176`)**: Body leveling into transient shaving.
  - **Parallel (`1176 || LA-2A`)**: Both compressors process the input in parallel and sum via balance/blend controls. Both branches **must** be phase- and sample-latency aligned.
  - Independent bypass for each of the 3 blocks, plus global Wet/Dry Mix (phase-aligned with total chain latency).
- **Internal Sidechain Conditioning**:
  - Variable **Sidechain HPF** (e.g., `Off` / `20 Hz` – `300 Hz`, 12 dB/oct) to prevent low-end pumping.
  - **Sidechain Tilt Filter** (adjustable low-to-high spectral weighting, e.g., `-6 dB/oct` to `+6 dB/oct` pivot around `1 kHz`) to focus compression on midrange presence or de-ess sibilance.
  - Support switching between Internal Sidechain and DAW External Sidechain when available.
- **Stereo / Channel Modes**:
  - **Stereo Linked**: Shared detector (max or RMS-summed L/R) keeps stereo image centered.
  - **Dual Mono**: Independent L and R detector + gain-reduction + saturation paths.
  - **M/S (Mid/Side)**: Encode $M = \frac{L + R}{\sqrt{2}}$ (or $0.5(L+R)$), $S = \frac{L - R}{\sqrt{2}}$ (or $0.5(L-R)$) consistently so decode is lossless (`0 dB` round-trip error when bypassed), with independent Mid/Side dynamics and EQ/Preamp processing.
- **Auto-Gain Compensation**:
  - Compensates level changes from preamp drive and compressor gain reduction so loudness stays consistent during A/B auditioning.
  - Use smooth, heavily damped RMS/gain-reduction compensation (or calibrated static+dynamic makeup) that never introduces pumping artifacts or abrupt level jumps.
- **Calibration Headroom (`0 VU` Reference)**:
  - Configurable headroom trim (e.g., `-24 dBFS` to `-6 dBFS`, default `-18 dBFS = 0 VU`).
  - Scales the incoming digital signal up/down entering analog nonlinear stages and VU meters, then applies the exact inverse trim at the plugin output so users can dial in cleaner headroom or hotter saturation without shifting output volume.

## 3. DSP Verification Checklist

1. **Unity & Bypass Integrity**: Bypassed chain and M/S encode->decode null to `<-120 dBFS`.
2. **Dynamics Verification**: Automated tests confirm 1176 ratios (`1:1` through `All-Buttons`), feedback stability on full-scale step inputs, and LA-2A T4B two-stage release (short burst recovers noticeably faster than sustained 3-second tone).
3. **Phase & Latency Coherence**: Parallel Dual-Comp and global Mix wet/dry show zero comb-filtering on an impulse/sine sweep.
4. **Headroom Calibration**: Changing Calibration Headroom shifts saturation/compression drive and VU reading while keeping linear unity gain constant.

# DSP Specification: Streamlined Analog LA-6176 Architecture

## 1. Signal Flow & Phase Alignment
- Input -> Calibration Trim (`headroom_db`, default -18 dBFS reference)
- Oversampling Wrapper (2x / 4x / 8x half-band IIR or polyphase FIR; report exact latency via `context.set_latency_samples()`)
- Processing Chain (order switchable):
  - Mode A: `[610-B Preamp] -> [610-B EQ] -> [Dynamics Matrix]`
  - Mode B: `[610-B Preamp] -> [Dynamics Matrix] -> [610-B EQ]`
- Inverse Calibration Trim -> Optional Output Soft Clipper -> Phase-Aligned Dry/Wet Mix.
- **CRITICAL:** The Dry path for the Mix knob MUST be delayed by the exact oversampler latency (or run through a matching delay line) to prevent comb filtering.

## 2. Block 1: 610-B Tube Preamp & Transformer
- **Input Transformer:** Subtle low-frequency saturation (split <180 Hz via 1-pole LP, apply gentle `tanh` saturation, recombine) + subtle Impedance voicing (`500Ω`: -0.5 dB @ 18 kHz, +0.4 dB warmth @ 100 Hz; `2kΩ`: flat/open).
- **Dual Triode Stage (12AX7 + 6072A):**
  - Asymmetric waveshaper generating warm dominant 2nd-order harmonics + soft 3rd-order harmonics:
    `f(x) = tanh(drive * x + bias) - tanh(bias)` (with slight dynamic bias shift from envelope follower to emulate tube sag).
  - MUST use **1st-order ADAA (Antiderivative Anti-Aliasing)** around the waveshaper:
    `F1(x) = ln(cosh(x))` -> `y[n] = (F1(x[n]) - F1(x[n-1])) / (x[n] - x[n-1])` with epsilon guard `|dx| < 1e-5` falling back to `f(0.5 * (x[n] + x[n-1]))`.
  - Follow with 1-pole DC Blocker HPF (~10 Hz).
- **Auto-Gain Compensation:** When enabled, apply inverse gain curve matched to `GAIN` parameter so RMS loudness stays within ±0.5 dB across the sweep.

## 3. Block 2: 610-B Shelving EQ
- Use **ZDF (Zero-Delay Feedback) / TPT State Variable Filters** for clean modulation and analog phase response.
- **Low Shelf:** 70 / 100 / 200 Hz, wide musical Q ≈ 0.55, ±9 dB.
- **High Shelf:** 4.5 / 7 / 10 / 16 kHz (Air), wide musical Q ≈ 0.55, ±9 dB.
- **Low Cut (HPF):** 2nd-order Butterworth (12 dB/oct) at Off / 40 / 75 / 120 Hz.

## 4. Block 3A: 1176LN FET Compressor
- **Topology:** Feedback detector (reads post-GR output with 1-sample feedback delay inside oversampled loop).
- **Sidechain:** Internal 12 dB/oct HPF (`OFF / 60 / 90 / 150 Hz`) in detector path only.
- **Time Constants:**
  - Attack: 20 µs (knob 7) to 800 µs (knob 1), exponential mapping.
  - Release: 50 ms (knob 7) to 1100 ms (knob 1), exponential mapping.
- **Ratios & Modes:**
  - `1:1`: Bypass gain reduction, keep subtle FET + output transformer saturation.
  - `4:1`, `8:1`, `12:1`, `20:1`: Progressive knee (softer at 4:1, sharper at 20:1).
  - `ALL` (All-Buttons-In): Lower threshold, steeper ratio (~18:1+), slight attack overshoot/lag quirk + extra harmonic saturation on the FET stage.

## 5. Block 3B: LA-2A Optical Compressor (T4B Cell)
- **Topology:** Feedback optical attenuator.
- **Emphasis (R37):** High-shelf boost (up to +6 dB around 2 kHz) inside the detector path only.
- **Attack:** Smooth ~10 ms (slight inverse dependency on input level).
- **Dual-Stage Program-Dependent Release (Core T4B Character):**
  - Model two cascaded/blended decay states:
    1. Fast decay (~60 ms) releasing the initial ~50% of GR.
    2. Slow "phosphor memory" decay (0.5 s to 4.5 s) driven by a slow leaky integrator tracking how deeply and how long the cell has been driven.
- **Mode:** `COMP` (~3:1 very soft knee) vs `LIMIT` (~10:1+ progressive knee).
- **Makeup Stage:** Subtle clean-to-warm triode nonlinearity on output makeup gain.

## 6. Channel Processing & Metering
- Support `Stereo Linked` (shared max/RMS detector), `Dual Mono` (independent L/R detectors), and `Mid/Side` (`M = (L+R)*0.7071`, `S = (L-R)*0.7071`, decode at output).
- VU Meter physics: 300 ms integration ballistics (99% rise time ≈ 300 ms, slight ~1–1.5% overshoot) passed to UI via lock-free `AtomicF32`.